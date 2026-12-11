//! 1:1 port of `packages/gui-extensions/src/delivery/automations.ts`.
//!
//! Headless controller for session delivery automations: manages MCP event catalog loading,
//! automation list polling, visit-scoped selection and run history polling, schedule label
//! formatting, and create/control/run/remove mutations with cache invalidation.

use crate::gui_extensions::delivery::resources_model::DeliverySection;
use crate::gui_extensions::sdk::AbortSignal;
use crate::gui_extensions::sdk::core::{ParamValue, Params};
use crate::gui_extensions::sdk::host_apis::VisitToken;
use crate::schema::automation;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

/// Polling interval in milliseconds for automation list and run history queries.
pub const AUTOMATIONS_REFETCH_INTERVAL_MS: u64 = 5_000;

/// Boxed `Send` future returned by async automation client operations.
pub type AutomationFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Mutation action accepted by [`DeliveryAutomations::change`] (`AutomationChange`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum AutomationChange {
    Create {
        input: automation::Input,
    },
    Control {
        id: String,
        enabled: bool,
    },
    Run {
        id: String,
        #[serde(rename = "runID")]
        run_id: automation::RunID,
    },
    Remove {
        id: String,
    },
}

/// One MCP push event descriptor returned by `automation.mcpEvents`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpEventDescriptor {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Response returned by `automation.mcpEvents`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpEventCatalog {
    #[serde(default)]
    pub servers: Vec<String>,
    #[serde(default)]
    pub events: Vec<McpEventDescriptor>,
}

/// Automation list item enriched with a localized `schedule_label`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryAutomationItem {
    #[serde(flatten)]
    pub info: automation::Info,
    pub schedule_label: String,
}

/// Client surface required by [`DeliveryAutomations`].
pub trait DeliveryAutomationsClient: Send + Sync {
    fn mcp_events(
        &self,
        session_id: &str,
        server: Option<&str>,
        signal: AbortSignal,
    ) -> AutomationFuture<Result<McpEventCatalog, String>>;

    fn list(
        &self,
        session_id: &str,
        include_events: bool,
        signal: AbortSignal,
    ) -> AutomationFuture<Result<Vec<automation::Info>, String>>;

    fn history(
        &self,
        session_id: &str,
        automation_id: &str,
        signal: AbortSignal,
    ) -> AutomationFuture<Result<Vec<automation::Run>, String>>;

    fn create(
        &self,
        session_id: &str,
        input: automation::Input,
        signal: AbortSignal,
    ) -> AutomationFuture<Result<(), String>>;

    fn create_conditional(
        &self,
        session_id: &str,
        input: automation::Input,
        signal: AbortSignal,
    ) -> AutomationFuture<Result<(), String>>;

    fn control(
        &self,
        session_id: &str,
        automation_id: &str,
        enabled: bool,
        signal: AbortSignal,
    ) -> AutomationFuture<Result<(), String>>;

    fn run(
        &self,
        session_id: &str,
        automation_id: &str,
        run_id: automation::RunID,
        signal: AbortSignal,
    ) -> AutomationFuture<Result<(), String>>;

    fn remove(
        &self,
        session_id: &str,
        automation_id: &str,
        signal: AbortSignal,
    ) -> AutomationFuture<Result<(), String>>;
}

/// Localization and abort-signal context required by [`DeliveryAutomations`].
pub trait DeliveryAutomationsContext: Send + Sync {
    fn signal(&self) -> AbortSignal;
    fn t(&self, key: &str, params: Option<&Params>) -> String;
    fn plural(&self, key: &str, count: u64, params: Option<&Params>) -> String;
}

/// Session view bound into [`DeliveryAutomationsProps`].
#[derive(Clone)]
pub struct DeliveryAutomationsSession {
    pub id: String,
    pub visit: VisitToken,
    pub server_id: String,
    pub server_name: String,
    pub connected: bool,
    pub session_title: Option<String>,
    pub location_directory: Option<String>,
    pub client: Arc<dyn DeliveryAutomationsClient>,
}

/// Reactive props passed to [`create_delivery_automations`].
#[derive(Clone)]
pub struct DeliveryAutomationsProps {
    pub session: DeliveryAutomationsSession,
    pub visible: bool,
    pub section: DeliverySection,
}

/// Read-only view returned by [`DeliveryAutomations::snapshot`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryAutomationsSnapshot {
    pub server_name: String,
    pub session_label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
    pub items: Vec<DeliveryAutomationItem>,
    pub selected: String,
    pub history: Vec<automation::Run>,
    pub history_failed: bool,
    pub history_loading: bool,
    pub connected: bool,
    pub loading: bool,
    pub unavailable: bool,
    pub refreshing: bool,
    pub pending: bool,
    pub failed: bool,
    pub event_servers: Vec<String>,
    pub supports_event_triggers: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct SessionKey {
    server_id: String,
    session_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct HistoryKey {
    server_id: String,
    session_id: String,
    automation_id: String,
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

impl<T> QuerySlot<T> {
    fn is_success(&self) -> bool {
        !self.pending && self.error.is_none() && self.data.is_some()
    }
}

#[derive(Clone, Debug, Default)]
struct ChangeMutationState {
    target: Option<SessionKey>,
    pending: bool,
    failed: bool,
}

#[derive(Clone, Debug, Default)]
struct VisitSelected {
    visit: Option<VisitToken>,
    value: String,
}

struct DeliveryAutomationsInner {
    ctx: Arc<dyn DeliveryAutomationsContext>,
    props: Mutex<DeliveryAutomationsProps>,
    selected: Mutex<VisitSelected>,
    mcp_catalog: Mutex<HashMap<SessionKey, QuerySlot<McpEventCatalog>>>,
    list: Mutex<HashMap<SessionKey, QuerySlot<Vec<automation::Info>>>>,
    history: Mutex<HashMap<HistoryKey, QuerySlot<Vec<automation::Run>>>>,
    change: Mutex<ChangeMutationState>,
}

impl DeliveryAutomationsInner {
    fn session_key(props: &DeliveryAutomationsProps) -> SessionKey {
        SessionKey {
            server_id: props.session.server_id.clone(),
            session_id: props.session.id.clone(),
        }
    }

    fn is_enabled(props: &DeliveryAutomationsProps) -> bool {
        props.visible && props.section == DeliverySection::Automations && props.session.connected
    }

    fn selected_for(&self, visit: VisitToken) -> String {
        let state = self.selected.lock().unwrap();
        if state.visit == Some(visit) {
            state.value.clone()
        } else {
            String::new()
        }
    }

    fn schedule_label(&self, schedule: &automation::Schedule) -> String {
        match schedule {
            automation::Schedule::Once { .. } => self.ctx.t("autoOnce", None),
            automation::Schedule::Interval { every_ms } => {
                let minutes = (*every_ms / 60_000).max(0) as u64;
                self.ctx.plural("autoEvery", minutes, None)
            }
            automation::Schedule::McpEvent { server, event, .. } => {
                let mut params = BTreeMap::new();
                params.insert("server".to_owned(), ParamValue::from(server.as_str()));
                params.insert("event".to_owned(), ParamValue::from(event.as_str()));
                self.ctx.t("autoMcpEventLabel", Some(&params))
            }
            automation::Schedule::FixedTime {
                time_of_day,
                time_zone,
                weekdays,
            } => {
                let sorted_unique: BTreeSet<i64> = weekdays.iter().copied().collect();
                let days = sorted_unique
                    .into_iter()
                    .map(|day| self.ctx.t(&format!("autoDay.{day}"), None))
                    .collect::<Vec<_>>()
                    .join(", ");
                let mut params = BTreeMap::new();
                params.insert("time".to_owned(), ParamValue::from(time_of_day.as_str()));
                params.insert("zone".to_owned(), ParamValue::from(time_zone.as_str()));
                params.insert("days".to_owned(), ParamValue::from(days));
                self.ctx.t("autoCalendarLabel", Some(&params))
            }
        }
    }

    async fn fetch_mcp_catalog(&self, key: SessionKey, client: Arc<dyn DeliveryAutomationsClient>) {
        {
            let mut map = self.mcp_catalog.lock().unwrap();
            let slot = map.entry(key.clone()).or_default();
            slot.fetching = true;
            slot.stale = false;
        }
        let result = client
            .mcp_events(&key.session_id, None, self.ctx.signal())
            .await;
        let mut map = self.mcp_catalog.lock().unwrap();
        let slot = map.entry(key).or_default();
        slot.fetching = false;
        slot.pending = false;
        match result {
            Ok(catalog) => {
                slot.data = Some(catalog);
                slot.error = None;
            }
            Err(err) => {
                slot.error = Some(err);
            }
        }
    }

    async fn fetch_list(&self, key: SessionKey, client: Arc<dyn DeliveryAutomationsClient>) {
        {
            let mut map = self.list.lock().unwrap();
            let slot = map.entry(key.clone()).or_default();
            slot.fetching = true;
            slot.stale = false;
        }
        let result = client.list(&key.session_id, true, self.ctx.signal()).await;
        let mut map = self.list.lock().unwrap();
        let slot = map.entry(key).or_default();
        slot.fetching = false;
        slot.pending = false;
        match result {
            Ok(items) => {
                slot.data = Some(items);
                slot.error = None;
            }
            Err(err) => {
                slot.error = Some(err);
            }
        }
    }

    async fn fetch_history(&self, key: HistoryKey, client: Arc<dyn DeliveryAutomationsClient>) {
        {
            let mut map = self.history.lock().unwrap();
            let slot = map.entry(key.clone()).or_default();
            slot.fetching = true;
            slot.stale = false;
        }
        let result = client
            .history(&key.session_id, &key.automation_id, self.ctx.signal())
            .await;
        let mut map = self.history.lock().unwrap();
        let slot = map.entry(key).or_default();
        slot.fetching = false;
        slot.pending = false;
        match result {
            Ok(runs) => {
                slot.data = Some(runs);
                slot.error = None;
            }
            Err(err) => {
                slot.error = Some(err);
            }
        }
    }
}

/// Controller returned by [`create_delivery_automations`].
#[derive(Clone)]
pub struct DeliveryAutomations {
    inner: Arc<DeliveryAutomationsInner>,
}

impl DeliveryAutomations {
    /// Updates the active props (`session`, `visible`, `section`).
    pub fn set_props(&self, props: DeliveryAutomationsProps) {
        *self.inner.props.lock().unwrap() = props;
    }

    /// Whether automation queries are active under the current props.
    pub fn enabled(&self) -> bool {
        let props = self.inner.props.lock().unwrap();
        DeliveryAutomationsInner::is_enabled(&props)
    }

    /// Refetch interval for the main automations list query (`Some(5000)` when enabled).
    pub fn refetch_interval_ms(&self) -> Option<u64> {
        self.enabled().then_some(AUTOMATIONS_REFETCH_INTERVAL_MS)
    }

    /// Whether history fetching is currently enabled (section enabled and selected id exists in list).
    pub fn history_enabled(&self) -> bool {
        let props = self.inner.props.lock().unwrap().clone();
        if !DeliveryAutomationsInner::is_enabled(&props) {
            return false;
        }
        let selected = self.inner.selected_for(props.session.visit);
        if selected.is_empty() {
            return false;
        }
        let key = DeliveryAutomationsInner::session_key(&props);
        self.inner
            .list
            .lock()
            .unwrap()
            .get(&key)
            .and_then(|slot| slot.data.as_ref())
            .is_some_and(|items| items.iter().any(|item| item.id.as_str() == selected))
    }

    /// Synchronizes any stale enabled queries (`mcpCatalog`, `list`, and `history`).
    pub async fn sync(&self) {
        let props = self.inner.props.lock().unwrap().clone();
        if !DeliveryAutomationsInner::is_enabled(&props) {
            return;
        }
        let key = DeliveryAutomationsInner::session_key(&props);
        let client = Arc::clone(&props.session.client);

        let need_mcp = self
            .inner
            .mcp_catalog
            .lock()
            .unwrap()
            .get(&key)
            .is_none_or(|s| s.stale);
        let need_list = self
            .inner
            .list
            .lock()
            .unwrap()
            .get(&key)
            .is_none_or(|s| s.stale);

        if need_mcp && need_list {
            tokio::join!(
                self.inner.fetch_mcp_catalog(key.clone(), Arc::clone(&client)),
                self.inner.fetch_list(key.clone(), Arc::clone(&client)),
            );
        } else if need_mcp {
            self.inner.fetch_mcp_catalog(key.clone(), Arc::clone(&client)).await;
        } else if need_list {
            self.inner.fetch_list(key.clone(), Arc::clone(&client)).await;
        }

        if self.history_enabled() {
            let selected = self.inner.selected_for(props.session.visit);
            let hkey = HistoryKey {
                server_id: key.server_id,
                session_id: key.session_id,
                automation_id: selected,
            };
            let need_history = self
                .inner
                .history
                .lock()
                .unwrap()
                .get(&hkey)
                .is_none_or(|s| s.stale);
            if need_history {
                self.inner.fetch_history(hkey, client).await;
            }
        }
    }

    /// Computes the current UI snapshot (`snapshot()`).
    pub fn snapshot(&self) -> DeliveryAutomationsSnapshot {
        let props = self.inner.props.lock().unwrap().clone();
        let key = DeliveryAutomationsInner::session_key(&props);
        let selected = self.inner.selected_for(props.session.visit);

        let list_slot = self
            .inner
            .list
            .lock()
            .unwrap()
            .get(&key)
            .cloned()
            .unwrap_or_default();
        let mcp_slot = self
            .inner
            .mcp_catalog
            .lock()
            .unwrap()
            .get(&key)
            .cloned()
            .unwrap_or_default();
        let history_slot = self
            .inner
            .history
            .lock()
            .unwrap()
            .get(&HistoryKey {
                server_id: key.server_id.clone(),
                session_id: key.session_id.clone(),
                automation_id: selected.clone(),
            })
            .cloned()
            .unwrap_or_default();

        let change = self.inner.change.lock().unwrap().clone();
        let current = change.target.as_ref() == Some(&key);

        let session_label = props
            .session
            .session_title
            .as_deref()
            .filter(|title| !title.is_empty())
            .unwrap_or(&props.session.id)
            .to_owned();

        let items = list_slot
            .data
            .unwrap_or_default()
            .into_iter()
            .map(|info| {
                let schedule_label = self.inner.schedule_label(&info.schedule);
                DeliveryAutomationItem {
                    info,
                    schedule_label,
                }
            })
            .collect();

        DeliveryAutomationsSnapshot {
            server_name: props.session.server_name,
            session_label,
            directory: props.session.location_directory,
            items,
            selected,
            history: history_slot.data.unwrap_or_default(),
            history_failed: history_slot.error.is_some(),
            history_loading: history_slot.pending,
            connected: props.session.connected,
            loading: list_slot.pending,
            unavailable: list_slot.error.is_some(),
            refreshing: list_slot.fetching,
            pending: current && change.pending,
            failed: current && change.failed,
            event_servers: mcp_slot
                .data
                .as_ref()
                .map(|c| c.servers.clone())
                .unwrap_or_default(),
            supports_event_triggers: mcp_slot.is_success(),
        }
    }

    /// Selects an automation id for inspection within the current routing visit (`actions.select`).
    pub fn select(&self, automation_id: impl Into<String>) {
        let visit = self.inner.props.lock().unwrap().session.visit;
        *self.inner.selected.lock().unwrap() = VisitSelected {
            visit: Some(visit),
            value: automation_id.into(),
        };
    }

    /// Resets mutation state (`actions.clear`).
    pub fn clear(&self) {
        *self.inner.change.lock().unwrap() = ChangeMutationState::default();
    }

    /// Refreshes automations, MCP catalog, and (when selected) run history (`actions.refresh`).
    pub async fn refresh(&self) {
        let props = self.inner.props.lock().unwrap().clone();
        let key = DeliveryAutomationsInner::session_key(&props);
        let client = Arc::clone(&props.session.client);
        let selected = self.inner.selected_for(props.session.visit);

        if selected.is_empty() {
            tokio::join!(
                self.inner.fetch_list(key.clone(), Arc::clone(&client)),
                self.inner.fetch_mcp_catalog(key, client),
            );
        } else {
            let hkey = HistoryKey {
                server_id: key.server_id.clone(),
                session_id: key.session_id.clone(),
                automation_id: selected,
            };
            tokio::join!(
                self.inner.fetch_list(key.clone(), Arc::clone(&client)),
                self.inner.fetch_mcp_catalog(key, Arc::clone(&client)),
                self.inner.fetch_history(hkey, client),
            );
        }
    }

    /// Executes an [`AutomationChange`] and invalidates automations & history on settle
    /// (`actions.change`).
    pub async fn change(&self, action: AutomationChange) -> Result<(), String> {
        let props = self.inner.props.lock().unwrap().clone();
        let key = DeliveryAutomationsInner::session_key(&props);
        let client = Arc::clone(&props.session.client);
        let signal = self.inner.ctx.signal();

        {
            let mut state = self.inner.change.lock().unwrap();
            state.target = Some(key.clone());
            state.pending = true;
            state.failed = false;
        }

        let result = match action {
            AutomationChange::Create { input } => {
                if input.condition.is_some() {
                    client
                        .create_conditional(&key.session_id, input, signal)
                        .await
                } else {
                    client.create(&key.session_id, input, signal).await
                }
            }
            AutomationChange::Control { id, enabled } => {
                client.control(&key.session_id, &id, enabled, signal).await
            }
            AutomationChange::Run { id, run_id } => {
                client.run(&key.session_id, &id, run_id, signal).await
            }
            AutomationChange::Remove { id } => {
                client.remove(&key.session_id, &id, signal).await
            }
        };

        {
            let mut state = self.inner.change.lock().unwrap();
            state.pending = false;
            state.failed = result.is_err();
        }

        if !self.inner.ctx.signal().is_aborted() {
            {
                let mut list = self.inner.list.lock().unwrap();
                if let Some(slot) = list.get_mut(&key) {
                    slot.stale = true;
                }
            }
            {
                let mut history = self.inner.history.lock().unwrap();
                for (hkey, slot) in history.iter_mut() {
                    if hkey.server_id == key.server_id && hkey.session_id == key.session_id {
                        slot.stale = true;
                    }
                }
            }
            let current_props = self.inner.props.lock().unwrap().clone();
            if DeliveryAutomationsInner::is_enabled(&current_props)
                && DeliveryAutomationsInner::session_key(&current_props) == key
            {
                self.inner.fetch_list(key.clone(), Arc::clone(&client)).await;
                if self.history_enabled() {
                    let selected = self.inner.selected_for(current_props.session.visit);
                    self.inner
                        .fetch_history(
                            HistoryKey {
                                server_id: key.server_id,
                                session_id: key.session_id,
                                automation_id: selected,
                            },
                            client,
                        )
                        .await;
                }
            }
        }

        result
    }

    /// Reads the MCP event catalog for a specific MCP server (`actions.eventCatalog`).
    pub async fn event_catalog(
        &self,
        server: &str,
        signal: AbortSignal,
    ) -> Result<McpEventCatalog, String> {
        let (session_id, client) = {
            let props = self.inner.props.lock().unwrap();
            (props.session.id.clone(), Arc::clone(&props.session.client))
        };
        client.mcp_events(&session_id, Some(server), signal).await
    }
}

/// Creates a delivery automations controller (`createDeliveryAutomations`).
pub fn create_delivery_automations(
    props: DeliveryAutomationsProps,
    ctx: Arc<dyn DeliveryAutomationsContext>,
) -> DeliveryAutomations {
    DeliveryAutomations {
        inner: Arc::new(DeliveryAutomationsInner {
            ctx,
            props: Mutex::new(props),
            selected: Mutex::new(VisitSelected::default()),
            mcp_catalog: Mutex::new(HashMap::new()),
            list: Mutex::new(HashMap::new()),
            history: Mutex::new(HashMap::new()),
            change: Mutex::new(ChangeMutationState::default()),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::delivery::i18n::en::lookup;
    use crate::schema::session_id::SessionID;
    use crate::schema::session_message;

    struct TestCtx {
        signal: AbortSignal,
    }

    impl TestCtx {
        fn new() -> Self {
            Self {
                signal: AbortSignal::new(),
            }
        }
    }

    fn interpolate(template: &str, params: Option<&Params>) -> String {
        let mut out = template.to_owned();
        if let Some(params) = params {
            for (k, v) in params {
                let replacement = match v {
                    ParamValue::String(s) => s.clone(),
                    ParamValue::Number(n) => {
                        if n.fract() == 0.0 {
                            format!("{}", *n as i64)
                        } else {
                            n.to_string()
                        }
                    }
                    ParamValue::Bool(b) => b.to_string(),
                };
                out = out.replace(&format!("{{{{{k}}}}}"), &replacement);
            }
        }
        out
    }

    impl DeliveryAutomationsContext for TestCtx {
        fn signal(&self) -> AbortSignal {
            self.signal.clone()
        }

        fn t(&self, key: &str, params: Option<&Params>) -> String {
            let raw = lookup(key).unwrap_or(key);
            interpolate(raw, params)
        }

        fn plural(&self, key: &str, count: u64, params: Option<&Params>) -> String {
            let suffix = if count == 1 { "one" } else { "other" };
            let raw = lookup(&format!("{key}.{suffix}")).unwrap_or(key);
            let mut merged = params.cloned().unwrap_or_default();
            merged.insert("count".to_owned(), ParamValue::Number(count as f64));
            interpolate(raw, Some(&merged))
        }
    }

    struct MockAutomationsClient {
        items: Mutex<Vec<automation::Info>>,
        runs: Mutex<HashMap<String, Vec<automation::Run>>>,
        servers: Mutex<Result<Vec<String>, String>>,
        calls: Mutex<Vec<String>>,
    }

    impl MockAutomationsClient {
        fn new(items: Vec<automation::Info>) -> Self {
            Self {
                items: Mutex::new(items),
                runs: Mutex::new(HashMap::new()),
                servers: Mutex::new(Ok(vec!["github".to_owned()])),
                calls: Mutex::new(Vec::new()),
            }
        }

        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl DeliveryAutomationsClient for MockAutomationsClient {
        fn mcp_events(
            &self,
            _session_id: &str,
            server: Option<&str>,
            _signal: AbortSignal,
        ) -> AutomationFuture<Result<McpEventCatalog, String>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("mcpEvents:{}", server.unwrap_or("*")));
            let res = self.servers.lock().unwrap().clone();
            let is_specific = server.is_some();
            Box::pin(async move {
                res.map(|servers| McpEventCatalog {
                    servers,
                    events: if is_specific {
                        vec![McpEventDescriptor {
                            name: "pr.opened".to_owned(),
                            description: Some("PR opened".to_owned()),
                        }]
                    } else {
                        Vec::new()
                    },
                })
            })
        }

        fn list(
            &self,
            _session_id: &str,
            include_events: bool,
            _signal: AbortSignal,
        ) -> AutomationFuture<Result<Vec<automation::Info>, String>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("list:{include_events}"));
            let items = self.items.lock().unwrap().clone();
            Box::pin(async move { Ok(items) })
        }

        fn history(
            &self,
            _session_id: &str,
            automation_id: &str,
            _signal: AbortSignal,
        ) -> AutomationFuture<Result<Vec<automation::Run>, String>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("history:{automation_id}"));
            let runs = self
                .runs
                .lock()
                .unwrap()
                .get(automation_id)
                .cloned()
                .unwrap_or_default();
            Box::pin(async move { Ok(runs) })
        }

        fn create(
            &self,
            _session_id: &str,
            input: automation::Input,
            _signal: AbortSignal,
        ) -> AutomationFuture<Result<(), String>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("create:{}", input.id));
            Box::pin(async { Ok(()) })
        }

        fn create_conditional(
            &self,
            _session_id: &str,
            input: automation::Input,
            _signal: AbortSignal,
        ) -> AutomationFuture<Result<(), String>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("createConditional:{}", input.id));
            Box::pin(async { Ok(()) })
        }

        fn control(
            &self,
            _session_id: &str,
            automation_id: &str,
            enabled: bool,
            _signal: AbortSignal,
        ) -> AutomationFuture<Result<(), String>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("control:{automation_id}:{enabled}"));
            Box::pin(async { Ok(()) })
        }

        fn run(
            &self,
            _session_id: &str,
            automation_id: &str,
            run_id: automation::RunID,
            _signal: AbortSignal,
        ) -> AutomationFuture<Result<(), String>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("run:{automation_id}:{run_id}"));
            Box::pin(async { Ok(()) })
        }

        fn remove(
            &self,
            _session_id: &str,
            automation_id: &str,
            _signal: AbortSignal,
        ) -> AutomationFuture<Result<(), String>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("remove:{automation_id}"));
            Box::pin(async { Ok(()) })
        }
    }

    fn info(id: &str, schedule: automation::Schedule) -> automation::Info {
        automation::Info {
            id: automation::ID::parse(id).unwrap(),
            title: format!("Task {id}"),
            prompt: "Run check".to_owned(),
            schedule,
            condition: None,
            session_id: SessionID::parse("ses_1").unwrap(),
            enabled: true,
            next_at: Some(automation::Timestamp(1_700_000_000_000)),
            created: automation::Timestamp(1_700_000_000_000),
            updated: automation::Timestamp(1_700_000_000_000),
        }
    }

    #[tokio::test]
    async fn formats_all_schedule_labels_and_resets_selection_across_visits() {
        let items = vec![
            info("auto_once", automation::Schedule::Once { at: automation::Timestamp(10) }),
            info("auto_1m", automation::Schedule::Interval { every_ms: 60_000 }),
            info("auto_5m", automation::Schedule::Interval { every_ms: 300_000 }),
            info(
                "auto_mcp",
                automation::Schedule::McpEvent {
                    server: "github".to_owned(),
                    event: "pr.opened".to_owned(),
                    arguments: None,
                },
            ),
            info(
                "auto_cal",
                automation::Schedule::FixedTime {
                    time_of_day: "09:30".to_owned(),
                    time_zone: "UTC".to_owned(),
                    weekdays: vec![5, 1, 5, 3],
                },
            ),
        ];
        let client = Arc::new(MockAutomationsClient::new(items));
        client.runs.lock().unwrap().insert(
            "auto_1m".to_owned(),
            vec![automation::Run {
                id: automation::RunID::parse("arun_1").unwrap(),
                automation_id: automation::ID::parse("auto_1m").unwrap(),
                inbox_id: session_message::ID::make("msg_1"),
                trigger: automation::RunTrigger::Manual,
                scheduled_at: automation::Timestamp(100),
                created: automation::Timestamp(100),
                updated: automation::Timestamp(100),
                status: automation::RunStatus::Admitted,
                delivery: Some(automation::RunDelivery::Confirmed),
                error: None,
            }],
        );

        let visit1 = VisitToken::next();
        let ctrl = create_delivery_automations(
            DeliveryAutomationsProps {
                session: DeliveryAutomationsSession {
                    id: "ses_1".to_owned(),
                    visit: visit1,
                    server_id: "srv_1".to_owned(),
                    server_name: "Local".to_owned(),
                    connected: true,
                    session_title: Some("Deploy".to_owned()),
                    location_directory: Some("/repo".to_owned()),
                    client: client.clone(),
                },
                visible: true,
                section: DeliverySection::Automations,
            },
            Arc::new(TestCtx::new()),
        );

        ctrl.sync().await;
        let snap = ctrl.snapshot();
        assert_eq!(snap.server_name, "Local");
        assert_eq!(snap.session_label, "Deploy");
        assert_eq!(snap.directory.as_deref(), Some("/repo"));
        assert!(snap.supports_event_triggers);
        assert_eq!(snap.event_servers, vec!["github"]);
        let labels: Vec<&str> = snap.items.iter().map(|i| i.schedule_label.as_str()).collect();
        assert_eq!(
            labels,
            vec![
                "One-time execution",
                "Every 1 minute",
                "Every 5 minutes",
                "github · pr.opened",
                "Monday, Wednesday, Friday at 09:30 · UTC",
            ]
        );

        // Selecting an existing automation enables history fetching.
        ctrl.select("auto_1m");
        assert!(ctrl.history_enabled());
        ctrl.sync().await;
        assert_eq!(ctrl.snapshot().history.len(), 1);

        // A new routing visit clears visit-scoped selection.
        let visit2 = VisitToken::next();
        ctrl.set_props(DeliveryAutomationsProps {
            session: DeliveryAutomationsSession {
                id: "ses_1".to_owned(),
                visit: visit2,
                server_id: "srv_1".to_owned(),
                server_name: "Local".to_owned(),
                connected: true,
                session_title: None,
                location_directory: None,
                client: client.clone(),
            },
            visible: true,
            section: DeliverySection::Automations,
        });
        let snap2 = ctrl.snapshot();
        assert_eq!(snap2.selected, "");
        assert_eq!(snap2.session_label, "ses_1");
        assert!(!ctrl.history_enabled());
    }

    #[tokio::test]
    async fn change_routes_conditional_vs_plain_create_and_all_control_mutations() {
        let client = Arc::new(MockAutomationsClient::new(Vec::new()));
        let ctrl = create_delivery_automations(
            DeliveryAutomationsProps {
                session: DeliveryAutomationsSession {
                    id: "ses_1".to_owned(),
                    visit: VisitToken::next(),
                    server_id: "srv_1".to_owned(),
                    server_name: "Local".to_owned(),
                    connected: true,
                    session_title: None,
                    location_directory: None,
                    client: client.clone(),
                },
                visible: true,
                section: DeliverySection::Automations,
            },
            Arc::new(TestCtx::new()),
        );

        let plain = automation::Input {
            id: automation::ID::parse("auto_plain").unwrap(),
            title: "Plain".to_owned(),
            prompt: "Check".to_owned(),
            schedule: automation::Schedule::Interval { every_ms: 60_000 },
            condition: None,
        };
        ctrl.change(AutomationChange::Create { input: plain })
            .await
            .unwrap();

        let conditional = automation::Input {
            id: automation::ID::parse("auto_cond").unwrap(),
            title: "Cond".to_owned(),
            prompt: "Check".to_owned(),
            schedule: automation::Schedule::Interval { every_ms: 60_000 },
            condition: Some(automation::Condition {
                probe: automation::ConditionProbe::Http {
                    url: "https://example.com/health".to_owned(),
                    method: None,
                    expect_status: None,
                    json_path: None,
                    equals: None,
                    contains: None,
                },
                when: automation::ConditionWhen::Matches,
                mode: Some(automation::ConditionMode::OnChange),
            }),
        };
        ctrl.change(AutomationChange::Create { input: conditional })
            .await
            .unwrap();

        ctrl.change(AutomationChange::Control {
            id: "auto_plain".to_owned(),
            enabled: false,
        })
        .await
        .unwrap();

        let run_id = automation::RunID::parse("arun_manual").unwrap();
        ctrl.change(AutomationChange::Run {
            id: "auto_plain".to_owned(),
            run_id,
        })
        .await
        .unwrap();

        ctrl.change(AutomationChange::Remove {
            id: "auto_plain".to_owned(),
        })
        .await
        .unwrap();

        let calls = client.calls();
        assert!(calls.contains(&"create:auto_plain".to_owned()));
        assert!(calls.contains(&"createConditional:auto_cond".to_owned()));
        assert!(calls.contains(&"control:auto_plain:false".to_owned()));
        assert!(calls.contains(&"run:auto_plain:arun_manual".to_owned()));
        assert!(calls.contains(&"remove:auto_plain".to_owned()));

        let catalog = ctrl
            .event_catalog("github", AbortSignal::new())
            .await
            .expect("event catalog");
        assert_eq!(catalog.events.len(), 1);
        assert_eq!(catalog.events[0].name, "pr.opened");
    }
}
