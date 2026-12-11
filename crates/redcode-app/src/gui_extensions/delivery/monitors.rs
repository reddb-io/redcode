//! 1:1 port of `packages/gui-extensions/src/delivery/monitors.ts`.
//!
//! Headless controller for session delivery monitors and linked native harness task inspection:
//! polls local monitors, root session metadata (to resolve linked harnesses), and selected
//! harness detail on a 5s cadence, and supports in-place monitor cancellation updates.

use crate::gui_extensions::delivery::resources_model::{
    DeliverySection, HarnessRunRef, delivery_resources,
};
use crate::gui_extensions::sdk::AbortSignal;
use crate::gui_extensions::sdk::host_apis::VisitToken;
use crate::schema::harness;
use crate::schema::monitor;
use crate::schema::session;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

/// Polling interval in milliseconds for monitors, session links, and native harness detail.
pub const MONITORS_REFETCH_INTERVAL_MS: u64 = 5_000;

/// Boxed `Send` future returned by async monitor client operations.
pub type MonitorFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Client surface required by [`DeliveryMonitors`].
pub trait DeliveryMonitorsClient: Send + Sync {
    fn get_session(
        &self,
        session_id: &str,
        signal: AbortSignal,
    ) -> MonitorFuture<Result<session::Info, String>>;

    fn read_harness(
        &self,
        run_id: &str,
        signal: AbortSignal,
    ) -> MonitorFuture<Result<harness::Detail, String>>;

    fn list_monitors(
        &self,
        session_id: &str,
        signal: AbortSignal,
    ) -> MonitorFuture<Result<Vec<monitor::Info>, String>>;

    fn cancel_monitor(
        &self,
        session_id: &str,
        monitor_id: &str,
        signal: AbortSignal,
    ) -> MonitorFuture<Result<monitor::Info, String>>;
}

/// Session view bound into [`DeliveryMonitorsProps`].
#[derive(Clone)]
pub struct DeliveryMonitorsSession {
    pub id: String,
    /// Root session id of this session's family (`server.data.session.root(session.id)`).
    pub root_session_id: String,
    pub visit: VisitToken,
    pub server_id: String,
    pub connected: bool,
    pub client: Arc<dyn DeliveryMonitorsClient>,
}

/// Reactive props passed to [`create_delivery_monitors`].
#[derive(Clone)]
pub struct DeliveryMonitorsProps {
    pub session: DeliveryMonitorsSession,
    pub visible: bool,
    pub section: DeliverySection,
}

/// Read-only view returned by [`DeliveryMonitors::snapshot`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryMonitorsSnapshot {
    pub items: Vec<monitor::Info>,
    pub loading: bool,
    pub unavailable: bool,
    pub refreshing: bool,
    pub connected: bool,
    pub cancelling: bool,
    pub cancel_failed: bool,
    pub harnesses: Vec<HarnessRunRef>,
    pub harness_links_loading: bool,
    pub harness_links_failed: bool,
    #[serde(rename = "harnessID")]
    pub harness_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native: Option<harness::Detail>,
    pub native_loading: bool,
    pub native_failed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct SessionKey {
    server_id: String,
    session_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct HarnessKey {
    server_id: String,
    run_id: String,
}

#[derive(Clone, Debug)]
struct QuerySlot<T> {
    data: Option<T>,
    pending: bool,
    fetching: bool,
    error: Option<String>,
    stale: bool,
}

impl<T> Default for QuerySlot<T> {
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
struct CancelMutationState {
    target: Option<SessionKey>,
    pending: bool,
    failed: bool,
}

#[derive(Clone, Debug, Default)]
struct VisitInspecting {
    visit: Option<VisitToken>,
    value: String,
}

struct DeliveryMonitorsInner {
    signal: AbortSignal,
    props: Mutex<DeliveryMonitorsProps>,
    inspecting: Mutex<VisitInspecting>,
    sessions: Mutex<HashMap<SessionKey, QuerySlot<session::Info>>>,
    natives: Mutex<HashMap<HarnessKey, QuerySlot<harness::Detail>>>,
    monitors: Mutex<HashMap<SessionKey, QuerySlot<Vec<monitor::Info>>>>,
    cancel: Mutex<CancelMutationState>,
}

impl DeliveryMonitorsInner {
    fn is_enabled(props: &DeliveryMonitorsProps) -> bool {
        props.visible && props.session.connected && props.section == DeliverySection::Monitors
    }

    fn root_key(props: &DeliveryMonitorsProps) -> SessionKey {
        SessionKey {
            server_id: props.session.server_id.clone(),
            session_id: props.session.root_session_id.clone(),
        }
    }

    fn monitor_key(props: &DeliveryMonitorsProps) -> SessionKey {
        SessionKey {
            server_id: props.session.server_id.clone(),
            session_id: props.session.id.clone(),
        }
    }

    fn inspecting_for(&self, visit: VisitToken) -> String {
        let state = self.inspecting.lock().unwrap();
        if state.visit == Some(visit) {
            state.value.clone()
        } else {
            String::new()
        }
    }

    async fn fetch_session(&self, key: SessionKey, client: Arc<dyn DeliveryMonitorsClient>) {
        {
            let mut map = self.sessions.lock().unwrap();
            let slot = map.entry(key.clone()).or_default();
            slot.fetching = true;
            slot.stale = false;
        }
        let result = client.get_session(&key.session_id, self.signal.clone()).await;
        let mut map = self.sessions.lock().unwrap();
        let slot = map.entry(key).or_default();
        slot.fetching = false;
        slot.pending = false;
        match result {
            Ok(info) => {
                slot.data = Some(info);
                slot.error = None;
            }
            Err(err) => {
                slot.error = Some(err);
            }
        }
    }

    async fn fetch_monitors(&self, key: SessionKey, client: Arc<dyn DeliveryMonitorsClient>) {
        {
            let mut map = self.monitors.lock().unwrap();
            let slot = map.entry(key.clone()).or_default();
            slot.fetching = true;
            slot.stale = false;
        }
        let result = client
            .list_monitors(&key.session_id, self.signal.clone())
            .await;
        let mut map = self.monitors.lock().unwrap();
        let slot = map.entry(key).or_default();
        slot.fetching = false;
        slot.pending = false;
        match result {
            Ok(list) => {
                slot.data = Some(list);
                slot.error = None;
            }
            Err(err) => {
                slot.error = Some(err);
            }
        }
    }

    async fn fetch_native(&self, key: HarnessKey, client: Arc<dyn DeliveryMonitorsClient>) {
        {
            let mut map = self.natives.lock().unwrap();
            let slot = map.entry(key.clone()).or_default();
            slot.fetching = true;
            slot.stale = false;
        }
        let result = client.read_harness(&key.run_id, self.signal.clone()).await;
        let mut map = self.natives.lock().unwrap();
        let slot = map.entry(key).or_default();
        slot.fetching = false;
        slot.pending = false;
        match result {
            Ok(detail) => {
                slot.data = Some(detail);
                slot.error = None;
            }
            Err(err) => {
                slot.error = Some(err);
            }
        }
    }

    fn selected_harness(&self, props: &DeliveryMonitorsProps) -> (Option<HarnessRunRef>, bool, bool) {
        let root_key = Self::root_key(props);
        let session_slot = self
            .sessions
            .lock()
            .unwrap()
            .get(&root_key)
            .cloned()
            .unwrap_or_default();
        let resources = delivery_resources(
            session_slot
                .data
                .as_ref()
                .and_then(|info| info.metadata.as_ref()),
        );
        let inspecting = self.inspecting_for(props.session.visit);
        let selected = resources
            .value
            .harnesses
            .into_iter()
            .find(|run| run.run_id == inspecting);
        (selected, session_slot.error.is_some(), resources.invalid)
    }
}

/// Controller returned by [`create_delivery_monitors`].
#[derive(Clone)]
pub struct DeliveryMonitors {
    inner: Arc<DeliveryMonitorsInner>,
}

impl DeliveryMonitors {
    /// Updates the active props (`session`, `visible`, `section`).
    pub fn set_props(&self, props: DeliveryMonitorsProps) {
        *self.inner.props.lock().unwrap() = props;
    }

    /// Whether monitor and session queries are enabled under the current props.
    pub fn enabled(&self) -> bool {
        let props = self.inner.props.lock().unwrap();
        DeliveryMonitorsInner::is_enabled(&props)
    }

    /// Active polling interval (`Some(5000)` when enabled).
    pub fn refetch_interval_ms(&self) -> Option<u64> {
        self.enabled().then_some(MONITORS_REFETCH_INTERVAL_MS)
    }

    /// Whether the native harness detail query is currently enabled.
    pub fn native_enabled(&self) -> bool {
        let props = self.inner.props.lock().unwrap().clone();
        if !DeliveryMonitorsInner::is_enabled(&props) {
            return false;
        }
        let (selected, session_err, invalid) = self.inner.selected_harness(&props);
        selected.is_some() && !session_err && !invalid
    }

    /// Synchronizes stale enabled queries (`monitors`, `session`, and `native`).
    pub async fn sync(&self) {
        let props = self.inner.props.lock().unwrap().clone();
        if !DeliveryMonitorsInner::is_enabled(&props) {
            return;
        }
        let mon_key = DeliveryMonitorsInner::monitor_key(&props);
        let root_key = DeliveryMonitorsInner::root_key(&props);
        let client = Arc::clone(&props.session.client);

        let need_mon = self
            .inner
            .monitors
            .lock()
            .unwrap()
            .get(&mon_key)
            .is_none_or(|s| s.stale);
        let need_session = self
            .inner
            .sessions
            .lock()
            .unwrap()
            .get(&root_key)
            .is_none_or(|s| s.stale);

        if need_mon && need_session {
            tokio::join!(
                self.inner.fetch_monitors(mon_key, Arc::clone(&client)),
                self.inner.fetch_session(root_key, Arc::clone(&client)),
            );
        } else if need_mon {
            self.inner.fetch_monitors(mon_key, Arc::clone(&client)).await;
        } else if need_session {
            self.inner.fetch_session(root_key, Arc::clone(&client)).await;
        }

        let (selected, session_err, invalid) = self.inner.selected_harness(&props);
        if let Some(run) = selected
            && !session_err
            && !invalid
        {
            let hkey = HarnessKey {
                server_id: props.session.server_id,
                run_id: run.run_id,
            };
            let need_native = self
                .inner
                .natives
                .lock()
                .unwrap()
                .get(&hkey)
                .is_none_or(|s| s.stale);
            if need_native {
                self.inner.fetch_native(hkey, client).await;
            }
        }
    }

    /// Computes the current UI snapshot (`snapshot()`).
    pub fn snapshot(&self) -> DeliveryMonitorsSnapshot {
        let props = self.inner.props.lock().unwrap().clone();
        let mon_key = DeliveryMonitorsInner::monitor_key(&props);
        let root_key = DeliveryMonitorsInner::root_key(&props);

        let query = self
            .inner
            .monitors
            .lock()
            .unwrap()
            .get(&mon_key)
            .cloned()
            .unwrap_or_default();
        let session_slot = self
            .inner
            .sessions
            .lock()
            .unwrap()
            .get(&root_key)
            .cloned()
            .unwrap_or_default();
        let resources = delivery_resources(
            session_slot
                .data
                .as_ref()
                .and_then(|info| info.metadata.as_ref()),
        );
        let inspecting = self.inner.inspecting_for(props.session.visit);
        let selected = resources
            .value
            .harnesses
            .iter()
            .find(|run| run.run_id == inspecting)
            .cloned();
        let run_id = selected
            .as_ref()
            .map(|r| r.run_id.clone())
            .unwrap_or_default();
        let native_slot = self
            .inner
            .natives
            .lock()
            .unwrap()
            .get(&HarnessKey {
                server_id: props.session.server_id.clone(),
                run_id: run_id.clone(),
            })
            .cloned()
            .unwrap_or_default();

        let cancel = self.inner.cancel.lock().unwrap().clone();
        let current = cancel.target.as_ref() == Some(&mon_key);

        DeliveryMonitorsSnapshot {
            items: query.data.unwrap_or_default(),
            loading: query.pending,
            unavailable: query.error.is_some(),
            refreshing: query.fetching || session_slot.fetching || native_slot.fetching,
            connected: props.session.connected,
            cancelling: current && cancel.pending,
            cancel_failed: current && cancel.failed,
            harnesses: resources.value.harnesses,
            harness_links_loading: session_slot.pending,
            harness_links_failed: session_slot.error.is_some() || resources.invalid,
            harness_id: run_id,
            native: if selected.is_some() {
                native_slot.data
            } else {
                None
            },
            native_loading: selected.is_some() && native_slot.pending,
            native_failed: selected.is_some() && native_slot.error.is_some(),
        }
    }

    /// Selects a linked harness run id for native task inspection within the current routing visit
    /// (`actions.inspectHarness`).
    pub fn inspect_harness(&self, run_id: impl Into<String>) {
        let visit = self.inner.props.lock().unwrap().session.visit;
        *self.inner.inspecting.lock().unwrap() = VisitInspecting {
            visit: Some(visit),
            value: run_id.into(),
        };
    }

    /// Refreshes monitors, session links, and (when a valid harness is selected) native harness
    /// details (`actions.refresh`).
    pub async fn refresh(&self) {
        let props = self.inner.props.lock().unwrap().clone();
        let mon_key = DeliveryMonitorsInner::monitor_key(&props);
        let root_key = DeliveryMonitorsInner::root_key(&props);
        let client = Arc::clone(&props.session.client);
        let (selected, session_err, invalid) = self.inner.selected_harness(&props);

        if let Some(run) = selected
            && !session_err
            && !invalid
        {
            let hkey = HarnessKey {
                server_id: props.session.server_id,
                run_id: run.run_id,
            };
            tokio::join!(
                self.inner.fetch_monitors(mon_key, Arc::clone(&client)),
                self.inner.fetch_session(root_key, Arc::clone(&client)),
                self.inner.fetch_native(hkey, client),
            );
        } else {
            tokio::join!(
                self.inner.fetch_monitors(mon_key, Arc::clone(&client)),
                self.inner.fetch_session(root_key, client),
            );
        }
    }

    /// Cancels a running monitor and updates its cached entry in place (`actions.cancel`).
    pub async fn cancel(&self, monitor_id: &str) -> Result<monitor::Info, String> {
        let props = self.inner.props.lock().unwrap().clone();
        let mon_key = DeliveryMonitorsInner::monitor_key(&props);
        let client = Arc::clone(&props.session.client);

        {
            let mut state = self.inner.cancel.lock().unwrap();
            state.target = Some(mon_key.clone());
            state.pending = true;
            state.failed = false;
        }

        let result = client
            .cancel_monitor(&mon_key.session_id, monitor_id, self.inner.signal.clone())
            .await;

        {
            let mut state = self.inner.cancel.lock().unwrap();
            state.pending = false;
            state.failed = result.is_err();
        }

        if let Ok(updated) = &result
            && !self.inner.signal.is_aborted()
        {
            let mut map = self.inner.monitors.lock().unwrap();
            if let Some(slot) = map.get_mut(&mon_key)
                && let Some(items) = slot.data.as_mut()
            {
                for item in items.iter_mut() {
                    if item.id == updated.id {
                        *item = updated.clone();
                    }
                }
            }
        }

        result
    }
}

/// Creates a delivery monitors controller (`createDeliveryMonitors`).
pub fn create_delivery_monitors(
    props: DeliveryMonitorsProps,
    signal: AbortSignal,
) -> DeliveryMonitors {
    DeliveryMonitors {
        inner: Arc::new(DeliveryMonitorsInner {
            signal,
            props: Mutex::new(props),
            inspecting: Mutex::new(VisitInspecting::default()),
            sessions: Mutex::new(HashMap::new()),
            natives: Mutex::new(HashMap::new()),
            monitors: Mutex::new(HashMap::new()),
            cancel: Mutex::new(CancelMutationState::default()),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::location;
    use crate::schema::money;
    use crate::schema::project;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session_id::SessionID;
    use crate::schema::token_usage;
    use serde_json::{Map, Value, json};

    struct MockMonitorsClient {
        session_info: Mutex<Result<session::Info, String>>,
        monitors: Mutex<Result<Vec<monitor::Info>, String>>,
        harness_details: Mutex<HashMap<String, Result<harness::Detail, String>>>,
        fail_cancel: Mutex<bool>,
    }

    impl DeliveryMonitorsClient for MockMonitorsClient {
        fn get_session(
            &self,
            _session_id: &str,
            _signal: AbortSignal,
        ) -> MonitorFuture<Result<session::Info, String>> {
            let res = self.session_info.lock().unwrap().clone();
            Box::pin(async move { res })
        }

        fn read_harness(
            &self,
            run_id: &str,
            _signal: AbortSignal,
        ) -> MonitorFuture<Result<harness::Detail, String>> {
            let res = self
                .harness_details
                .lock()
                .unwrap()
                .get(run_id)
                .cloned()
                .unwrap_or_else(|| Err("missing harness".to_owned()));
            Box::pin(async move { res })
        }

        fn list_monitors(
            &self,
            _session_id: &str,
            _signal: AbortSignal,
        ) -> MonitorFuture<Result<Vec<monitor::Info>, String>> {
            let res = self.monitors.lock().unwrap().clone();
            Box::pin(async move { res })
        }

        fn cancel_monitor(
            &self,
            _session_id: &str,
            monitor_id: &str,
            _signal: AbortSignal,
        ) -> MonitorFuture<Result<monitor::Info, String>> {
            if *self.fail_cancel.lock().unwrap() {
                return Box::pin(async { Err("cancel failed".to_owned()) });
            }
            let mut updated = sample_monitor(monitor_id, monitor::MonitorStatus::Cancelled);
            updated.delivery = monitor::DeliveryState::Suppressed;
            Box::pin(async move { Ok(updated) })
        }
    }

    fn sample_monitor(id: &str, status: monitor::MonitorStatus) -> monitor::Info {
        monitor::Info {
            id: id.to_owned(),
            session_id: SessionID::parse("ses_child").unwrap(),
            origin_message_id: None,
            command: "cargo test".to_owned(),
            workdir: "/repo".to_owned(),
            options: monitor::Options {
                mode: monitor::MonitorMode::Once,
                wait_ms: None,
                deadline_ms: Some(60_000),
                interval_ms: None,
                success_contains: None,
                failure_contains: None,
                success_regex: None,
                failure_regex: None,
                until: None,
                jitter: None,
            },
            probe: None,
            status,
            created: 1.0,
            updated: 2.0,
            attempts: 1,
            evidence: None,
            error: None,
            delivery: monitor::DeliveryState::Pending,
            cleanup: None,
            process: None,
            interrupted_by: None,
        }
    }

    fn sample_session(metadata: Option<Map<String, Value>>) -> session::Info {
        session::Info {
            id: SessionID::parse("ses_root").unwrap(),
            parent_id: None,
            fork: None,
            project_id: project::ID::new("proj_1"),
            agent: None,
            model: None,
            cost: money::USD(0.0),
            tokens: token_usage::Info::default(),
            outcome: None,
            time: session::Time {
                created: DateTimeUtcFromMillis(1),
                updated: DateTimeUtcFromMillis(1),
                idle: None,
                viewed: None,
                archived: None,
            },
            title: None,
            share: None,
            location: location::Ref {
                directory: AbsolutePath("/repo".to_owned()),
                workspace_id: None,
            },
            subpath: None,
            metadata,
            permissions: None,
            revert: None,
        }
    }

    fn sample_detail(run_id: &str) -> harness::Detail {
        harness::Detail {
            run: harness::Run {
                id: run_id.to_owned(),
                driver: harness::Driver::Codex,
                provider_instance_id: None,
                directory: AbsolutePath("/repo".to_owned()),
                model: None,
                host: None,
                account: None,
                effective_model: None,
                model_reroute: None,
                wait: None,
                effort: None,
                permission_mode: None,
                native_id: Some("nat_1".to_owned()),
                fork: None,
                state: harness::State::Running,
                created_at: "2026-01-01T00:00:00Z".to_owned(),
                detail: None,
                queued: 0,
                background_wait: None,
                delegation: None,
                computer_use: None,
                capabilities: harness::Capabilities::default(),
            },
            events: Vec::new(),
            requests: Vec::new(),
            tasks: Some(Vec::new()),
            todos: None,
        }
    }

    #[tokio::test]
    async fn lists_monitors_inspects_linked_harnesses_and_cancels_in_place() {
        let meta = json!({
            "redcode.delivery": {
                "version": 1,
                "pullRequests": [],
                "harnesses": [{ "runID": "run_1", "driver": "codex" }]
            }
        })
        .as_object()
        .cloned();

        let client = Arc::new(MockMonitorsClient {
            session_info: Mutex::new(Ok(sample_session(meta))),
            monitors: Mutex::new(Ok(vec![
                sample_monitor("mon_1", monitor::MonitorStatus::Running),
                sample_monitor("mon_2", monitor::MonitorStatus::Succeeded),
            ])),
            harness_details: Mutex::new(HashMap::from([(
                "run_1".to_owned(),
                Ok(sample_detail("run_1")),
            )])),
            fail_cancel: Mutex::new(false),
        });

        let visit = VisitToken::next();
        let ctrl = create_delivery_monitors(
            DeliveryMonitorsProps {
                session: DeliveryMonitorsSession {
                    id: "ses_child".to_owned(),
                    root_session_id: "ses_root".to_owned(),
                    visit,
                    server_id: "srv_1".to_owned(),
                    connected: true,
                    client: client.clone(),
                },
                visible: true,
                section: DeliverySection::Monitors,
            },
            AbortSignal::new(),
        );

        ctrl.sync().await;
        let snap = ctrl.snapshot();
        assert_eq!(snap.items.len(), 2);
        assert_eq!(snap.harnesses.len(), 1);
        assert_eq!(snap.harness_id, "");
        assert!(snap.native.is_none());

        // Inspecting linked harness loads native detail.
        ctrl.inspect_harness("run_1");
        assert!(ctrl.native_enabled());
        ctrl.sync().await;
        let snap2 = ctrl.snapshot();
        assert_eq!(snap2.harness_id, "run_1");
        assert_eq!(
            snap2.native.as_ref().map(|d| d.run.id.as_str()),
            Some("run_1")
        );

        // Cancelling a monitor patches the cached monitor entry in place.
        let cancelled = ctrl.cancel("mon_1").await.expect("cancel ok");
        assert_eq!(cancelled.status, monitor::MonitorStatus::Cancelled);
        let items = ctrl.snapshot().items;
        assert_eq!(items[0].status, monitor::MonitorStatus::Cancelled);
        assert_eq!(items[0].delivery, monitor::DeliveryState::Suppressed);
        assert_eq!(items[1].status, monitor::MonitorStatus::Succeeded);
    }

    #[tokio::test]
    async fn invalid_resource_annotations_mark_harness_links_failed_and_block_native_query() {
        let invalid_meta = json!({
            "redcode.delivery": { "version": 99 }
        })
        .as_object()
        .cloned();

        let client = Arc::new(MockMonitorsClient {
            session_info: Mutex::new(Ok(sample_session(invalid_meta))),
            monitors: Mutex::new(Ok(Vec::new())),
            harness_details: Mutex::new(HashMap::new()),
            fail_cancel: Mutex::new(true),
        });

        let ctrl = create_delivery_monitors(
            DeliveryMonitorsProps {
                session: DeliveryMonitorsSession {
                    id: "ses_1".to_owned(),
                    root_session_id: "ses_1".to_owned(),
                    visit: VisitToken::next(),
                    server_id: "srv_1".to_owned(),
                    connected: true,
                    client,
                },
                visible: true,
                section: DeliverySection::Monitors,
            },
            AbortSignal::new(),
        );

        ctrl.sync().await;
        ctrl.inspect_harness("run_1");
        assert!(!ctrl.native_enabled());
        let snap = ctrl.snapshot();
        assert!(snap.harness_links_failed);
        assert!(snap.harnesses.is_empty());
        assert!(ctrl.cancel("mon_1").await.is_err());
        assert!(ctrl.snapshot().cancel_failed);
    }
}
