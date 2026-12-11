//! 1:1 port of `packages/gui-extensions/src/delivery/resources.ts`.
//!
//! Headless controller for delivery resources and skills: manages root session metadata, linked
//! pull requests and external harness runs (with optimistic session cache updates on save and
//! invalid-annotation protection), checkout skills listing, skill loading gated on idle session
//! status, and visit-scoped harness detail inspection on a 3s poll.

use crate::gui_extensions::delivery::resources_model::{
    DeliveryResourcesValue, DeliverySection, RESOURCE_KEY, ResourceChange, change_resources,
    delivery_resources,
};
use crate::gui_extensions::sdk::AbortSignal;
use crate::gui_extensions::sdk::core::Params;
use crate::gui_extensions::sdk::host_apis::VisitToken;
use crate::schema::harness;
use crate::schema::session;
use crate::schema::skill;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

/// Polling interval in milliseconds for session resources and harness list.
pub const RESOURCES_REFETCH_INTERVAL_MS: u64 = 5_000;

/// Polling interval in milliseconds for inspected harness detail.
pub const HARNESS_DETAIL_REFETCH_INTERVAL_MS: u64 = 3_000;

/// Boxed `Send` future returned by async delivery resource client operations.
pub type ResourceFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Client surface required by [`DeliveryResources`].
pub trait DeliveryResourcesClient: Send + Sync {
    fn get_session(
        &self,
        session_id: &str,
        signal: AbortSignal,
    ) -> ResourceFuture<Result<session::Info, String>>;

    fn update_session_metadata(
        &self,
        session_id: &str,
        metadata: Map<String, Value>,
        signal: AbortSignal,
    ) -> ResourceFuture<Result<(), String>>;

    fn list_harnesses(&self, signal: AbortSignal) -> ResourceFuture<Result<harness::Snapshot, String>>;

    fn read_harness(
        &self,
        run_id: &str,
        signal: AbortSignal,
    ) -> ResourceFuture<Result<harness::Detail, String>>;

    fn list_skills(
        &self,
        directory: &str,
        signal: AbortSignal,
    ) -> ResourceFuture<Result<Vec<skill::Info>, String>>;

    fn load_session_skill(
        &self,
        session_id: &str,
        skill_id: &str,
        resume: bool,
        signal: AbortSignal,
    ) -> ResourceFuture<Result<(), String>>;
}

/// Extension context services required by [`DeliveryResources`].
pub trait DeliveryResourcesContext: Send + Sync {
    fn signal(&self) -> AbortSignal;
    fn t(&self, key: &str, params: Option<&Params>) -> String;
    fn open_external(&self, url: &str);
}

/// Session view bound into [`DeliveryResourcesProps`].
#[derive(Clone)]
pub struct DeliveryResourcesSession {
    pub id: String,
    /// Root session id of the session family (`server.data.session.root(session.id)`).
    pub root_session_id: String,
    pub visit: VisitToken,
    pub server_id: String,
    pub directory: String,
    pub connected: bool,
    /// Current session runtime status string (`"running"` disables `can_load`).
    pub status: String,
    pub client: Arc<dyn DeliveryResourcesClient>,
}

/// Reactive props passed to [`create_delivery_resources`].
#[derive(Clone)]
pub struct DeliveryResourcesProps {
    pub session: DeliveryResourcesSession,
    pub visible: bool,
    pub section: DeliverySection,
}

/// Read-only view returned by [`DeliveryResources::snapshot`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryResourcesSnapshot {
    pub section: DeliverySection,
    pub resources: DeliveryResourcesValue,
    pub invalid: bool,
    pub ready: bool,
    pub refreshing: bool,
    pub loading: bool,
    pub unavailable: bool,
    pub runs: Vec<harness::Run>,
    pub skills: Vec<skill::Info>,
    pub saving: bool,
    pub save_failed: bool,
    pub loading_skill: bool,
    pub skill_failed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loaded_skill: Option<String>,
    pub can_load: bool,
    pub connected: bool,
    pub inspecting: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<harness::Detail>,
    pub detail_failed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct SessionKey {
    server_id: String,
    session_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct SkillsKey {
    server_id: String,
    directory: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct HarnessDetailKey {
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

impl<T> QuerySlot<T> {
    fn is_success(&self) -> bool {
        !self.pending && self.error.is_none() && self.data.is_some()
    }
}

#[derive(Clone, Debug, Default)]
struct SaveMutationState {
    target: Option<SessionKey>,
    pending: bool,
    failed: bool,
}

#[derive(Clone, Debug, Default)]
struct LoadSkillMutationState {
    target: Option<SessionKey>,
    skill: Option<String>,
    pending: bool,
    failed: bool,
    succeeded: bool,
}

#[derive(Clone, Debug, Default)]
struct VisitInspecting {
    visit: Option<VisitToken>,
    value: String,
}

struct DeliveryResourcesInner {
    ctx: Arc<dyn DeliveryResourcesContext>,
    props: Mutex<DeliveryResourcesProps>,
    inspecting: Mutex<VisitInspecting>,
    sessions: Mutex<HashMap<SessionKey, QuerySlot<session::Info>>>,
    harnesses: Mutex<HashMap<String, QuerySlot<harness::Snapshot>>>,
    skills: Mutex<HashMap<SkillsKey, QuerySlot<Vec<skill::Info>>>>,
    details: Mutex<HashMap<HarnessDetailKey, QuerySlot<harness::Detail>>>,
    save: Mutex<SaveMutationState>,
    load: Mutex<LoadSkillMutationState>,
}

impl DeliveryResourcesInner {
    fn is_enabled(props: &DeliveryResourcesProps) -> bool {
        props.visible && props.session.connected
    }

    fn root_key(props: &DeliveryResourcesProps) -> SessionKey {
        SessionKey {
            server_id: props.session.server_id.clone(),
            session_id: props.session.root_session_id.clone(),
        }
    }

    fn current_session_key(props: &DeliveryResourcesProps) -> SessionKey {
        SessionKey {
            server_id: props.session.server_id.clone(),
            session_id: props.session.id.clone(),
        }
    }

    fn skills_key(props: &DeliveryResourcesProps) -> SkillsKey {
        SkillsKey {
            server_id: props.session.server_id.clone(),
            directory: props.session.directory.clone(),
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

    fn selected_run(&self, props: &DeliveryResourcesProps) -> String {
        let root_key = Self::root_key(props);
        let session_slot = self.sessions.lock().unwrap().get(&root_key).cloned();
        let res = delivery_resources(
            session_slot
                .as_ref()
                .and_then(|slot| slot.data.as_ref())
                .and_then(|info| info.metadata.as_ref()),
        );
        let inspecting = self.inspecting_for(props.session.visit);
        if res
            .value
            .harnesses
            .iter()
            .any(|run| run.run_id == inspecting)
        {
            inspecting
        } else {
            String::new()
        }
    }

    async fn fetch_session(&self, key: SessionKey, client: Arc<dyn DeliveryResourcesClient>) {
        {
            let mut map = self.sessions.lock().unwrap();
            let slot = map.entry(key.clone()).or_default();
            slot.fetching = true;
            slot.stale = false;
        }
        let result = client.get_session(&key.session_id, self.ctx.signal()).await;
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

    async fn fetch_harnesses(&self, server_id: String, client: Arc<dyn DeliveryResourcesClient>) {
        {
            let mut map = self.harnesses.lock().unwrap();
            let slot = map.entry(server_id.clone()).or_default();
            slot.fetching = true;
            slot.stale = false;
        }
        let result = client.list_harnesses(self.ctx.signal()).await;
        let mut map = self.harnesses.lock().unwrap();
        let slot = map.entry(server_id).or_default();
        slot.fetching = false;
        slot.pending = false;
        match result {
            Ok(snapshot) => {
                slot.data = Some(snapshot);
                slot.error = None;
            }
            Err(err) => {
                slot.error = Some(err);
            }
        }
    }

    async fn fetch_skills(&self, key: SkillsKey, client: Arc<dyn DeliveryResourcesClient>) {
        {
            let mut map = self.skills.lock().unwrap();
            let slot = map.entry(key.clone()).or_default();
            slot.fetching = true;
            slot.stale = false;
        }
        let result = client.list_skills(&key.directory, self.ctx.signal()).await;
        let mut map = self.skills.lock().unwrap();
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

    async fn fetch_detail(&self, key: HarnessDetailKey, client: Arc<dyn DeliveryResourcesClient>) {
        {
            let mut map = self.details.lock().unwrap();
            let slot = map.entry(key.clone()).or_default();
            slot.fetching = true;
            slot.stale = false;
        }
        let result = client.read_harness(&key.run_id, self.ctx.signal()).await;
        let mut map = self.details.lock().unwrap();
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
}

/// Controller returned by [`create_delivery_resources`].
#[derive(Clone)]
pub struct DeliveryResources {
    inner: Arc<DeliveryResourcesInner>,
}

impl DeliveryResources {
    /// Updates the active props (`session`, `visible`, `section`).
    pub fn set_props(&self, props: DeliveryResourcesProps) {
        *self.inner.props.lock().unwrap() = props;
    }

    /// Active refetch interval for session & harnesses queries (`Some(5000)` on Resources).
    pub fn resources_refetch_interval_ms(&self) -> Option<u64> {
        let props = self.inner.props.lock().unwrap();
        (DeliveryResourcesInner::is_enabled(&props) && props.section == DeliverySection::Resources)
            .then_some(RESOURCES_REFETCH_INTERVAL_MS)
    }

    /// Active refetch interval for inspected harness detail (`Some(3000)` when selected on Resources).
    pub fn detail_refetch_interval_ms(&self) -> Option<u64> {
        let props = self.inner.props.lock().unwrap().clone();
        let selected = self.inner.selected_run(&props);
        (DeliveryResourcesInner::is_enabled(&props)
            && props.section == DeliverySection::Resources
            && !selected.is_empty())
        .then_some(HARNESS_DETAIL_REFETCH_INTERVAL_MS)
    }

    /// Synchronizes stale queries enabled for the active section (`Resources` or `Skills`).
    pub async fn sync(&self) {
        let props = self.inner.props.lock().unwrap().clone();
        if !DeliveryResourcesInner::is_enabled(&props) {
            return;
        }
        let client = Arc::clone(&props.session.client);

        match props.section {
            DeliverySection::Skills => {
                let skey = DeliveryResourcesInner::skills_key(&props);
                let need = self
                    .inner
                    .skills
                    .lock()
                    .unwrap()
                    .get(&skey)
                    .is_none_or(|s| s.stale);
                if need {
                    self.inner.fetch_skills(skey, client).await;
                }
            }
            DeliverySection::Resources => {
                let root_key = DeliveryResourcesInner::root_key(&props);
                let server_id = props.session.server_id.clone();

                let need_session = self
                    .inner
                    .sessions
                    .lock()
                    .unwrap()
                    .get(&root_key)
                    .is_none_or(|s| s.stale);
                let need_harnesses = self
                    .inner
                    .harnesses
                    .lock()
                    .unwrap()
                    .get(&server_id)
                    .is_none_or(|s| s.stale);

                if need_session && need_harnesses {
                    tokio::join!(
                        self.inner.fetch_session(root_key, Arc::clone(&client)),
                        self.inner.fetch_harnesses(server_id, Arc::clone(&client)),
                    );
                } else if need_session {
                    self.inner
                        .fetch_session(root_key, Arc::clone(&client))
                        .await;
                } else if need_harnesses {
                    self.inner
                        .fetch_harnesses(server_id, Arc::clone(&client))
                        .await;
                }

                let selected = self.inner.selected_run(&props);
                if !selected.is_empty() {
                    let dkey = HarnessDetailKey {
                        server_id: props.session.server_id,
                        run_id: selected,
                    };
                    let need_detail = self
                        .inner
                        .details
                        .lock()
                        .unwrap()
                        .get(&dkey)
                        .is_none_or(|s| s.stale);
                    if need_detail {
                        self.inner.fetch_detail(dkey, client).await;
                    }
                }
            }
            _ => {}
        }
    }

    /// Computes the current UI snapshot (`snapshot()`).
    pub fn snapshot(&self) -> DeliveryResourcesSnapshot {
        let props = self.inner.props.lock().unwrap().clone();
        let root_key = DeliveryResourcesInner::root_key(&props);
        let current_key = DeliveryResourcesInner::current_session_key(&props);
        let skills_key = DeliveryResourcesInner::skills_key(&props);

        let session_slot = self
            .inner
            .sessions
            .lock()
            .unwrap()
            .get(&root_key)
            .cloned()
            .unwrap_or_default();
        let harnesses_slot = self
            .inner
            .harnesses
            .lock()
            .unwrap()
            .get(&props.session.server_id)
            .cloned()
            .unwrap_or_default();
        let skills_slot = self
            .inner
            .skills
            .lock()
            .unwrap()
            .get(&skills_key)
            .cloned()
            .unwrap_or_default();

        let resources = delivery_resources(
            session_slot
                .data
                .as_ref()
                .and_then(|info| info.metadata.as_ref()),
        );
        let inspecting = self.inner.inspecting_for(props.session.visit);
        let selected = if resources
            .value
            .harnesses
            .iter()
            .any(|run| run.run_id == inspecting)
        {
            inspecting
        } else {
            String::new()
        };

        let detail_slot = self
            .inner
            .details
            .lock()
            .unwrap()
            .get(&HarnessDetailKey {
                server_id: props.session.server_id.clone(),
                run_id: selected.clone(),
            })
            .cloned()
            .unwrap_or_default();

        let save = self.inner.save.lock().unwrap().clone();
        let load = self.inner.load.lock().unwrap().clone();
        let current_save = save.target.as_ref() == Some(&root_key);
        let current_load = load.target.as_ref() == Some(&current_key);

        let enabled = DeliveryResourcesInner::is_enabled(&props);

        DeliveryResourcesSnapshot {
            section: props.section,
            resources: resources.value,
            invalid: resources.invalid,
            ready: session_slot.is_success(),
            refreshing: if props.section == DeliverySection::Skills {
                skills_slot.fetching
            } else {
                session_slot.fetching || harnesses_slot.fetching || detail_slot.fetching
            },
            loading: if props.section == DeliverySection::Resources {
                session_slot.pending || harnesses_slot.pending
            } else {
                skills_slot.pending
            },
            unavailable: if props.section == DeliverySection::Resources {
                session_slot.error.is_some() || harnesses_slot.error.is_some()
            } else {
                skills_slot.error.is_some()
            },
            runs: harnesses_slot
                .data
                .map(|snap| snap.runs)
                .unwrap_or_default(),
            skills: skills_slot.data.unwrap_or_default(),
            saving: current_save && save.pending,
            save_failed: current_save && save.failed,
            loading_skill: current_load && load.pending,
            skill_failed: current_load && load.failed,
            loaded_skill: if current_load && load.succeeded {
                load.skill
            } else {
                None
            },
            can_load: enabled && props.session.status != "running",
            connected: props.session.connected,
            inspecting: selected.clone(),
            detail: if selected.is_empty() {
                None
            } else {
                detail_slot.data
            },
            detail_failed: !selected.is_empty() && detail_slot.error.is_some(),
        }
    }

    /// Reads the root session, applies `change` to its delivery resource annotation, persists it,
    /// and updates the cached session entry (`actions.change`).
    pub async fn change(&self, change: ResourceChange) -> Result<Option<session::Info>, String> {
        let props = self.inner.props.lock().unwrap().clone();
        let root_key = DeliveryResourcesInner::root_key(&props);
        let client = Arc::clone(&props.session.client);

        {
            let mut state = self.inner.save.lock().unwrap();
            state.target = Some(root_key.clone());
            state.pending = true;
            state.failed = false;
        }

        let outcome: Result<Option<session::Info>, String> = async {
            let mut current = client
                .get_session(&root_key.session_id, self.inner.ctx.signal())
                .await?;
            if self.inner.ctx.signal().is_aborted() {
                return Ok(None);
            }
            let parsed = delivery_resources(current.metadata.as_ref());
            if parsed.invalid {
                return Err(self.inner.ctx.t("resourcesInvalid", None));
            }
            let next = change_resources(&parsed.value, change);
            let mut metadata = current.metadata.clone().unwrap_or_default();
            let encoded = serde_json::to_value(&next).map_err(|e| e.to_string())?;
            metadata.insert(RESOURCE_KEY.to_owned(), encoded);

            client
                .update_session_metadata(
                    &root_key.session_id,
                    metadata.clone(),
                    self.inner.ctx.signal(),
                )
                .await?;
            if self.inner.ctx.signal().is_aborted() {
                return Ok(None);
            }
            current.metadata = Some(metadata);
            Ok(Some(current))
        }
        .await;

        {
            let mut state = self.inner.save.lock().unwrap();
            state.pending = false;
            state.failed = outcome.is_err();
        }

        if let Ok(Some(updated)) = &outcome
            && !self.inner.ctx.signal().is_aborted()
        {
            let mut map = self.inner.sessions.lock().unwrap();
            let slot = map.entry(root_key).or_default();
            slot.data = Some(updated.clone());
            slot.pending = false;
            slot.error = None;
            slot.stale = false;
        }

        outcome
    }

    /// Loads a skill into the current session without resuming execution (`actions.loadSkill`).
    pub async fn load_skill(&self, skill: impl Into<String>) -> Result<(), String> {
        let skill = skill.into();
        let props = self.inner.props.lock().unwrap().clone();
        let key = DeliveryResourcesInner::current_session_key(&props);
        let client = Arc::clone(&props.session.client);

        {
            let mut state = self.inner.load.lock().unwrap();
            state.target = Some(key.clone());
            state.skill = Some(skill.clone());
            state.pending = true;
            state.failed = false;
            state.succeeded = false;
        }

        let result = client
            .load_session_skill(&key.session_id, &skill, false, self.inner.ctx.signal())
            .await;

        {
            let mut state = self.inner.load.lock().unwrap();
            state.pending = false;
            state.failed = result.is_err();
            state.succeeded = result.is_ok();
        }

        result
    }

    /// Refreshes either skills (on the Skills section) or session, harnesses, and selected harness
    /// detail (`actions.refresh`).
    pub async fn refresh(&self) {
        let props = self.inner.props.lock().unwrap().clone();
        let client = Arc::clone(&props.session.client);

        if props.section == DeliverySection::Skills {
            let skey = DeliveryResourcesInner::skills_key(&props);
            self.inner.fetch_skills(skey, client).await;
            return;
        }

        let root_key = DeliveryResourcesInner::root_key(&props);
        let server_id = props.session.server_id.clone();
        let selected = self.inner.selected_run(&props);

        if selected.is_empty() {
            tokio::join!(
                self.inner.fetch_session(root_key, Arc::clone(&client)),
                self.inner.fetch_harnesses(server_id, client),
            );
        } else {
            let dkey = HarnessDetailKey {
                server_id: props.session.server_id,
                run_id: selected,
            };
            tokio::join!(
                self.inner.fetch_session(root_key, Arc::clone(&client)),
                self.inner.fetch_harnesses(server_id, Arc::clone(&client)),
                self.inner.fetch_detail(dkey, client),
            );
        }
    }

    /// Opens an external URL through the host system service (`actions.openExternal`).
    pub fn open_external(&self, url: &str) {
        self.inner.ctx.open_external(url);
    }

    /// Sets the inspected harness run id for the current routing visit (`actions.inspect`).
    pub fn inspect(&self, run_id: impl Into<String>) {
        let visit = self.inner.props.lock().unwrap().session.visit;
        *self.inner.inspecting.lock().unwrap() = VisitInspecting {
            visit: Some(visit),
            value: run_id.into(),
        };
    }
}

/// Creates a delivery resources controller (`createDeliveryResources`).
pub fn create_delivery_resources(
    props: DeliveryResourcesProps,
    ctx: Arc<dyn DeliveryResourcesContext>,
) -> DeliveryResources {
    DeliveryResources {
        inner: Arc::new(DeliveryResourcesInner {
            ctx,
            props: Mutex::new(props),
            inspecting: Mutex::new(VisitInspecting::default()),
            sessions: Mutex::new(HashMap::new()),
            harnesses: Mutex::new(HashMap::new()),
            skills: Mutex::new(HashMap::new()),
            details: Mutex::new(HashMap::new()),
            save: Mutex::new(SaveMutationState::default()),
            load: Mutex::new(LoadSkillMutationState::default()),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::delivery::i18n::en::lookup;
    use crate::schema::location;
    use crate::schema::money;
    use crate::schema::project;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session_id::SessionID;
    use crate::schema::token_usage;
    use serde_json::json;

    struct TestCtx {
        signal: AbortSignal,
        opened: Mutex<Vec<String>>,
    }

    impl TestCtx {
        fn new() -> Self {
            Self {
                signal: AbortSignal::new(),
                opened: Mutex::new(Vec::new()),
            }
        }
    }

    impl DeliveryResourcesContext for TestCtx {
        fn signal(&self) -> AbortSignal {
            self.signal.clone()
        }

        fn t(&self, key: &str, _params: Option<&Params>) -> String {
            lookup(key).unwrap_or(key).to_owned()
        }

        fn open_external(&self, url: &str) {
            self.opened.lock().unwrap().push(url.to_owned());
        }
    }

    struct MockResourcesClient {
        session: Mutex<session::Info>,
        harnesses: Mutex<harness::Snapshot>,
        details: Mutex<HashMap<String, harness::Detail>>,
        skills: Mutex<Vec<skill::Info>>,
        loaded_skills: Mutex<Vec<(String, String, bool)>>,
    }

    impl DeliveryResourcesClient for MockResourcesClient {
        fn get_session(
            &self,
            _session_id: &str,
            _signal: AbortSignal,
        ) -> ResourceFuture<Result<session::Info, String>> {
            let info = self.session.lock().unwrap().clone();
            Box::pin(async move { Ok(info) })
        }

        fn update_session_metadata(
            &self,
            _session_id: &str,
            metadata: Map<String, Value>,
            _signal: AbortSignal,
        ) -> ResourceFuture<Result<(), String>> {
            self.session.lock().unwrap().metadata = Some(metadata);
            Box::pin(async { Ok(()) })
        }

        fn list_harnesses(
            &self,
            _signal: AbortSignal,
        ) -> ResourceFuture<Result<harness::Snapshot, String>> {
            let snap = self.harnesses.lock().unwrap().clone();
            Box::pin(async move { Ok(snap) })
        }

        fn read_harness(
            &self,
            run_id: &str,
            _signal: AbortSignal,
        ) -> ResourceFuture<Result<harness::Detail, String>> {
            let res = self
                .details
                .lock()
                .unwrap()
                .get(run_id)
                .cloned()
                .ok_or_else(|| "not found".to_owned());
            Box::pin(async move { res })
        }

        fn list_skills(
            &self,
            _directory: &str,
            _signal: AbortSignal,
        ) -> ResourceFuture<Result<Vec<skill::Info>, String>> {
            let list = self.skills.lock().unwrap().clone();
            Box::pin(async move { Ok(list) })
        }

        fn load_session_skill(
            &self,
            session_id: &str,
            skill_id: &str,
            resume: bool,
            _signal: AbortSignal,
        ) -> ResourceFuture<Result<(), String>> {
            self.loaded_skills.lock().unwrap().push((
                session_id.to_owned(),
                skill_id.to_owned(),
                resume,
            ));
            Box::pin(async { Ok(()) })
        }
    }

    fn base_session(metadata: Option<Map<String, Value>>) -> session::Info {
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

    fn make_run(id: &str) -> harness::Run {
        harness::Run {
            id: id.to_owned(),
            driver: harness::Driver::Claude,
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
            native_id: None,
            fork: None,
            state: harness::State::Ready,
            created_at: "2026-01-01T00:00:00Z".to_owned(),
            detail: None,
            queued: 0,
            background_wait: None,
            delegation: None,
            computer_use: None,
            capabilities: harness::Capabilities::default(),
        }
    }

    #[tokio::test]
    async fn saves_resources_preserving_unrelated_metadata_and_inspects_linked_harness() {
        let existing = json!({ "other.key": "kept" }).as_object().cloned();
        let run = make_run("run_1");
        let detail = harness::Detail {
            run: run.clone(),
            events: Vec::new(),
            requests: Vec::new(),
            tasks: None,
            todos: None,
        };
        let client = Arc::new(MockResourcesClient {
            session: Mutex::new(base_session(existing)),
            harnesses: Mutex::new(harness::Snapshot {
                providers: Vec::new(),
                runs: vec![run],
            }),
            details: Mutex::new(HashMap::from([("run_1".to_owned(), detail)])),
            skills: Mutex::new(vec![skill::Info {
                id: skill::ID("sk_1".to_owned()),
                name: skill::Name("deploy".to_owned()),
                description: Some("Deploy helper".to_owned()),
                autoinvoke: None,
                path: AbsolutePath("/repo/skills/deploy.md".to_owned()),
                content: "instructions".to_owned(),
            }]),
            loaded_skills: Mutex::new(Vec::new()),
        });
        let ctx = Arc::new(TestCtx::new());
        let visit = VisitToken::next();
        let ctrl = create_delivery_resources(
            DeliveryResourcesProps {
                session: DeliveryResourcesSession {
                    id: "ses_child".to_owned(),
                    root_session_id: "ses_root".to_owned(),
                    visit,
                    server_id: "srv_1".to_owned(),
                    directory: "/repo".to_owned(),
                    connected: true,
                    status: "idle".to_owned(),
                    client: client.clone(),
                },
                visible: true,
                section: DeliverySection::Resources,
            },
            ctx.clone(),
        );

        assert_eq!(ctrl.resources_refetch_interval_ms(), Some(5_000));
        assert_eq!(ctrl.detail_refetch_interval_ms(), None);
        ctrl.sync().await;
        assert!(ctrl.snapshot().ready);
        assert_eq!(ctrl.snapshot().runs.len(), 1);

        // Link PR and harness; unrelated metadata must survive.
        ctrl.change(ResourceChange::AddPr {
            url: "https://github.com/reddb-io/redcode/pull/7".to_owned(),
        })
        .await
        .unwrap();
        ctrl.change(ResourceChange::AddHarness {
            run_id: "run_1".to_owned(),
            driver: harness::Driver::Claude,
        })
        .await
        .unwrap();

        let snap = ctrl.snapshot();
        assert_eq!(
            snap.resources.pull_requests,
            vec!["https://github.com/reddb-io/redcode/pull/7"]
        );
        assert_eq!(snap.resources.harnesses.len(), 1);
        assert_eq!(
            client
                .session
                .lock()
                .unwrap()
                .metadata
                .as_ref()
                .and_then(|m| m.get("other.key")),
            Some(&json!("kept"))
        );

        // Inspecting linked harness enables 3s detail polling and fetches detail.
        ctrl.inspect("run_1");
        assert_eq!(ctrl.detail_refetch_interval_ms(), Some(3_000));
        ctrl.sync().await;
        assert_eq!(
            ctrl.snapshot().detail.as_ref().map(|d| d.run.id.as_str()),
            Some("run_1")
        );

        // open_external delegates to context.
        ctrl.open_external("https://github.com/reddb-io/redcode/pull/7");
        assert_eq!(
            *ctx.opened.lock().unwrap(),
            vec!["https://github.com/reddb-io/redcode/pull/7"]
        );

        // Switch to Skills section and load a skill with resume=false.
        ctrl.set_props(DeliveryResourcesProps {
            session: DeliveryResourcesSession {
                id: "ses_child".to_owned(),
                root_session_id: "ses_root".to_owned(),
                visit,
                server_id: "srv_1".to_owned(),
                directory: "/repo".to_owned(),
                connected: true,
                status: "idle".to_owned(),
                client: client.clone(),
            },
            visible: true,
            section: DeliverySection::Skills,
        });
        ctrl.sync().await;
        assert!(ctrl.snapshot().can_load);
        assert_eq!(ctrl.snapshot().skills.len(), 1);

        ctrl.load_skill("sk_1").await.unwrap();
        assert_eq!(ctrl.snapshot().loaded_skill.as_deref(), Some("sk_1"));
        assert_eq!(
            *client.loaded_skills.lock().unwrap(),
            vec![("ses_child".to_owned(), "sk_1".to_owned(), false)]
        );
    }

    #[tokio::test]
    async fn refuses_to_overwrite_invalid_resource_annotations_and_disables_load_when_running() {
        let invalid = json!({ "redcode.delivery": { "version": 2 } })
            .as_object()
            .cloned();
        let client = Arc::new(MockResourcesClient {
            session: Mutex::new(base_session(invalid)),
            harnesses: Mutex::new(harness::Snapshot {
                providers: Vec::new(),
                runs: Vec::new(),
            }),
            details: Mutex::new(HashMap::new()),
            skills: Mutex::new(Vec::new()),
            loaded_skills: Mutex::new(Vec::new()),
        });
        let ctrl = create_delivery_resources(
            DeliveryResourcesProps {
                session: DeliveryResourcesSession {
                    id: "ses_1".to_owned(),
                    root_session_id: "ses_1".to_owned(),
                    visit: VisitToken::next(),
                    server_id: "srv_1".to_owned(),
                    directory: "/repo".to_owned(),
                    connected: true,
                    status: "running".to_owned(),
                    client,
                },
                visible: true,
                section: DeliverySection::Resources,
            },
            Arc::new(TestCtx::new()),
        );

        ctrl.sync().await;
        assert!(ctrl.snapshot().invalid);
        assert!(!ctrl.snapshot().can_load);

        let err = ctrl
            .change(ResourceChange::AddPr {
                url: "https://github.com/a/b/pull/1".to_owned(),
            })
            .await
            .unwrap_err();
        assert_eq!(err, lookup("resourcesInvalid").unwrap());
        assert!(ctrl.snapshot().save_failed);
    }
}
