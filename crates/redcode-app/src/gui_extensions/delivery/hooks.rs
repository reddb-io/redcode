//! 1:1 port of `packages/gui-extensions/src/delivery/hooks.ts`.
//!
//! Headless controller for project lifecycle hooks: fetches hook status for the routed session's
//! directory when connected and on the Hooks section, applies `trust` / `revoke` / `import`
//! mutations with optimistic trust cache updates, and exposes scoped mutation state.

use crate::gui_extensions::delivery::resources_model::DeliverySection;
use crate::gui_extensions::sdk::AbortSignal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

/// Boxed `Send` future returned by async hook client operations.
pub type HookFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Action dispatched by [`DeliveryHooks::run`] (`HookAction`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HookAction {
    Trust,
    Revoke,
    Import,
}

/// Support state of one hook definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HookSupport {
    Active,
    Untrusted,
    Unsupported,
}

/// Handler configuration of one hook definition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum HookHandler {
    Command {
        command: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout: Option<f64>,
        #[serde(rename = "async", default, skip_serializing_if = "Option::is_none")]
        is_async: Option<bool>,
    },
    Http {
        url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        headers: Option<BTreeMap<String, String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout: Option<f64>,
    },
}

/// One project hook definition returned in [`HookStatus`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HookDefinition {
    pub id: String,
    pub event: String,
    pub source: String,
    pub support: HookSupport,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matcher: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub handler: HookHandler,
}

/// Trust state and fingerprint for a project checkout's hooks.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookTrust {
    pub trusted: bool,
    pub fingerprint: String,
}

/// Response payload of `hook.status`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HookStatus {
    pub trust: HookTrust,
    pub definitions: Vec<HookDefinition>,
}

/// Response payload of `hook.import`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookImportResult {
    pub imported: usize,
    pub target: String,
    pub restart_required: bool,
}

/// Result returned by `hook.trust`, `hook.revoke`, or `hook.import`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum HookMutationData {
    Trust(HookTrust),
    Import(HookImportResult),
}

/// Client surface required by [`DeliveryHooks`].
pub trait DeliveryHooksClient: Send + Sync {
    fn status(&self, directory: &str, signal: AbortSignal) -> HookFuture<Result<HookStatus, String>>;

    fn trust(&self, directory: &str, signal: AbortSignal) -> HookFuture<Result<HookTrust, String>>;

    fn revoke(&self, directory: &str, signal: AbortSignal) -> HookFuture<Result<HookTrust, String>>;

    fn import_hooks(
        &self,
        directory: &str,
        signal: AbortSignal,
    ) -> HookFuture<Result<HookImportResult, String>>;
}

/// Session view bound into [`DeliveryHooksProps`].
#[derive(Clone)]
pub struct DeliveryHooksSession {
    pub server_id: String,
    pub directory: String,
    pub connected: bool,
    pub has_location: bool,
    pub client: Arc<dyn DeliveryHooksClient>,
}

/// Reactive props passed to [`create_delivery_hooks`].
#[derive(Clone)]
pub struct DeliveryHooksProps {
    pub session: DeliveryHooksSession,
    pub visible: bool,
    pub section: DeliverySection,
}

/// Read-only view returned by [`DeliveryHooks::snapshot`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeliveryHooksSnapshot {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<HookStatus>,
    pub directory: String,
    pub connected: bool,
    pub loading: bool,
    pub refreshing: bool,
    pub unavailable: bool,
    pub pending: bool,
    pub failed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imported: Option<HookImportResult>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct HooksQueryKey {
    server_id: String,
    directory: String,
}

#[derive(Clone, Debug)]
struct HooksQueryState {
    data: Option<HookStatus>,
    pending: bool,
    fetching: bool,
    error: Option<String>,
    stale: bool,
}

impl Default for HooksQueryState {
    fn default() -> Self {
        Self {
            data: None,
            pending: true,
            fetching: false,
            error: None,
            stale: true,
        }
    }
}

#[derive(Clone, Debug, Default)]
struct HooksMutationState {
    target: Option<HooksQueryKey>,
    pending: bool,
    failed: bool,
    success_data: Option<HookMutationData>,
}

struct DeliveryHooksInner {
    signal: AbortSignal,
    props: Mutex<DeliveryHooksProps>,
    queries: Mutex<HashMap<HooksQueryKey, HooksQueryState>>,
    change: Mutex<HooksMutationState>,
}

impl DeliveryHooksInner {
    fn current_key(props: &DeliveryHooksProps) -> HooksQueryKey {
        HooksQueryKey {
            server_id: props.session.server_id.clone(),
            directory: props.session.directory.clone(),
        }
    }

    fn is_enabled(props: &DeliveryHooksProps) -> bool {
        props.visible
            && props.section == DeliverySection::Hooks
            && props.session.connected
            && props.session.has_location
    }

    async fn fetch_status(&self, key: HooksQueryKey, client: Arc<dyn DeliveryHooksClient>) {
        {
            let mut queries = self.queries.lock().unwrap();
            let entry = queries.entry(key.clone()).or_default();
            entry.fetching = true;
            entry.stale = false;
        }
        let result = client.status(&key.directory, self.signal.clone()).await;
        let mut queries = self.queries.lock().unwrap();
        let entry = queries.entry(key).or_default();
        entry.fetching = false;
        entry.pending = false;
        match result {
            Ok(status) => {
                entry.data = Some(status);
                entry.error = None;
            }
            Err(err) => {
                entry.error = Some(err);
            }
        }
    }
}

/// Controller returned by [`create_delivery_hooks`].
#[derive(Clone)]
pub struct DeliveryHooks {
    inner: Arc<DeliveryHooksInner>,
}

impl DeliveryHooks {
    /// Updates the active props (`session`, `visible`, `section`).
    pub fn set_props(&self, props: DeliveryHooksProps) {
        *self.inner.props.lock().unwrap() = props;
    }

    /// Whether the hooks status query is enabled under the current props.
    pub fn enabled(&self) -> bool {
        let props = self.inner.props.lock().unwrap();
        DeliveryHooksInner::is_enabled(&props)
    }

    /// Fetches hook status if enabled and the current query key is stale or unloaded.
    pub async fn sync(&self) -> bool {
        let (enabled, key, client) = {
            let props = self.inner.props.lock().unwrap();
            (
                DeliveryHooksInner::is_enabled(&props),
                DeliveryHooksInner::current_key(&props),
                Arc::clone(&props.session.client),
            )
        };
        if !enabled {
            return false;
        }
        let needs_fetch = {
            let queries = self.inner.queries.lock().unwrap();
            queries.get(&key).is_none_or(|state| state.stale)
        };
        if !needs_fetch {
            return false;
        }
        self.inner.fetch_status(key, client).await;
        true
    }

    /// Computes the current UI snapshot (`snapshot()`).
    pub fn snapshot(&self) -> DeliveryHooksSnapshot {
        let props = self.inner.props.lock().unwrap().clone();
        let key = DeliveryHooksInner::current_key(&props);
        let query = self
            .inner
            .queries
            .lock()
            .unwrap()
            .get(&key)
            .cloned()
            .unwrap_or_default();
        let change = self.inner.change.lock().unwrap().clone();
        let current = change.target.as_ref() == Some(&key);

        let imported = if current && !change.pending && !change.failed {
            match change.success_data {
                Some(HookMutationData::Import(info)) => Some(info),
                _ => None,
            }
        } else {
            None
        };

        DeliveryHooksSnapshot {
            status: query.data,
            directory: props.session.directory,
            connected: props.session.connected && props.session.has_location,
            loading: query.pending,
            refreshing: query.fetching,
            unavailable: query.error.is_some(),
            pending: current && change.pending,
            failed: current && change.failed,
            imported,
        }
    }

    /// Refreshes hook status for the current directory (`actions.refresh`).
    pub async fn refresh(&self) {
        let (key, client) = {
            let props = self.inner.props.lock().unwrap();
            (
                DeliveryHooksInner::current_key(&props),
                Arc::clone(&props.session.client),
            )
        };
        self.inner.fetch_status(key, client).await;
    }

    /// Resets mutation state (`actions.clear`).
    pub fn clear(&self) {
        *self.inner.change.lock().unwrap() = HooksMutationState::default();
    }

    /// Runs `trust`, `revoke`, or `import` for the current directory, optimistically updating
    /// cached trust & definition support states and invalidating the status query (`actions.run`).
    pub async fn run(&self, action: HookAction) -> Result<HookMutationData, String> {
        let (key, client) = {
            let props = self.inner.props.lock().unwrap();
            (
                DeliveryHooksInner::current_key(&props),
                Arc::clone(&props.session.client),
            )
        };

        {
            let mut change = self.inner.change.lock().unwrap();
            change.target = Some(key.clone());
            change.pending = true;
            change.failed = false;
            change.success_data = None;
        }

        let signal = self.inner.signal.clone();
        let outcome: Result<HookMutationData, String> = match action {
            HookAction::Import => client
                .import_hooks(&key.directory, signal)
                .await
                .map(HookMutationData::Import),
            HookAction::Trust => client
                .trust(&key.directory, signal)
                .await
                .map(HookMutationData::Trust),
            HookAction::Revoke => client
                .revoke(&key.directory, signal)
                .await
                .map(HookMutationData::Trust),
        };

        {
            let mut change = self.inner.change.lock().unwrap();
            change.pending = false;
            match &outcome {
                Ok(data) => {
                    change.failed = false;
                    change.success_data = Some(data.clone());
                }
                Err(_) => {
                    change.failed = true;
                    change.success_data = None;
                }
            }
        }

        if let Ok(data) = &outcome
            && !self.inner.signal.is_aborted()
        {
            {
                let mut queries = self.inner.queries.lock().unwrap();
                if let Some(entry) = queries.get_mut(&key) {
                    if let HookMutationData::Trust(trust) = data
                        && let Some(current) = entry.data.as_mut()
                    {
                        current.trust = trust.clone();
                        for def in &mut current.definitions {
                            if def.support != HookSupport::Unsupported {
                                def.support = if trust.trusted {
                                    HookSupport::Active
                                } else {
                                    HookSupport::Untrusted
                                };
                            }
                        }
                    }
                    entry.stale = true;
                }
            }

            let should_refetch = {
                let props = self.inner.props.lock().unwrap();
                DeliveryHooksInner::is_enabled(&props)
                    && DeliveryHooksInner::current_key(&props) == key
            };
            if should_refetch {
                self.inner.fetch_status(key, client).await;
            }
        }

        outcome
    }
}

/// Creates a delivery hooks controller (`createDeliveryHooks`).
pub fn create_delivery_hooks(props: DeliveryHooksProps, signal: AbortSignal) -> DeliveryHooks {
    DeliveryHooks {
        inner: Arc::new(DeliveryHooksInner {
            signal,
            props: Mutex::new(props),
            queries: Mutex::new(HashMap::new()),
            change: Mutex::new(HooksMutationState::default()),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct MockHooksClient {
        status: Mutex<Result<HookStatus, String>>,
        status_calls: AtomicUsize,
        fail_mutation: Mutex<bool>,
    }

    impl MockHooksClient {
        fn new(status: HookStatus) -> Self {
            Self {
                status: Mutex::new(Ok(status)),
                status_calls: AtomicUsize::new(0),
                fail_mutation: Mutex::new(false),
            }
        }
    }

    impl DeliveryHooksClient for MockHooksClient {
        fn status(
            &self,
            _directory: &str,
            _signal: AbortSignal,
        ) -> HookFuture<Result<HookStatus, String>> {
            self.status_calls.fetch_add(1, Ordering::SeqCst);
            let res = self.status.lock().unwrap().clone();
            Box::pin(async move { res })
        }

        fn trust(
            &self,
            _directory: &str,
            _signal: AbortSignal,
        ) -> HookFuture<Result<HookTrust, String>> {
            if *self.fail_mutation.lock().unwrap() {
                return Box::pin(async { Err("trust failed".to_owned()) });
            }
            let next = HookTrust {
                trusted: true,
                fingerprint: "fp_1".to_owned(),
            };
            if let Ok(status) = self.status.lock().unwrap().as_mut() {
                status.trust = next.clone();
                for def in &mut status.definitions {
                    if def.support != HookSupport::Unsupported {
                        def.support = HookSupport::Active;
                    }
                }
            }
            Box::pin(async move { Ok(next) })
        }

        fn revoke(
            &self,
            _directory: &str,
            _signal: AbortSignal,
        ) -> HookFuture<Result<HookTrust, String>> {
            if *self.fail_mutation.lock().unwrap() {
                return Box::pin(async { Err("revoke failed".to_owned()) });
            }
            let next = HookTrust {
                trusted: false,
                fingerprint: "fp_1".to_owned(),
            };
            if let Ok(status) = self.status.lock().unwrap().as_mut() {
                status.trust = next.clone();
                for def in &mut status.definitions {
                    if def.support != HookSupport::Unsupported {
                        def.support = HookSupport::Untrusted;
                    }
                }
            }
            Box::pin(async move { Ok(next) })
        }

        fn import_hooks(
            &self,
            _directory: &str,
            _signal: AbortSignal,
        ) -> HookFuture<Result<HookImportResult, String>> {
            if *self.fail_mutation.lock().unwrap() {
                return Box::pin(async { Err("import failed".to_owned()) });
            }
            Box::pin(async {
                Ok(HookImportResult {
                    imported: 2,
                    target: ".redcode/hooks.json".to_owned(),
                    restart_required: true,
                })
            })
        }
    }

    fn sample_status() -> HookStatus {
        HookStatus {
            trust: HookTrust {
                trusted: false,
                fingerprint: "fp_1".to_owned(),
            },
            definitions: vec![
                HookDefinition {
                    id: "h1".to_owned(),
                    event: "PreToolUse".to_owned(),
                    source: "project".to_owned(),
                    support: HookSupport::Untrusted,
                    matcher: Some("Bash".to_owned()),
                    reason: None,
                    handler: HookHandler::Command {
                        command: "echo ok".to_owned(),
                        timeout: Some(5.0),
                        is_async: Some(false),
                    },
                },
                HookDefinition {
                    id: "h2".to_owned(),
                    event: "LegacyEvent".to_owned(),
                    source: "project".to_owned(),
                    support: HookSupport::Unsupported,
                    matcher: None,
                    reason: Some("unsupported event".to_owned()),
                    handler: HookHandler::Http {
                        url: "https://example.com/hook".to_owned(),
                        headers: None,
                        timeout: None,
                    },
                },
            ],
        }
    }

    #[tokio::test]
    async fn trust_and_revoke_update_supported_definitions_leaving_unsupported_intact() {
        let client = Arc::new(MockHooksClient::new(sample_status()));
        let hooks = create_delivery_hooks(
            DeliveryHooksProps {
                session: DeliveryHooksSession {
                    server_id: "srv_1".to_owned(),
                    directory: "/repo".to_owned(),
                    connected: true,
                    has_location: true,
                    client: client.clone(),
                },
                visible: true,
                section: DeliverySection::Hooks,
            },
            AbortSignal::new(),
        );

        assert!(hooks.enabled());
        assert!(hooks.sync().await);
        assert_eq!(hooks.snapshot().status.as_ref().unwrap().definitions[0].support, HookSupport::Untrusted);

        // Make status refetch fail after trust so we also observe the optimistic cache update.
        *client.status.lock().unwrap() = Err("temporary refetch error".to_owned());
        let res = hooks.run(HookAction::Trust).await.expect("trust ok");
        assert!(matches!(res, HookMutationData::Trust(t) if t.trusted));

        let snap = hooks.snapshot();
        let status = snap.status.as_ref().unwrap();
        assert!(status.trust.trusted);
        assert_eq!(status.definitions[0].support, HookSupport::Active);
        assert_eq!(status.definitions[1].support, HookSupport::Unsupported);
        assert!(snap.unavailable);

        // Revoke flips supported back to untrusted while preserving unsupported.
        let res = hooks.run(HookAction::Revoke).await.expect("revoke ok");
        assert!(matches!(res, HookMutationData::Trust(t) if !t.trusted));
        let status = hooks.snapshot().status.unwrap();
        assert!(!status.trust.trusted);
        assert_eq!(status.definitions[0].support, HookSupport::Untrusted);
        assert_eq!(status.definitions[1].support, HookSupport::Unsupported);
    }

    #[tokio::test]
    async fn import_surfaces_imported_result_scoped_to_directory_and_respects_location_gating() {
        let client = Arc::new(MockHooksClient::new(sample_status()));
        let hooks = create_delivery_hooks(
            DeliveryHooksProps {
                session: DeliveryHooksSession {
                    server_id: "srv_1".to_owned(),
                    directory: "/repo-a".to_owned(),
                    connected: true,
                    has_location: false,
                    client: client.clone(),
                },
                visible: true,
                section: DeliverySection::Hooks,
            },
            AbortSignal::new(),
        );

        // Without location, query is disabled and connected is false.
        assert!(!hooks.enabled());
        assert!(!hooks.snapshot().connected);
        assert!(!hooks.sync().await);

        hooks.set_props(DeliveryHooksProps {
            session: DeliveryHooksSession {
                server_id: "srv_1".to_owned(),
                directory: "/repo-a".to_owned(),
                connected: true,
                has_location: true,
                client: client.clone(),
            },
            visible: true,
            section: DeliverySection::Hooks,
        });
        assert!(hooks.sync().await);
        let calls_before = client.status_calls.load(Ordering::SeqCst);

        let imported = hooks.run(HookAction::Import).await.expect("import ok");
        assert!(matches!(imported, HookMutationData::Import(ref i) if i.imported == 2));
        assert!(client.status_calls.load(Ordering::SeqCst) > calls_before);
        assert_eq!(
            hooks.snapshot().imported,
            Some(HookImportResult {
                imported: 2,
                target: ".redcode/hooks.json".to_owned(),
                restart_required: true,
            })
        );

        // Switching directory hides prior directory's imported banner.
        hooks.set_props(DeliveryHooksProps {
            session: DeliveryHooksSession {
                server_id: "srv_1".to_owned(),
                directory: "/repo-b".to_owned(),
                connected: true,
                has_location: true,
                client: client.clone(),
            },
            visible: true,
            section: DeliverySection::Hooks,
        });
        assert_eq!(hooks.snapshot().imported, None);

        // Clear resets mutation state.
        hooks.clear();
        assert!(!hooks.snapshot().failed);
    }
}
