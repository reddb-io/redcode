//! 1:1 port of `packages/app/src/workspaces/location.tsx`.
//!
//! Headless workspace location context, retry/missing-directory tracking,
//! worktree inventory demand, and refcounted directory SDK context ownership.

pub use crate::runtime::server::client::LocationContext;
use crate::runtime::server::client::{OpenCodeEventStream, ServerConnectionStatus, ServerSDK};
use crate::runtime::server::refcount::RefCountLease;
use crate::schema::location;
use crate::ui::context::helper::{SimpleContext, create_simple_context};
use crate::util::retry::RetryError;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

pub const LOCATION_CONTEXT_NAME: &str = "Location";

/// Reference identifying a workspace location (`LocationRef` in `@opencode/client/promise`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocationRef {
    pub directory: String,
    #[serde(rename = "workspaceID", skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<String>,
}

impl From<&location::Ref> for LocationRef {
    fn from(value: &location::Ref) -> Self {
        Self {
            directory: value.directory.as_str().to_owned(),
            workspace_id: value.workspace_id.as_ref().map(|id| id.as_str().to_owned()),
        }
    }
}

/// Equality check mirroring the `ref` memo comparator in `location.tsx`.
pub fn same_location_ref(previous: &LocationRef, next: &LocationRef) -> bool {
    previous.directory == next.directory && previous.workspace_id == next.workspace_id
}

/// Server metadata returned for a synced location (`LocationGetOutput`).
pub type LocationGetOutput = location::PublicInfo;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocationNotFoundTarget {
    pub directory: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocationNotFoundError {
    pub location: LocationNotFoundTarget,
    pub message: String,
}

/// Checks whether a serialized server error payload is a typed `LocationNotFoundError`.
pub fn is_location_not_found_error(value: &Value) -> bool {
    value
        .as_object()
        .and_then(|obj| obj.get("_tag"))
        .and_then(Value::as_str)
        == Some("LocationNotFoundError")
}

/// Structured error returned by `data.location.sync(location)`.
#[derive(Clone, Debug)]
pub enum LocationSyncError {
    NotFound(LocationNotFoundError),
    Other(RetryError),
}

impl LocationSyncError {
    pub fn is_not_found(&self) -> bool {
        matches!(self, Self::NotFound(_))
    }

    pub fn from_json(value: &Value) -> Self {
        if is_location_not_found_error(value) {
            let directory = value
                .get("location")
                .and_then(|loc| loc.get("directory"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let message = value
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("Location not found")
                .to_owned();
            return Self::NotFound(LocationNotFoundError {
                location: LocationNotFoundTarget { directory },
                message,
            });
        }

        let message = value
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("Location sync failed")
            .to_owned();
        Self::Other(RetryError::new(message))
    }
}

/// Props accepted by `LocationProvider`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocationProps {
    pub directory: String,
    pub workspace_id: Option<String>,
}

/// Resolved workspace location value returned by `useWorkspaceLocation`.
#[derive(Clone)]
pub struct WorkspaceLocation {
    pub directory: String,
    pub event: OpenCodeEventStream,
    pub location_ref: LocationRef,
    pub current: Option<LocationGetOutput>,
    /// Set only when the server reports that this exact Location's folder does not exist.
    pub missing: Option<LocationRef>,
}

impl WorkspaceLocation {
    pub fn context(&self) -> LocationContext {
        LocationContext {
            directory: self.directory.clone(),
            event: self.event.clone(),
        }
    }
}

/// Retry parameters for `LocationProvider::sync_location`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocationSyncRetryConfig {
    pub attempts: usize,
    pub delay_ms: u64,
    pub factor: f64,
    pub max_delay_ms: u64,
}

impl Default for LocationSyncRetryConfig {
    fn default() -> Self {
        Self {
            attempts: 3,
            delay_ms: 500,
            factor: 2.0,
            max_delay_ms: 10_000,
        }
    }
}

/// Headless provider managing location ref, missing-folder state, worktree demand,
/// and the refcounted `LocationContext` lease (`LocationProvider`).
pub struct LocationProvider {
    server_sdk: Rc<ServerSDK>,
    location_ref: LocationRef,
    current: Option<LocationGetOutput>,
    missing: Option<LocationRef>,
    generation: Arc<AtomicU64>,
    dir_context: LocationContext,
    _dir_lease: RefCountLease<LocationContext>,
}

impl LocationProvider {
    pub fn new(props: LocationProps, server_sdk: Rc<ServerSDK>) -> Self {
        let location_ref = LocationRef {
            directory: props.directory,
            workspace_id: props.workspace_id,
        };
        let (dir_context, dir_lease) = server_sdk.ensure_dir_sdk_context(&location_ref.directory);
        Self {
            server_sdk,
            location_ref,
            current: None,
            missing: None,
            generation: Arc::new(AtomicU64::new(0)),
            dir_context,
            _dir_lease: dir_lease,
        }
    }

    pub fn location_ref(&self) -> &LocationRef {
        &self.location_ref
    }

    pub fn current(&self) -> Option<&LocationGetOutput> {
        self.current.as_ref()
    }

    pub fn missing(&self) -> Option<&LocationRef> {
        self.missing.as_ref()
    }

    pub fn effective_directory(&self) -> &str {
        self.current
            .as_ref()
            .map(|info| info.directory.as_str())
            .unwrap_or(&self.location_ref.directory)
    }

    /// Generation handle invalidated whenever props change or the provider is disposed.
    pub fn generation_handle(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.generation)
    }

    /// Marks any in-flight sync stale (mirrors `onCleanup(() => { stale = true })`).
    pub fn invalidate(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }

    /// Updates props, resetting `missing` and re-acquiring the dir SDK context if changed.
    pub fn set_props(&mut self, props: LocationProps) -> bool {
        let next_ref = LocationRef {
            directory: props.directory,
            workspace_id: props.workspace_id,
        };
        if same_location_ref(&self.location_ref, &next_ref) {
            return false;
        }
        self.invalidate();
        self.location_ref = next_ref;
        self.missing = None;
        self.refresh_dir_context();
        true
    }

    /// Updates the cached `LocationGetOutput` from `data.location.info(ref)` and refreshes
    /// the directory SDK context when the canonical directory changes.
    pub fn set_current(&mut self, current: Option<LocationGetOutput>) {
        let prev_dir = self.effective_directory().to_owned();
        self.current = current;
        if self.effective_directory() != prev_dir {
            self.refresh_dir_context();
        }
    }

    fn refresh_dir_context(&mut self) {
        let effective = self.effective_directory().to_owned();
        if self.dir_context.directory == effective {
            return;
        }
        let (ctx, lease) = self.server_sdk.ensure_dir_sdk_context(&effective);
        self.dir_context = ctx;
        self._dir_lease = lease;
    }

    /// Runs the location sync effect with retry and `LocationNotFoundError` detection.
    ///
    /// Generic sync failures are retried (while not stale) and never set `missing`;
    /// a typed `LocationNotFoundError` stops retrying immediately and sets `missing`
    /// only if this effect run is still current.
    pub fn sync_location<F>(&mut self, mut sync: F, retry_cfg: LocationSyncRetryConfig)
    where
        F: FnMut(&LocationRef) -> std::result::Result<(), LocationSyncError>,
    {
        self.missing = None;
        if self.server_sdk.connection().status != ServerConnectionStatus::Connected {
            return;
        }

        let location = self.location_ref.clone();
        let captured = self.generation.load(Ordering::SeqCst);
        let is_stale = |generation: &AtomicU64| generation.load(Ordering::SeqCst) != captured;

        let attempts = retry_cfg.attempts.max(1);
        for attempt in 0..attempts {
            if is_stale(&self.generation) {
                return;
            }
            match sync(&location) {
                Ok(()) => return,
                Err(error) => {
                    if is_stale(&self.generation) {
                        return;
                    }
                    if error.is_not_found() {
                        self.missing = Some(location);
                        return;
                    }
                    if attempt + 1 == attempts {
                        return;
                    }
                    let wait_ms = (retry_cfg.delay_ms as f64
                        * retry_cfg.factor.powi(attempt as i32))
                    .min(retry_cfg.max_delay_ms as f64);
                    if wait_ms > 0.0 {
                        std::thread::sleep(Duration::from_millis(wait_ms as u64));
                    }
                }
            }
        }
    }

    /// Runs the worktree demand effect: when connected and `current.project.id` is present,
    /// invokes `list(project_id)` followed by `refresh(project_id)`.
    pub fn sync_worktrees<L, R>(&self, list: L, refresh: R) -> bool
    where
        L: FnOnce(&str) -> bool,
        R: FnOnce(&str),
    {
        let Some(project_id) = self
            .current
            .as_ref()
            .map(|info| info.project.id.as_str())
            .filter(|id| !id.is_empty())
        else {
            return false;
        };
        if self.server_sdk.connection().status != ServerConnectionStatus::Connected {
            return false;
        }
        if list(project_id) {
            refresh(project_id);
        }
        true
    }

    /// Produces the current `WorkspaceLocation` snapshot.
    pub fn value(&self) -> WorkspaceLocation {
        WorkspaceLocation {
            directory: self.dir_context.directory.clone(),
            event: self.dir_context.event.clone(),
            location_ref: self.location_ref.clone(),
            current: self.current.clone(),
            missing: self.missing.clone(),
        }
    }
}

impl Drop for LocationProvider {
    fn drop(&mut self) {
        self.invalidate();
    }
}

/// Builds the `SimpleContext` descriptor for `Location`.
pub fn create_location_context() -> SimpleContext<WorkspaceLocation, WorkspaceLocation> {
    create_simple_context(LOCATION_CONTEXT_NAME, None, |value| value)
}

/// Resolves the active `WorkspaceLocation`, mirroring `useWorkspaceLocation`.
pub fn use_workspace_location(provider: Option<&LocationProvider>) -> Result<WorkspaceLocation> {
    let ctx = create_location_context();
    let value = provider.map(LocationProvider::value);
    ctx.require(value.as_ref()).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::platform::platform::PlatformKind;
    use crate::runtime::server::client::{CreateServerSdkInput, create_server_sdk_context};
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase};
    use crate::runtime::server::registry::ServerConnectionAny;
    use crate::runtime::server::scope::ServerScope;
    use crate::schema::project_id::ProjectID;
    use crate::schema::schema::AbsolutePath;
    use serde_json::json;

    fn test_sdk(status: ServerConnectionStatus) -> Rc<ServerSDK> {
        let sdk = create_server_sdk_context(CreateServerSdkInput {
            server: ServerConnectionAny::Http(ServerHttp {
                kind: "http".to_owned(),
                http: ServerHttpBase {
                    url: "http://localhost:4096".to_owned(),
                    password: None,
                },
                display_name: None,
                label: None,
            }),
            scope: ServerScope::local(),
            platform_kind: PlatformKind::Desktop,
            window_id: Some("win-1".to_owned()),
            version: Some("1.0.0".to_owned()),
            storage: None,
            fetch: None,
            media_fetcher: None,
            object_url_store: None,
            reconnect: None,
            on_resync: None,
        });
        sdk.set_connection_state(status, 0, None);
        Rc::new(sdk)
    }

    fn zero_retry() -> LocationSyncRetryConfig {
        LocationSyncRetryConfig {
            attempts: 3,
            delay_ms: 0,
            factor: 2.0,
            max_delay_ms: 0,
        }
    }

    #[test]
    fn requires_provider_and_exposes_directory_context() {
        let err = use_workspace_location(None).err().unwrap();
        assert_eq!(
            err.to_string(),
            "Location context must be used within a context provider"
        );

        let sdk = test_sdk(ServerConnectionStatus::Connected);
        let mut provider = LocationProvider::new(
            LocationProps {
                directory: "/repo".to_owned(),
                workspace_id: Some("wrk_1".to_owned()),
            },
            Rc::clone(&sdk),
        );

        let loc = use_workspace_location(Some(&provider)).unwrap();
        assert_eq!(loc.directory, "/repo");
        assert_eq!(
            loc.location_ref,
            LocationRef {
                directory: "/repo".to_owned(),
                workspace_id: Some("wrk_1".to_owned()),
            }
        );
        assert_eq!(loc.current, None);
        assert_eq!(loc.missing, None);

        provider.set_current(Some(LocationGetOutput {
            directory: AbsolutePath::new("/canonical/repo"),
            project: location::ProjectRef {
                id: ProjectID::new("proj_1"),
                directory: AbsolutePath::new("/canonical/repo"),
                canonical: AbsolutePath::new("/canonical/repo"),
            },
        }));
        let updated = use_workspace_location(Some(&provider)).unwrap();
        assert_eq!(updated.directory, "/canonical/repo");
    }

    #[test]
    fn marks_missing_only_on_non_stale_location_not_found_error() {
        let sdk = test_sdk(ServerConnectionStatus::Disconnected);
        let mut provider = LocationProvider::new(
            LocationProps {
                directory: "/missing".to_owned(),
                workspace_id: None,
            },
            Rc::clone(&sdk),
        );

        // Disconnected: never calls sync and never marks missing.
        let mut calls = 0;
        provider.sync_location(
            |_| {
                calls += 1;
                Err(LocationSyncError::from_json(&json!({
                    "_tag": "LocationNotFoundError",
                    "location": { "directory": "/missing" },
                    "message": "not found"
                })))
            },
            zero_retry(),
        );
        assert_eq!(calls, 0);
        assert_eq!(provider.missing(), None);

        // Connected + generic error: retries all attempts, never marks missing.
        sdk.set_connection_state(ServerConnectionStatus::Connected, 0, None);
        provider.sync_location(
            |_| {
                calls += 1;
                Err(LocationSyncError::Other(RetryError::new("Failed to fetch")))
            },
            zero_retry(),
        );
        assert_eq!(calls, 3);
        assert_eq!(provider.missing(), None);

        // Connected + LocationNotFoundError: does not retry, sets missing.
        calls = 0;
        provider.sync_location(
            |_| {
                calls += 1;
                Err(LocationSyncError::from_json(&json!({
                    "_tag": "LocationNotFoundError",
                    "location": { "directory": "/missing" },
                    "message": "Directory does not exist"
                })))
            },
            zero_retry(),
        );
        assert_eq!(calls, 1);
        assert_eq!(
            provider.missing(),
            Some(&LocationRef {
                directory: "/missing".to_owned(),
                workspace_id: None,
            })
        );

        // Stale sync does not set missing.
        let gen_handle = provider.generation_handle();
        provider.sync_location(
            |_| {
                gen_handle.fetch_add(1, Ordering::SeqCst);
                Err(LocationSyncError::from_json(&json!({
                    "_tag": "LocationNotFoundError",
                    "location": { "directory": "/missing" },
                    "message": "Directory does not exist"
                })))
            },
            zero_retry(),
        );
        assert_eq!(provider.missing(), None);
    }

    #[test]
    fn sync_worktrees_runs_list_then_refresh_only_when_connected_with_project_id() {
        let sdk = test_sdk(ServerConnectionStatus::Connected);
        let mut provider = LocationProvider::new(
            LocationProps {
                directory: "/repo".to_owned(),
                workspace_id: None,
            },
            Rc::clone(&sdk),
        );

        let log = std::cell::RefCell::new(Vec::new());
        assert!(!provider.sync_worktrees(
            |id| {
                log.borrow_mut().push(format!("list:{id}"));
                true
            },
            |id| log.borrow_mut().push(format!("refresh:{id}")),
        ));
        assert!(log.borrow().is_empty());

        provider.set_current(Some(LocationGetOutput {
            directory: AbsolutePath::new("/repo"),
            project: location::ProjectRef {
                id: ProjectID::new("proj_1"),
                directory: AbsolutePath::new("/repo"),
                canonical: AbsolutePath::new("/repo"),
            },
        }));

        assert!(provider.sync_worktrees(
            |id| {
                log.borrow_mut().push(format!("list:{id}"));
                true
            },
            |id| log.borrow_mut().push(format!("refresh:{id}")),
        ));
        assert_eq!(*log.borrow(), vec!["list:proj_1", "refresh:proj_1"]);

        sdk.set_connection_state(ServerConnectionStatus::Disconnected, 0, None);
        log.borrow_mut().clear();
        assert!(!provider.sync_worktrees(
            |id| {
                log.borrow_mut().push(format!("list:{id}"));
                true
            },
            |id| log.borrow_mut().push(format!("refresh:{id}")),
        ));
        assert!(log.borrow().is_empty());
    }
}
