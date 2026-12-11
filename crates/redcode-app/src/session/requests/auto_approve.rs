//! 1:1 port of `packages/app/src/session/requests/auto-approve.ts`.

use crate::runtime::server::client::{OpenCodeEventSource, ServerConnectionStatus, UnsubscribeFn};
use crate::schema::location;
use crate::schema::permission::{Reply as PermissionReply, Request as PermissionRequest};
use crate::schema::session::Info as SessionInfo;
use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const RESPONDED_LIMIT: usize = 1000;
pub const RETRY_LIMIT: usize = 2;
pub const RETRY_DELAY_MS: u64 = 1000;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type AutoApproveEnabledAccessor = Arc<dyn Fn() -> bool + Send + Sync>;
pub type ConnectionStatusAccessor = Arc<dyn Fn() -> ServerConnectionStatus + Send + Sync>;

/// Server API surface needed by [`create_permission_auto_approver`].
pub trait AutoApproverApi: Send + Sync {
    fn session_active(&self) -> BoxFuture<Result<Vec<String>, String>>;
    fn permission_request_list(&self, directory: &str)
    -> BoxFuture<Result<Vec<PermissionRequest>, String>>;
    fn permission_reply(
        &self,
        session_id: &str,
        request_id: &str,
        decision: PermissionReply,
    ) -> BoxFuture<Result<(), String>>;
}

/// Local data store surface needed by [`create_permission_auto_approver`].
pub trait AutoApproverData: Send + Sync {
    fn session_list(&self) -> Vec<SessionInfo>;
    fn session_get(&self, session_id: &str) -> Option<SessionInfo>;
    fn session_invalidate(&self, session_id: &str);
    fn session_sync(&self, session_id: &str) -> BoxFuture<Result<(), String>>;
    fn session_permission_list(&self, session_id: &str) -> Vec<PermissionRequest>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutoApproverConfig {
    pub responded_limit: usize,
    pub retry_limit: usize,
    pub retry_delay_ms: u64,
}

impl Default for AutoApproverConfig {
    fn default() -> Self {
        Self {
            responded_limit: RESPONDED_LIMIT,
            retry_limit: RETRY_LIMIT,
            retry_delay_ms: RETRY_DELAY_MS,
        }
    }
}

pub struct PermissionAutoApproverInput {
    pub api: Arc<dyn AutoApproverApi>,
    pub data: Arc<dyn AutoApproverData>,
    pub events: OpenCodeEventSource,
    pub connection_status: ConnectionStatusAccessor,
    pub enabled: AutoApproveEnabledAccessor,
    pub config: AutoApproverConfig,
}

#[derive(Default)]
struct RespondedSet {
    order: VecDeque<String>,
    set: HashSet<String>,
}

impl RespondedSet {
    fn contains(&self, id: &str) -> bool {
        self.set.contains(id)
    }

    fn insert(&mut self, id: String, limit: usize) {
        if self.set.insert(id.clone()) {
            self.order.push_back(id);
        }
        while self.set.len() > limit {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            self.set.remove(&oldest);
        }
    }

    fn remove(&mut self, id: &str) {
        if self.set.remove(id) {
            self.order.retain(|entry| entry != id);
        }
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.set.len()
    }
}

struct AutoApproverState {
    disposed: bool,
    generation: u64,
    responded: RespondedSet,
    unsubscribe: Option<UnsubscribeFn>,
}

struct SweepInventory {
    locations: Vec<location::Ref>,
    complete: bool,
}

fn is_protected_permission(permission: &PermissionRequest) -> bool {
    permission
        .metadata
        .as_ref()
        .is_some_and(|meta| meta.contains_key("protected"))
}

/// Auto-approves permission requests on one server connection whenever the app-level
/// auto-approve setting is enabled, matching `createPermissionAutoApprover`.
#[derive(Clone)]
pub struct PermissionAutoApprover {
    api: Arc<dyn AutoApproverApi>,
    data: Arc<dyn AutoApproverData>,
    connection_status: ConnectionStatusAccessor,
    enabled: AutoApproveEnabledAccessor,
    config: AutoApproverConfig,
    state: Arc<Mutex<AutoApproverState>>,
}

impl PermissionAutoApprover {
    pub fn new(input: PermissionAutoApproverInput) -> Self {
        let state = Arc::new(Mutex::new(AutoApproverState {
            disposed: false,
            generation: 0,
            responded: RespondedSet::default(),
            unsubscribe: None,
        }));

        let approver = Self {
            api: input.api,
            data: input.data,
            connection_status: input.connection_status,
            enabled: input.enabled,
            config: input.config,
            state,
        };

        let approver_for_event = approver.clone();
        let unsubscribe = input.events.on("permission.asked", move |event| {
            if !(approver_for_event.enabled)() {
                return;
            }
            let Ok(request) = serde_json::from_value::<PermissionRequest>(event.data.clone())
            else {
                return;
            };
            approver_for_event.spawn_approve(request);
        });

        approver.state.lock().unwrap().unsubscribe = Some(unsubscribe);
        approver
    }

    /// Disposes the approver, unsubscribing from `permission.asked` and preventing further retries.
    pub fn dispose(&self) {
        let unsubscribe = {
            let mut state = self.state.lock().unwrap();
            state.disposed = true;
            state.unsubscribe.take()
        };
        if let Some(unsub) = unsubscribe {
            unsub();
        }
    }

    /// Approves pending requests currently present in the local data store.
    pub async fn approve_local_store(&self) {
        if !(self.enabled)() {
            return;
        }
        let sessions = self.data.session_list();
        for session in sessions {
            let pending = self.data.session_permission_list(session.id.as_str());
            for request in pending {
                self.approve(request).await;
            }
        }
    }

    /// Triggers a bounded-retry sweep on connect/enable, superseding any earlier sweep generation.
    pub async fn on_connect_or_enable(&self) {
        if !(self.enabled)() || (self.connection_status)() != ServerConnectionStatus::Connected {
            return;
        }
        let generation = {
            let mut state = self.state.lock().unwrap();
            state.generation += 1;
            state.generation
        };
        self.sweep_with_retry(generation, 0).await;
    }

    fn sweep_with_retry(&self, generation: u64, attempt: usize) -> BoxFuture<()> {
        let this = self.clone();
        Box::pin(async move {
            let complete = this.sweep().await;
            if complete || attempt >= this.config.retry_limit {
                return;
            }
            let delay = this.config.retry_delay_ms * ((attempt + 1) as u64);
            if delay > 0 {
                tokio::time::sleep(Duration::from_millis(delay)).await;
            }
            let still_active = {
                let state = this.state.lock().unwrap();
                !state.disposed && state.generation == generation
            };
            if !still_active || !(this.enabled)() {
                return;
            }
            this.sweep_with_retry(generation, attempt + 1).await;
        })
    }

    async fn sweep(&self) -> bool {
        let inventory = self.sweep_locations().await;
        let mut all_listed = true;

        for loc in inventory.locations {
            match self
                .api
                .permission_request_list(loc.directory.as_str())
                .await
            {
                Ok(pending) => {
                    let disposed = self.state.lock().unwrap().disposed;
                    if !disposed {
                        for request in pending {
                            self.approve(request).await;
                        }
                    }
                }
                Err(_) => {
                    all_listed = false;
                }
            }
        }

        inventory.complete && all_listed
    }

    async fn sweep_locations(&self) -> SweepInventory {
        let active = self.api.session_active().await.ok();
        let ids = active.clone().unwrap_or_default();

        let mut all_synced = true;
        for id in &ids {
            self.data.session_invalidate(id);
            if self.data.session_sync(id).await.is_err() {
                all_synced = false;
            }
        }

        let mut order: Vec<String> = Vec::new();
        let mut by_dir: HashMap<String, location::Ref> = HashMap::new();

        for id in &ids {
            if let Some(session) = self.data.session_get(id) {
                let dir = session.location.directory.as_str().to_owned();
                if !by_dir.contains_key(&dir) {
                    order.push(dir.clone());
                }
                by_dir.insert(dir, session.location);
            }
        }
        for session in self.data.session_list() {
            let dir = session.location.directory.as_str().to_owned();
            if !by_dir.contains_key(&dir) {
                order.push(dir.clone());
            }
            by_dir.insert(dir, session.location);
        }

        let locations = order
            .into_iter()
            .filter_map(|dir| by_dir.remove(&dir))
            .collect();

        SweepInventory {
            locations,
            complete: active.is_some() && all_synced,
        }
    }

    /// Approves a single permission request if enabled, not disposed, not yet responded, and not protected.
    pub async fn approve(&self, permission: PermissionRequest) {
        self.approve_attempt(permission, 0).await;
    }

    fn spawn_approve(&self, permission: PermissionRequest) {
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let this = self.clone();
            handle.spawn(async move {
                this.approve(permission).await;
            });
        }
    }

    fn approve_attempt(&self, permission: PermissionRequest, attempt: usize) -> BoxFuture<()> {
        let this = self.clone();
        Box::pin(async move {
            let perm_id = permission.id.as_str().to_owned();
            if !(this.enabled)() || is_protected_permission(&permission) {
                return;
            }
            {
                let mut state = this.state.lock().unwrap();
                if state.disposed || state.responded.contains(&perm_id) {
                    return;
                }
                state
                    .responded
                    .insert(perm_id.clone(), this.config.responded_limit);
            }

            let reply = this
                .api
                .permission_reply(permission.session_id.as_str(), &perm_id, PermissionReply::Once)
                .await;

            if reply.is_err() {
                let disposed = {
                    let mut state = this.state.lock().unwrap();
                    state.responded.remove(&perm_id);
                    state.disposed
                };
                if disposed || attempt >= this.config.retry_limit {
                    return;
                }
                let delay = this.config.retry_delay_ms * ((attempt + 1) as u64);
                if delay > 0 {
                    tokio::time::sleep(Duration::from_millis(delay)).await;
                }
                this.approve_attempt(permission, attempt + 1).await;
            }
        })
    }
}

pub fn create_permission_auto_approver(
    input: PermissionAutoApproverInput,
) -> PermissionAutoApprover {
    PermissionAutoApprover::new(input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::client::{OpenCodeEvent, create_open_code_event_source};
    use crate::schema::money::USD;
    use crate::schema::permission;
    use crate::schema::project;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session::{self, Time};
    use crate::schema::session_id::SessionID;
    use crate::schema::token_usage;
    use serde_json::{Map, Value, json};

    fn sid(s: &str) -> SessionID {
        serde_json::from_value(Value::String(s.to_owned())).unwrap()
    }

    fn make_session(id: &str, directory: &str) -> SessionInfo {
        session::Info {
            id: sid(id),
            parent_id: None,
            fork: None,
            project_id: project::ID::new("prj_1"),
            agent: None,
            model: None,
            cost: USD::ZERO,
            tokens: token_usage::Info::default(),
            outcome: None,
            time: Time {
                created: DateTimeUtcFromMillis(0),
                updated: DateTimeUtcFromMillis(0),
                idle: None,
                viewed: None,
                archived: None,
            },
            title: None,
            share: None,
            location: location::Ref {
                directory: AbsolutePath::new(directory),
                workspace_id: None,
            },
            subpath: None,
            metadata: None,
            permissions: None,
            revert: None,
        }
    }

    fn make_permission(id: &str, session_id: &str, protected: bool) -> PermissionRequest {
        let metadata = if protected {
            let mut m = Map::new();
            m.insert("protected".to_owned(), json!(true));
            Some(m)
        } else {
            None
        };
        PermissionRequest {
            id: permission::ID::parse(id).unwrap(),
            created: None,
            session_id: sid(session_id),
            action: "bash".to_owned(),
            resources: Vec::new(),
            save: None,
            metadata,
            source: None,
            message: None,
        }
    }

    struct MockApi {
        active_ids: Mutex<Result<Vec<String>, String>>,
        pending_by_dir: Mutex<HashMap<String, Vec<PermissionRequest>>>,
        fail_reply_times: Mutex<usize>,
        replies: Mutex<Vec<(String, String, PermissionReply)>>,
        active_calls: Mutex<usize>,
    }

    impl Default for MockApi {
        fn default() -> Self {
            Self {
                active_ids: Mutex::new(Ok(Vec::new())),
                pending_by_dir: Mutex::new(HashMap::new()),
                fail_reply_times: Mutex::new(0),
                replies: Mutex::new(Vec::new()),
                active_calls: Mutex::new(0),
            }
        }
    }

    impl AutoApproverApi for MockApi {
        fn session_active(&self) -> BoxFuture<Result<Vec<String>, String>> {
            *self.active_calls.lock().unwrap() += 1;
            let res = self.active_ids.lock().unwrap().clone();
            Box::pin(async move { res })
        }

        fn permission_request_list(
            &self,
            directory: &str,
        ) -> BoxFuture<Result<Vec<PermissionRequest>, String>> {
            let items = self
                .pending_by_dir
                .lock()
                .unwrap()
                .get(directory)
                .cloned()
                .unwrap_or_default();
            Box::pin(async move { Ok(items) })
        }

        fn permission_reply(
            &self,
            session_id: &str,
            request_id: &str,
            decision: PermissionReply,
        ) -> BoxFuture<Result<(), String>> {
            let mut remaining = self.fail_reply_times.lock().unwrap();
            if *remaining > 0 {
                *remaining -= 1;
                return Box::pin(async { Err("transient failure".to_owned()) });
            }
            self.replies.lock().unwrap().push((
                session_id.to_owned(),
                request_id.to_owned(),
                decision,
            ));
            Box::pin(async { Ok(()) })
        }
    }

    #[derive(Default)]
    struct MockData {
        sessions: Mutex<Vec<SessionInfo>>,
        permissions: Mutex<HashMap<String, Vec<PermissionRequest>>>,
        invalidated: Mutex<Vec<String>>,
        fail_sync: Mutex<bool>,
    }

    impl AutoApproverData for MockData {
        fn session_list(&self) -> Vec<SessionInfo> {
            self.sessions.lock().unwrap().clone()
        }
        fn session_get(&self, session_id: &str) -> Option<SessionInfo> {
            self.sessions
                .lock()
                .unwrap()
                .iter()
                .find(|s| s.id.as_str() == session_id)
                .cloned()
        }
        fn session_invalidate(&self, session_id: &str) {
            self.invalidated.lock().unwrap().push(session_id.to_owned());
        }
        fn session_sync(&self, _session_id: &str) -> BoxFuture<Result<(), String>> {
            let fail = *self.fail_sync.lock().unwrap();
            Box::pin(async move {
                if fail {
                    Err("sync failed".to_owned())
                } else {
                    Ok(())
                }
            })
        }
        fn session_permission_list(&self, session_id: &str) -> Vec<PermissionRequest> {
            self.permissions
                .lock()
                .unwrap()
                .get(session_id)
                .cloned()
                .unwrap_or_default()
        }
    }

    #[tokio::test]
    async fn approves_unprotected_events_skips_protected_and_deduplicates_responded() {
        let api = Arc::new(MockApi::default());
        let data = Arc::new(MockData::default());
        let events = create_open_code_event_source();

        let approver = create_permission_auto_approver(PermissionAutoApproverInput {
            api: Arc::clone(&api) as Arc<dyn AutoApproverApi>,
            data: Arc::clone(&data) as Arc<dyn AutoApproverData>,
            events: events.event.clone(),
            connection_status: Arc::new(|| ServerConnectionStatus::Connected),
            enabled: Arc::new(|| true),
            config: AutoApproverConfig {
                responded_limit: 2,
                retry_limit: 2,
                retry_delay_ms: 0,
            },
        });

        let normal = make_permission("per_1", "ses_1", false);
        let protected = make_permission("per_prot", "ses_1", true);

        events.publish(Arc::new(OpenCodeEvent {
            id: "evt_1".to_owned(),
            created: None,
            r#type: "permission.asked".to_owned(),
            location: None,
            data: serde_json::to_value(&normal).unwrap(),
        }));
        events.publish(Arc::new(OpenCodeEvent {
            id: "evt_2".to_owned(),
            created: None,
            r#type: "permission.asked".to_owned(),
            location: None,
            data: serde_json::to_value(&protected).unwrap(),
        }));
        tokio::task::yield_now().await;

        // Re-approving the same ID is deduplicated.
        approver.approve(normal).await;
        assert_eq!(
            *api.replies.lock().unwrap(),
            vec![("ses_1".to_owned(), "per_1".to_owned(), PermissionReply::Once)]
        );

        // Evicts oldest entry when exceeding responded_limit.
        approver.approve(make_permission("per_2", "ses_1", false)).await;
        approver.approve(make_permission("per_3", "ses_1", false)).await;
        assert_eq!(approver.state.lock().unwrap().responded.len(), 2);

        approver.dispose();
        events.publish(Arc::new(OpenCodeEvent {
            id: "evt_3".to_owned(),
            created: None,
            r#type: "permission.asked".to_owned(),
            location: None,
            data: serde_json::to_value(make_permission("per_4", "ses_1", false)).unwrap(),
        }));
        tokio::task::yield_now().await;
        assert_eq!(api.replies.lock().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn retries_failed_reply_and_incomplete_sweeps_up_to_retry_limit() {
        let api = Arc::new(MockApi::default());
        *api.active_ids.lock().unwrap() = Ok(vec!["ses_1".to_owned()]);
        api.pending_by_dir.lock().unwrap().insert(
            "/repo".to_owned(),
            vec![make_permission("per_retry", "ses_1", false)],
        );
        // Fail the first reply attempt so retry kicks in and succeeds on attempt 1.
        *api.fail_reply_times.lock().unwrap() = 1;

        let data = Arc::new(MockData::default());
        *data.sessions.lock().unwrap() = vec![make_session("ses_1", "/repo")];
        let events = create_open_code_event_source();

        let approver = create_permission_auto_approver(PermissionAutoApproverInput {
            api: Arc::clone(&api) as Arc<dyn AutoApproverApi>,
            data: Arc::clone(&data) as Arc<dyn AutoApproverData>,
            events: events.event.clone(),
            connection_status: Arc::new(|| ServerConnectionStatus::Connected),
            enabled: Arc::new(|| true),
            config: AutoApproverConfig {
                responded_limit: RESPONDED_LIMIT,
                retry_limit: 2,
                retry_delay_ms: 0,
            },
        });

        approver.on_connect_or_enable().await;
        assert_eq!(*data.invalidated.lock().unwrap(), vec!["ses_1"]);
        assert_eq!(
            *api.replies.lock().unwrap(),
            vec![(
                "ses_1".to_owned(),
                "per_retry".to_owned(),
                PermissionReply::Once
            )]
        );
        assert_eq!(*api.active_calls.lock().unwrap(), 1);

        // Incomplete sweep retries retry_limit times (1 initial + 2 retries = 3 calls).
        *data.fail_sync.lock().unwrap() = true;
        *api.active_calls.lock().unwrap() = 0;
        approver.on_connect_or_enable().await;
        assert_eq!(*api.active_calls.lock().unwrap(), 3);
    }

    #[tokio::test]
    async fn approves_pending_requests_loaded_into_local_store() {
        let api = Arc::new(MockApi::default());
        let data = Arc::new(MockData::default());
        *data.sessions.lock().unwrap() = vec![make_session("ses_idle", "/repo")];
        data.permissions.lock().unwrap().insert(
            "ses_idle".to_owned(),
            vec![make_permission("per_local", "ses_idle", false)],
        );
        let events = create_open_code_event_source();

        let approver = create_permission_auto_approver(PermissionAutoApproverInput {
            api: Arc::clone(&api) as Arc<dyn AutoApproverApi>,
            data: Arc::clone(&data) as Arc<dyn AutoApproverData>,
            events: events.event.clone(),
            connection_status: Arc::new(|| ServerConnectionStatus::Disconnected),
            enabled: Arc::new(|| true),
            config: AutoApproverConfig {
                responded_limit: RESPONDED_LIMIT,
                retry_limit: RETRY_LIMIT,
                retry_delay_ms: 0,
            },
        });

        approver.approve_local_store().await;
        assert_eq!(
            *api.replies.lock().unwrap(),
            vec![(
                "ses_idle".to_owned(),
                "per_local".to_owned(),
                PermissionReply::Once
            )]
        );
    }
}
