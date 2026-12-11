//! 1:1 port of `packages/app/src/providers/models/selection.tsx`.
//!
//! Headless local model, agent, and variant selection controller (Rule 6: no DOM/JSX).

use crate::providers::models::agent::{NamedAgent, resolve_agent};
use crate::providers::models::configured::{ConfiguredModel, ConfiguredModelHandle};
use crate::providers::models::models::{ListedModel, ModelsController};
use crate::providers::models::variant::{
    AgentModelRef as VariantAgentModelRef, AgentVariantConfig, ModelVariantConfig, SelectedVariant,
    VariantInput, cycle_model_variant, get_configured_agent_variant, resolve_model_variant,
};
use crate::runtime::persistence::schema::{de_optional_lossy, de_optional_nullable_lossy};
use crate::runtime::persistence::storage::{
    Persist, PersistedSyncStorage, PersistencePlatformHost, SyncStorage, persisted,
};
use crate::runtime::server::client::{OpenCodeEventSource, UnsubscribeFn};
use crate::runtime::server::global_sync::utils::{AgentListInput, normalize_agent_list};
use crate::runtime::server::scope::{ScopedKey, ServerScope};
use crate::runtime::server::types::{Agent, AgentMode, Provider};
use crate::schema::{connection, model as schema_model, model_presentation::ModelRef, session};
use crate::settings::model::SettingsModel;
use crate::ui::context::helper::{SimpleContext, create_simple_context};
use crate::util::encode::base64_encode;
use anyhow::Result;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

pub const LOCAL_CONTEXT_NAME: &str = "Local";
pub const WORKSPACE_KEY: &str = "__workspace__";

pub type SessionIdAccessorFn = Arc<dyn Fn() -> Option<String> + Send + Sync>;
pub type DirectoryAccessorFn = Arc<dyn Fn() -> String + Send + Sync>;

/// Model selection key matching `ModelKey` in `selection.tsx`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelKey {
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(rename = "modelID")]
    pub model_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<connection::Ref>,
}

impl ModelKey {
    pub fn new(provider_id: impl Into<String>, model_id: impl Into<String>) -> Self {
        Self {
            provider_id: provider_id.into(),
            model_id: model_id.into(),
            variant: None,
            connection: None,
        }
    }

    pub fn to_ref(&self) -> ModelRef {
        ModelRef {
            provider_id: self.provider_id.clone(),
            model_id: self.model_id.clone(),
        }
    }

    pub fn from_ref(value: ModelRef) -> Self {
        Self {
            provider_id: value.provider_id,
            model_id: value.model_id,
            variant: None,
            connection: None,
        }
    }

    pub fn from_configured(value: ConfiguredModel) -> Self {
        Self {
            provider_id: value.provider_id,
            model_id: value.model_id,
            variant: value.variant,
            connection: value.connection,
        }
    }
}

fn serialize_opt_nullable<S>(
    value: &Option<Option<String>>,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match value {
        None | Some(None) => serializer.serialize_none(),
        Some(Some(text)) => serializer.serialize_str(text),
    }
}

/// Per-agent remembered model/variant choice (`ChoiceSchema`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectionChoice {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "de_optional_lossy"
    )]
    pub model: Option<ModelKey>,
    /// `None` = unset (`undefined`), `Some(None)` = explicit default (`null`), `Some(Some(v))` = variant.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "serialize_opt_nullable",
        deserialize_with = "de_optional_nullable_lossy"
    )]
    pub variant: Option<Option<String>>,
}

/// Session or draft selection state (`StateSchema`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectionState {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "de_optional_lossy"
    )]
    pub model: Option<ModelKey>,
    /// `None` = unset (`undefined`), `Some(None)` = explicit default (`null`), `Some(Some(v))` = variant.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "serialize_opt_nullable",
        deserialize_with = "de_optional_nullable_lossy"
    )]
    pub variant: Option<Option<String>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "de_optional_lossy"
    )]
    pub agent: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "de_optional_lossy"
    )]
    pub choices: Option<BTreeMap<String, SelectionChoice>>,
}

/// Persisted workspace selection document (`{ session: Record<string, State | undefined> }`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelSelectionPersisted {
    #[serde(default)]
    pub session: BTreeMap<String, SelectionState>,
}

fn decode_optional_model_key(value: Option<&Value>) -> Option<ModelKey> {
    let val = value.filter(|v| !v.is_null())?;
    serde_json::from_value::<ModelKey>(val.clone()).ok()
}

fn decode_optional_nullable_string(value: Option<&Value>) -> Option<Option<String>> {
    match value {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::String(s)) => Some(Some(s.clone())),
        Some(_) => None,
    }
}

fn decode_choice(value: &Value) -> Option<SelectionChoice> {
    let obj = value.as_object()?;
    Some(SelectionChoice {
        model: decode_optional_model_key(obj.get("model")),
        variant: decode_optional_nullable_string(obj.get("variant")),
    })
}

fn decode_choices(value: Option<&Value>) -> Option<BTreeMap<String, SelectionChoice>> {
    let obj = value.filter(|v| !v.is_null())?.as_object()?;
    let mut out = BTreeMap::new();
    for (k, v) in obj {
        let decoded = decode_choice(v)?;
        out.insert(k.clone(), decoded);
    }
    Some(out)
}

fn decode_state(value: &Value) -> Option<SelectionState> {
    let obj = value.as_object()?;
    let agent = obj
        .get("agent")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Some(SelectionState {
        model: decode_optional_model_key(obj.get("model")),
        variant: decode_optional_nullable_string(obj.get("variant")),
        agent,
        choices: decode_choices(obj.get("choices")),
    })
}

/// Schema and legacy `pick` -> `session` migrator matching `ModelSelectionSchema` in `selection.tsx`.
pub struct ModelSelectionSchema;

impl ModelSelectionSchema {
    pub const WORKSPACE_KEY: &'static str = WORKSPACE_KEY;

    pub fn decode(raw: &Value) -> ModelSelectionPersisted {
        let Some(obj) = raw.as_object() else {
            return ModelSelectionPersisted::default();
        };

        let source: Map<String, Value> =
            if let Some(session_map) = obj.get("session").and_then(Value::as_object) {
                session_map.clone()
            } else if let Some(pick_map) = obj.get("pick").and_then(Value::as_object) {
                pick_map
                    .iter()
                    .filter(|(k, _)| k.as_str() != WORKSPACE_KEY)
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect()
            } else {
                Map::new()
            };

        let mut session = BTreeMap::new();
        for (id, entry) in &source {
            if let Some(decoded) = decode_state(entry) {
                session.insert(id.clone(), decoded);
            }
        }
        ModelSelectionPersisted { session }
    }

    pub fn encode(value: &ModelSelectionPersisted) -> Value {
        serde_json::to_value(value).unwrap_or_else(|_| serde_json::json!({ "session": {} }))
    }

    pub fn normalize(raw: &str) -> Option<String> {
        let parsed: Value = serde_json::from_str(raw).ok()?;
        let decoded = Self::decode(&parsed);
        serde_json::to_string(&decoded).ok()
    }
}

/// Minimal durable session projection read by `selection.tsx` (`data.session.get(id)`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DurableSession {
    pub agent: Option<String>,
    pub model: Option<schema_model::Ref>,
}

impl From<&session::Info> for DurableSession {
    fn from(info: &session::Info) -> Self {
        Self {
            agent: info.agent.as_ref().map(|a| a.as_str().to_owned()),
            model: info.model.clone(),
        }
    }
}

/// Selected model with optional active connection identity (`{ ...model, connection? }`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SelectedModel {
    #[serde(flatten)]
    pub model: ListedModel,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<connection::Ref>,
}

impl SelectedModel {
    pub fn id(&self) -> &str {
        self.model.id()
    }

    pub fn provider_id(&self) -> &str {
        self.model.provider_id()
    }

    pub fn name(&self) -> &str {
        &self.model.name
    }
}

/// Selection tracked while awaiting server commit acknowledgement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitSelection {
    pub agent: String,
    pub model: ModelKey,
    pub variant: Option<String>,
}

/// First-message fallback restore input (`session.restore(msg)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoreMessage {
    pub session_id: String,
    pub agent: String,
    pub model: ModelKey,
}

/// Read-model data surface consumed by [`LocalProvider`].
pub trait LocalDataSource: Send + Sync {
    fn agent_list(&self, directory: &str) -> Option<AgentListInput>;
    fn session_get(&self, session_id: &str) -> Option<DurableSession>;
    fn providers_all(&self, directory: &str) -> BTreeMap<String, Provider>;
    fn providers_connected(&self, directory: &str) -> Vec<Provider>;
}

/// Props accepted by [`LocalProvider`].
pub struct LocalProviderProps {
    pub session_id: SessionIdAccessorFn,
    pub directory: DirectoryAccessorFn,
    pub server_scope: ServerScope,
    pub models: ModelsController,
    pub settings: SettingsModel,
    pub configured_model: ConfiguredModelHandle,
    pub data: Arc<dyn LocalDataSource>,
    pub event_source: Option<OpenCodeEventSource>,
    pub persistence: Option<PersistencePlatformHost>,
}

static HANDOFF: LazyLock<Mutex<HashMap<String, SelectionState>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn handoff_key(scope: &ServerScope, dir: &str, id: &str) -> String {
    ScopedKey::from(scope, &[dir, id])
        .map(|k| k.as_str().to_owned())
        .unwrap_or_else(|_| format!("{}\0{dir}\0{id}", scope.as_str()))
}

struct AgentRef<'a>(&'a Agent);

impl NamedAgent for AgentRef<'_> {
    fn name(&self) -> &str {
        &self.0.name
    }

    fn color(&self) -> Option<&str> {
        self.0.color.as_deref()
    }
}

enum Patch<T> {
    Keep,
    Set(T),
}

struct StatePatch {
    agent: Patch<Option<String>>,
    model: Patch<Option<ModelKey>>,
    variant: Patch<Option<Option<String>>>,
    choices: Patch<Option<BTreeMap<String, SelectionChoice>>>,
}

impl Default for StatePatch {
    fn default() -> Self {
        Self {
            agent: Patch::Keep,
            model: Patch::Keep,
            variant: Patch::Keep,
            choices: Patch::Keep,
        }
    }
}

struct LocalStore {
    current: Option<String>,
    draft: Option<SelectionState>,
    promoting: Option<SelectionState>,
}

struct PendingEntry {
    token: u64,
    selection: SelectionState,
}

struct PersistenceHandle {
    key: String,
    storage: PersistedSyncStorage,
}

struct LocalInner {
    session_id: SessionIdAccessorFn,
    directory: DirectoryAccessorFn,
    server_scope: ServerScope,
    models: ModelsController,
    settings: SettingsModel,
    configured_model: ConfiguredModelHandle,
    data: Arc<dyn LocalDataSource>,
    store: Mutex<LocalStore>,
    saved: Mutex<ModelSelectionPersisted>,
    saved_ready: bool,
    persistence: Option<PersistenceHandle>,
    pending: Mutex<HashMap<String, PendingEntry>>,
    next_pending_token: AtomicU64,
    unsubscribes: Mutex<Vec<UnsubscribeFn>>,
}

impl Drop for LocalInner {
    fn drop(&mut self) {
        if let Ok(mut unsubs) = self.unsubscribes.lock() {
            for unsub in unsubs.drain(..) {
                unsub();
            }
        }
    }
}

fn normalized_variant_name(variant: &Option<Option<String>>) -> &str {
    variant.as_ref().and_then(|v| v.as_deref()).unwrap_or("default")
}

fn same_selection(a: &SelectionState, b: &SelectionState) -> bool {
    a.agent == b.agent
        && a.model.as_ref().map(|m| m.provider_id.as_str())
            == b.model.as_ref().map(|m| m.provider_id.as_str())
        && a.model.as_ref().map(|m| m.model_id.as_str())
            == b.model.as_ref().map(|m| m.model_id.as_str())
        && a.model.as_ref().and_then(|m| m.connection.as_ref())
            == b.model.as_ref().and_then(|m| m.connection.as_ref())
        && normalized_variant_name(&a.variant) == normalized_variant_name(&b.variant)
}

fn durable_to_state(session: &DurableSession) -> Option<SelectionState> {
    let model = session.model.as_ref()?;
    Some(SelectionState {
        agent: session.agent.clone(),
        model: Some(ModelKey {
            provider_id: model.provider_id.as_str().to_owned(),
            model_id: model.id.as_str().to_owned(),
            variant: None,
            connection: model.connection.clone(),
        }),
        variant: model.variant.as_ref().map(|v| Some(v.as_str().to_owned())),
        choices: None,
    })
}

/// Agent selection sub-API exposed on [`LocalController`].
#[derive(Clone)]
pub struct LocalAgent {
    controller: LocalController,
}

impl LocalAgent {
    pub fn list(&self) -> Vec<Agent> {
        self.controller.agent_list()
    }

    pub fn visible(&self) -> bool {
        self.controller.agents_visible()
    }

    pub fn name(&self) -> Option<String> {
        self.controller.agent_name()
    }

    pub fn current(&self) -> Option<Agent> {
        self.controller.agent_current()
    }

    pub fn set(&self, name: Option<&str>) {
        self.controller.agent_set(name);
    }

    pub fn move_by(&self, direction: i8) {
        self.controller.agent_move(direction);
    }
}

/// Variant selection sub-API exposed on [`ModelSelection`].
#[derive(Clone)]
pub struct ModelVariantSelection {
    controller: LocalController,
}

impl ModelVariantSelection {
    pub fn configured(&self) -> Option<String> {
        self.controller.variant_configured()
    }

    pub fn selected(&self) -> Option<Option<String>> {
        self.controller.variant_selected()
    }

    pub fn current(&self) -> Option<String> {
        self.controller.variant_current()
    }

    pub fn list(&self) -> Vec<String> {
        self.controller.variant_list()
    }

    pub fn set(&self, value: Option<&str>) {
        self.controller.variant_set(value);
    }

    pub fn cycle(&self) {
        self.controller.variant_cycle();
    }
}

/// Model selection sub-API matching `ModelSelection` and `useLocal().model` in `selection.tsx`.
#[derive(Clone)]
pub struct ModelSelection {
    controller: LocalController,
}

impl ModelSelection {
    pub fn ready(&self) -> bool {
        self.controller.inner.models.ready() && self.controller.inner.configured_model.ready()
    }

    pub fn current(&self) -> Option<SelectedModel> {
        self.controller.model_current()
    }

    pub fn recent(&self) -> Vec<ListedModel> {
        self.controller.model_recent()
    }

    pub fn list(&self) -> Vec<ListedModel> {
        self.controller.inner.models.list()
    }

    pub fn track_session_commit(
        &self,
        session_id: &str,
        selection: CommitSelection,
    ) -> UnsubscribeFn {
        self.controller.track_session_commit(session_id, selection)
    }

    pub fn cycle(&self, direction: i8) {
        self.controller.model_cycle(direction);
    }

    pub fn set(&self, item: Option<ModelKey>, recent: bool) {
        self.controller.model_set(item, recent);
    }

    pub fn visible(&self, item: &ModelKey) -> bool {
        self.controller.inner.models.visible(&item.to_ref())
    }

    pub fn set_visibility(&self, item: &ModelKey, visible: bool) {
        self.controller
            .inner
            .models
            .set_visibility(&item.to_ref(), visible);
    }

    pub fn variant(&self) -> ModelVariantSelection {
        ModelVariantSelection {
            controller: self.controller.clone(),
        }
    }
}

/// Session handoff & restoration sub-API exposed on [`LocalController`].
#[derive(Clone)]
pub struct LocalSession {
    controller: LocalController,
}

impl LocalSession {
    pub fn ready(&self) -> bool {
        self.controller.inner.saved_ready
    }

    pub fn reset(&self) {
        let mut store = self.controller.inner.store.lock().unwrap();
        store.draft = None;
        store.promoting = None;
    }

    pub fn promote(&self, dir: &str, session_id: &str, state: Option<SelectionState>) {
        self.controller.session_promote(dir, session_id, state);
    }

    pub fn restore(&self, msg: RestoreMessage) {
        self.controller.session_restore(msg);
    }
}

/// Headless local selection controller matching the object returned by `useLocal()`.
#[derive(Clone)]
pub struct LocalController {
    inner: Arc<LocalInner>,
}

impl LocalController {
    fn id(&self) -> Option<String> {
        (self.inner.session_id)().filter(|value| !value.is_empty())
    }

    fn dir(&self) -> String {
        (self.inner.directory)()
    }

    fn persist_saved(&self, snapshot: &ModelSelectionPersisted) {
        let Some(ref handle) = self.inner.persistence else {
            return;
        };
        if let Ok(serialized) = serde_json::to_string(snapshot) {
            handle.storage.set_item(&handle.key, &serialized);
        }
    }

    fn set_saved_session(&self, session_id: &str, value: Option<SelectionState>) {
        let snapshot = {
            let mut saved = self.inner.saved.lock().unwrap();
            match value {
                Some(state) => {
                    saved.session.insert(session_id.to_owned(), state);
                }
                None => {
                    saved.session.remove(session_id);
                }
            }
            saved.clone()
        };
        self.persist_saved(&snapshot);
    }

    fn agent_list(&self) -> Vec<Agent> {
        let dir = self.dir();
        let raw = self
            .inner
            .data
            .agent_list(&dir)
            .unwrap_or_else(|| AgentListInput::Normalized(Vec::new()));
        normalize_agent_list(raw)
            .into_iter()
            .filter(|item| item.mode != AgentMode::Subagent && !item.hidden.unwrap_or(false))
            .collect()
    }

    fn agents_visible(&self) -> bool {
        self.inner.settings.visibility().agent()
    }

    fn connected_ids(&self) -> HashSet<String> {
        let dir = self.dir();
        self.inner
            .data
            .providers_connected(&dir)
            .into_iter()
            .map(|p| p.id)
            .collect()
    }

    fn valid_model(&self, model: &ModelKey) -> bool {
        let dir = self.dir();
        let all = self.inner.data.providers_all(&dir);
        all.get(&model.provider_id)
            .is_some_and(|provider| provider.models.contains_key(&model.model_id))
            && self.connected_ids().contains(&model.provider_id)
    }

    fn valid_model_ref(&self, model: &ModelRef) -> bool {
        self.valid_model(&ModelKey::from_ref(model.clone()))
    }

    fn pick_agent(&self, name: Option<&str>) -> Option<Agent> {
        let items = self.agent_list();
        let refs: Vec<AgentRef<'_>> = items.iter().map(AgentRef).collect();
        resolve_agent(&refs, name).map(|wrapped| wrapped.0.clone())
    }

    fn sync_current_agent_effect(&self) {
        let items = self.agent_list();
        let mut store = self.inner.store.lock().unwrap();
        if items.is_empty() {
            if store.current.is_some() {
                store.current = None;
            }
            return;
        }
        if items
            .iter()
            .any(|item| Some(item.name.as_str()) == store.current.as_deref())
        {
            return;
        }
        store.current = items.first().map(|item| item.name.clone());
    }

    fn sync_handoff_effect(&self) {
        let Some(session) = self.id() else {
            return;
        };
        let key = handoff_key(&self.inner.server_scope, &self.dir(), &session);
        let next = HANDOFF.lock().unwrap().get(&key).cloned();
        let Some(next) = next else {
            return;
        };

        let already_saved = self
            .inner
            .saved
            .lock()
            .unwrap()
            .session
            .contains_key(&session);
        if already_saved {
            HANDOFF.lock().unwrap().remove(&key);
            self.inner.store.lock().unwrap().promoting = None;
            return;
        }

        self.set_saved_session(&session, Some(next));
        HANDOFF.lock().unwrap().remove(&key);
        self.inner.store.lock().unwrap().promoting = None;
    }

    /// Re-runs reactive effects (agent-list normalization and session handoff absorption).
    pub fn sync(&self) {
        self.sync_current_agent_effect();
        self.sync_handoff_effect();
    }

    /// Unsubscribes server event listeners attached to this controller.
    pub fn dispose(&self) {
        let mut unsubs = self.inner.unsubscribes.lock().unwrap();
        for unsub in unsubs.drain(..) {
            unsub();
        }
    }

    fn scope_state(&self) -> Option<SelectionState> {
        let Some(session) = self.id() else {
            let store = self.inner.store.lock().unwrap();
            return store.draft.clone().or_else(|| store.promoting.clone());
        };

        if let Some(existing) = self.inner.saved.lock().unwrap().session.get(&session).cloned() {
            return Some(existing);
        }

        let key = handoff_key(&self.inner.server_scope, &self.dir(), &session);
        HANDOFF.lock().unwrap().get(&key).cloned()
    }

    fn durable(&self) -> Option<DurableSession> {
        let session = self.id()?;
        self.inner.data.session_get(&session)
    }

    fn selected_agent(&self) -> Option<String> {
        self.scope_state()
            .and_then(|s| s.agent)
            .or_else(|| self.durable().and_then(|d| d.agent))
    }

    fn agent_current(&self) -> Option<Agent> {
        let name = self.selected_agent();
        // Session identity survives incomplete agent catalog updates.
        if self.id().is_some()
            && let Some(ref requested) = name
        {
            return self
                .agent_list()
                .into_iter()
                .find(|item| item.name == *requested);
        }
        let fallback_name = name.or_else(|| {
            if self.agents_visible() {
                self.inner.store.lock().unwrap().current.clone()
            } else {
                Some("build".to_owned())
            }
        });
        self.pick_agent(fallback_name.as_deref())
    }

    fn agent_name(&self) -> Option<String> {
        self.selected_agent()
            .or_else(|| self.agent_current().map(|a| a.name))
    }

    fn agent_set(&self, name: Option<&str>) {
        let Some(item) = self.pick_agent(name) else {
            self.inner.store.lock().unwrap().current = None;
            return;
        };

        let previous = self.snapshot();
        if previous.agent.as_deref() == Some(item.name.as_str()) {
            return;
        }

        let prev = self.scope_state();
        let mut choices = prev.and_then(|s| s.choices).unwrap_or_default();
        if let Some(prev_agent) = previous.agent {
            choices.insert(
                prev_agent,
                SelectionChoice {
                    model: previous.model,
                    variant: previous.variant,
                },
            );
        }

        self.inner.store.lock().unwrap().current = Some(item.name.clone());

        let remembered = choices.get(&item.name).cloned();
        self.write_state(StatePatch {
            agent: Patch::Set(Some(item.name)),
            model: Patch::Set(remembered.as_ref().and_then(|c| c.model.clone())),
            variant: Patch::Set(remembered.and_then(|c| c.variant)),
            choices: Patch::Set(Some(choices)),
        });

        // Pin both choices while the agent and model acknowledgments arrive separately.
        if let Some(selected) = self.model_current() {
            self.model_set(
                Some(ModelKey {
                    provider_id: selected.model.provider.id,
                    model_id: selected.model.model.id,
                    variant: None,
                    connection: selected.connection,
                }),
                false,
            );
        }
    }

    fn agent_move(&self, direction: i8) {
        let items = self.agent_list();
        if items.is_empty() {
            self.inner.store.lock().unwrap().current = None;
            return;
        }
        let current_name = self.agent_current().map(|a| a.name);
        let idx = current_name
            .as_deref()
            .and_then(|name| items.iter().position(|item| item.name == name))
            .map(|i| i as isize)
            .unwrap_or(-1);
        let mut next = idx + (direction as isize);
        if next < 0 {
            next = (items.len() - 1) as isize;
        }
        if next >= items.len() as isize {
            next = 0;
        }
        if let Some(item) = items.get(next as usize) {
            self.agent_set(Some(&item.name));
        }
    }

    fn recent_model(&self) -> Option<ModelKey> {
        for item in self.inner.models.recent().list() {
            let key = ModelKey::from_ref(item);
            if self.valid_model(&key) {
                return Some(key);
            }
        }
        None
    }

    fn default_model(&self) -> Option<ModelKey> {
        let dir = self.dir();
        for provider in self.inner.data.providers_connected(&dir) {
            let Some(first) = provider.models.values().next() else {
                continue;
            };
            let key = ModelKey::new(provider.id.clone(), first.id.clone());
            if self.valid_model(&key) {
                return Some(key);
            }
        }
        None
    }

    fn fallback_model(&self) -> Option<ModelKey> {
        if let Some(configured) = self
            .inner
            .configured_model
            .model()
            .map(ModelKey::from_configured)
            && self.valid_model(&configured)
        {
            return Some(configured);
        }
        if let Some(recent) = self.recent_model()
            && self.valid_model(&recent)
        {
            return Some(recent);
        }
        if let Some(default) = self.default_model()
            && self.valid_model(&default)
        {
            return Some(default);
        }
        None
    }

    fn model_current(&self) -> Option<SelectedModel> {
        if !self.inner.configured_model.ready() {
            return None;
        }

        let session = self.durable();
        let current_agent_name = self.agent_name();
        let committed = session.as_ref().and_then(|s| {
            if s.agent.is_some() && s.agent != current_agent_name {
                None
            } else {
                s.model.as_ref().map(|m| ModelKey {
                    provider_id: m.provider_id.as_str().to_owned(),
                    model_id: m.id.as_str().to_owned(),
                    variant: None,
                    connection: m.connection.clone(),
                })
            }
        });

        // Explicit selections remain pinned even if their provider is temporarily unavailable.
        let item: ModelKey = self
            .scope_state()
            .and_then(|s| s.model)
            .or(committed)
            .or_else(|| {
                self.inner
                    .configured_model
                    .principal()
                    .map(ModelKey::from_configured)
            })
            .or_else(|| {
                self.agent_current()
                    .and_then(|a| a.model)
                    .map(|m| ModelKey::new(m.provider_id, m.model_id))
            })
            .or_else(|| {
                self.inner
                    .configured_model
                    .model()
                    .map(ModelKey::from_configured)
            })
            .or_else(|| self.fallback_model())?;

        let found = self.inner.models.find(&item.to_ref())?;
        Some(SelectedModel {
            model: found,
            connection: item.connection,
        })
    }

    fn variant_configured(&self) -> Option<String> {
        let item = self.agent_current()?;
        let selected_model = self.model_current()?;
        let model_cfg = ModelVariantConfig {
            provider_id: selected_model.provider_id(),
            model_id: selected_model.id(),
            has_variants: selected_model.model.model.variants.is_some(),
        };

        let agent_cfg = AgentVariantConfig {
            model: item.model.as_ref().map(|m| VariantAgentModelRef {
                provider_id: m.provider_id.as_str(),
                model_id: m.model_id.as_str(),
            }),
            variant: item.variant.as_deref(),
        };
        if let Some(found) = get_configured_agent_variant(Some(&agent_cfg), Some(&model_cfg)) {
            return Some(found.to_owned());
        }

        let global = self.inner.configured_model.model();
        let global_cfg = AgentVariantConfig {
            model: global.as_ref().map(|m| VariantAgentModelRef {
                provider_id: m.provider_id.as_str(),
                model_id: m.model_id.as_str(),
            }),
            variant: global.as_ref().and_then(|m| m.variant.as_deref()),
        };
        get_configured_agent_variant(Some(&global_cfg), Some(&model_cfg)).map(str::to_owned)
    }

    fn variant_selected(&self) -> Option<Option<String>> {
        if let Some(draft) = self.scope_state()
            && let Some(ref draft_model) = draft.model
            && self.valid_model(draft_model)
        {
            return draft.variant;
        }

        let session = self.durable()?;
        if session.agent.is_some() && session.agent != self.agent_name() {
            return None;
        }
        let value = session.model?;
        let key = ModelKey::new(value.provider_id.as_str(), value.id.as_str());
        if self.valid_model(&key) {
            return Some(value.variant.map(|v| v.as_str().to_owned()));
        }
        None
    }

    fn variant_list(&self) -> Vec<String> {
        let Some(item) = self.model_current() else {
            return Vec::new();
        };
        match item.model.model.variants {
            Some(ref variants) => variants.keys().cloned().collect(),
            None => Vec::new(),
        }
    }

    fn variant_current(&self) -> Option<String> {
        let model = self.model_current();
        let variants = self.variant_list();
        let variant_refs: Vec<&str> = variants.iter().map(String::as_str).collect();
        let selected_owned = self.variant_selected();
        let selected = match selected_owned {
            None => SelectedVariant::Unset,
            Some(None) => SelectedVariant::Default,
            Some(Some(ref name)) => SelectedVariant::Named(name.as_str()),
        };
        let configured = self.variant_configured();
        let preferred = model.as_ref().and_then(|m| {
            self.inner.models.variant().get(&ModelRef {
                provider_id: m.provider_id().to_owned(),
                model_id: m.id().to_owned(),
            })
        });

        resolve_model_variant(VariantInput {
            variants: &variant_refs,
            selected,
            configured: configured.as_deref(),
            preferred: preferred.as_deref(),
        })
        .map(str::to_owned)
    }

    fn variant_set(&self, value: Option<&str>) {
        let Some(model) = self.model_current() else {
            return;
        };
        let key = ModelKey {
            provider_id: model.provider_id().to_owned(),
            model_id: model.id().to_owned(),
            variant: None,
            connection: model.connection.clone(),
        };
        self.write_state(StatePatch {
            model: Patch::Set(Some(key.clone())),
            variant: Patch::Set(Some(value.map(str::to_owned))),
            ..Default::default()
        });
        self.inner.models.variant().set(&key.to_ref(), value);
    }

    fn variant_cycle(&self) {
        let items = self.variant_list();
        if items.is_empty() {
            return;
        }
        let item_refs: Vec<&str> = items.iter().map(String::as_str).collect();
        let current = self.variant_current();
        let selected = match current.as_deref() {
            Some(name) => SelectedVariant::Named(name),
            None => SelectedVariant::Default,
        };
        let next = cycle_model_variant(VariantInput {
            variants: &item_refs,
            selected,
            configured: None,
            preferred: None,
        })
        .map(str::to_owned);
        self.variant_set(next.as_deref());
    }

    fn snapshot(&self) -> SelectionState {
        let selected = self.model_current();
        SelectionState {
            agent: self.agent_name(),
            model: selected.as_ref().map(|m| ModelKey {
                provider_id: m.provider_id().to_owned(),
                model_id: m.id().to_owned(),
                variant: None,
                connection: m.connection.clone(),
            }),
            variant: selected.map(|_| self.variant_current()),
            choices: None,
        }
    }

    fn write_state(&self, patch: StatePatch) {
        let mut state = self.scope_state().unwrap_or_default();
        state.agent = self.agent_name();

        if let Patch::Set(agent) = patch.agent {
            state.agent = agent;
        }
        if let Patch::Set(model) = patch.model {
            state.model = model;
        }
        if let Patch::Set(variant) = patch.variant {
            state.variant = variant;
        }
        if let Patch::Set(choices) = patch.choices {
            state.choices = choices;
        }

        if let Some(session) = self.id() {
            self.set_saved_session(&session, Some(state));
            return;
        }

        self.inner.store.lock().unwrap().draft = Some(state);
    }

    fn model_recent(&self) -> Vec<ListedModel> {
        self.inner
            .models
            .recent()
            .list()
            .into_iter()
            .filter(|item| self.valid_model_ref(item))
            .filter_map(|item| self.inner.models.find(&item))
            .collect()
    }

    fn model_cycle(&self, direction: i8) {
        let items = self.model_recent();
        let Some(item) = self.model_current() else {
            return;
        };
        if items.is_empty() {
            return;
        }
        let idx = items
            .iter()
            .position(|entry| entry.provider_id() == item.provider_id() && entry.id() == item.id());
        let mut next = match idx {
            None => {
                if direction == 1 {
                    0isize
                } else {
                    (items.len() - 1) as isize
                }
            }
            Some(i) => (i as isize) + (direction as isize),
        };
        if next < 0 {
            next = (items.len() - 1) as isize;
        }
        if next >= items.len() as isize {
            next = 0;
        }
        if let Some(entry) = items.get(next as usize) {
            self.model_set(Some(ModelKey::new(entry.provider_id(), entry.id())), false);
        }
    }

    fn model_set(&self, item: Option<ModelKey>, recent: bool) {
        if let Some(ref key) = item
            && !self.valid_model(key)
        {
            return;
        }

        let previous = self.model_current();
        let same = match (&item, &previous) {
            (Some(i), Some(p)) => p.provider_id() == i.provider_id && p.id() == i.model_id,
            _ => false,
        };
        let next_variant = if same {
            Some(self.variant_current())
        } else {
            None
        };

        self.write_state(StatePatch {
            model: Patch::Set(item.clone()),
            variant: Patch::Set(next_variant),
            ..Default::default()
        });

        let Some(key) = item else {
            return;
        };

        // A session draft owns its variant even when preferences change in another session.
        if self.id().is_some() && !same {
            self.write_state(StatePatch {
                variant: Patch::Set(Some(self.variant_current())),
                ..Default::default()
            });
        }

        let ref_key = key.to_ref();
        self.inner.models.set_visibility(&ref_key, true);
        if recent {
            self.inner.models.recent().push(&ref_key);
        }
    }

    fn reconcile(&self, session_id: &str) {
        let expected = self
            .inner
            .pending
            .lock()
            .unwrap()
            .get(session_id)
            .map(|entry| entry.selection.clone());
        let session = self.inner.data.session_get(session_id);

        let Some(expected) = expected else {
            // A server-initiated switch (plan_exit, design handoff) has no pending expectation. Drop
            // the stale local agent override so the composer follows the session's durable agent again.
            let draft = self
                .inner
                .saved
                .lock()
                .unwrap()
                .session
                .get(session_id)
                .cloned();
            if let Some(mut draft) = draft
                && draft.agent.is_some()
                && session.as_ref().and_then(|s| s.agent.as_ref()) != draft.agent.as_ref()
            {
                draft.agent = None;
                self.set_saved_session(session_id, Some(draft));
            }
            return;
        };

        let Some(durable_state) = session.as_ref().and_then(durable_to_state) else {
            return;
        };

        if !same_selection(&expected, &durable_state) {
            return;
        }

        self.inner.pending.lock().unwrap().remove(session_id);

        let draft = self
            .inner
            .saved
            .lock()
            .unwrap()
            .session
            .get(session_id)
            .cloned();
        if self.id().as_deref() != Some(session_id) {
            return;
        }
        let Some(draft) = draft else {
            return;
        };
        if !same_selection(&draft, &expected) {
            return;
        }

        self.set_saved_session(
            session_id,
            Some(SelectionState {
                agent: None,
                model: None,
                variant: None,
                choices: None,
            }),
        );
    }

    fn track_session_commit(
        &self,
        session_id: &str,
        selection: CommitSelection,
    ) -> UnsubscribeFn {
        let token = self
            .inner
            .next_pending_token
            .fetch_add(1, Ordering::SeqCst);
        let expected = SelectionState {
            agent: Some(selection.agent),
            model: Some(selection.model),
            variant: selection.variant.map(Some),
            choices: None,
        };
        self.inner.pending.lock().unwrap().insert(
            session_id.to_owned(),
            PendingEntry {
                token,
                selection: expected,
            },
        );
        self.reconcile(session_id);

        let inner = Arc::clone(&self.inner);
        let id = session_id.to_owned();
        Box::new(move || {
            let mut pending = inner.pending.lock().unwrap();
            if pending.get(&id).is_some_and(|entry| entry.token == token) {
                pending.remove(&id);
            }
        })
    }

    fn session_promote(&self, dir: &str, session_id: &str, state: Option<SelectionState>) {
        let next = state.unwrap_or_else(|| self.snapshot());

        // Creation already owns the active selection; keep only agent memory once it is in the read model.
        // Otherwise a first-message command's configured overrides would stay hidden behind this handoff.
        let created = self.inner.data.session_get(session_id);
        let committed = match created.as_ref().and_then(durable_to_state) {
            Some(ref created_state) if same_selection(&next, created_state) => SelectionState {
                choices: next.choices,
                ..Default::default()
            },
            _ => next,
        };

        let key = handoff_key(&self.inner.server_scope, dir, session_id);
        HANDOFF.lock().unwrap().insert(key, committed.clone());

        if dir == self.dir() {
            self.set_saved_session(session_id, Some(committed.clone()));
        }

        let mut store = self.inner.store.lock().unwrap();
        store.promoting = Some(committed);
        store.draft = None;
    }

    fn session_restore(&self, msg: RestoreMessage) {
        let Some(session) = self.id() else {
            return;
        };
        if msg.session_id != session {
            return;
        }
        if self.durable().and_then(|d| d.model).is_some() {
            return;
        }
        if self
            .inner
            .saved
            .lock()
            .unwrap()
            .session
            .contains_key(&session)
        {
            return;
        }
        let key = handoff_key(&self.inner.server_scope, &self.dir(), &session);
        if HANDOFF.lock().unwrap().contains_key(&key) {
            return;
        }

        let variant = Some(msg.model.variant.clone());
        self.set_saved_session(
            &session,
            Some(SelectionState {
                agent: Some(msg.agent),
                model: Some(msg.model),
                variant,
                choices: None,
            }),
        );
    }

    /// URL-safe base64 encoding of the active workspace directory.
    pub fn slug(&self) -> String {
        base64_encode(&self.dir())
    }

    pub fn model(&self) -> ModelSelection {
        ModelSelection {
            controller: self.clone(),
        }
    }

    pub fn agent(&self) -> LocalAgent {
        LocalAgent {
            controller: self.clone(),
        }
    }

    pub fn session(&self) -> LocalSession {
        LocalSession {
            controller: self.clone(),
        }
    }
}

/// Headless provider wrapper matching `LocalProvider` in `selection.tsx`.
#[derive(Clone)]
pub struct LocalProvider {
    controller: LocalController,
}

impl LocalProvider {
    pub fn new(props: LocalProviderProps) -> Self {
        Self {
            controller: create_local_context().provide(props),
        }
    }

    pub fn controller(&self) -> &LocalController {
        &self.controller
    }
}

/// Builds the `SimpleContext` descriptor for `Local`.
pub fn create_local_context() -> SimpleContext<LocalController, LocalProviderProps> {
    create_simple_context(LOCAL_CONTEXT_NAME, None, |props: LocalProviderProps| {
        let dir = (props.directory)();
        let (initial_saved, persistence_handle) = match &props.persistence {
            Some(host) => {
                let target =
                    Persist::server_workspace(&props.server_scope, &dir, "model-selection");
                match persisted(target, host, ModelSelectionSchema::normalize) {
                    Ok((resolved, storage)) => {
                        let loaded = storage
                            .get_item(&resolved.key)
                            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
                            .map(|val| ModelSelectionSchema::decode(&val))
                            .unwrap_or_default();
                        (
                            loaded,
                            Some(PersistenceHandle {
                                key: resolved.key,
                                storage,
                            }),
                        )
                    }
                    Err(_) => (ModelSelectionPersisted::default(), None),
                }
            }
            None => (ModelSelectionPersisted::default(), None),
        };

        let initial_agents = normalize_agent_list(
            props
                .data
                .agent_list(&dir)
                .unwrap_or_else(|| AgentListInput::Normalized(Vec::new())),
        );
        let first_agent = initial_agents
            .into_iter()
            .find(|item| item.mode != AgentMode::Subagent && !item.hidden.unwrap_or(false))
            .map(|item| item.name);

        let controller = LocalController {
            inner: Arc::new(LocalInner {
                session_id: props.session_id,
                directory: props.directory,
                server_scope: props.server_scope,
                models: props.models,
                settings: props.settings,
                configured_model: props.configured_model,
                data: props.data,
                store: Mutex::new(LocalStore {
                    current: first_agent,
                    draft: None,
                    promoting: None,
                }),
                saved: Mutex::new(initial_saved),
                saved_ready: true,
                persistence: persistence_handle,
                pending: Mutex::new(HashMap::new()),
                next_pending_token: AtomicU64::new(1),
                unsubscribes: Mutex::new(Vec::new()),
            }),
        };

        if let Some(event_source) = props.event_source {
            let mut unsubs = Vec::with_capacity(3);
            {
                let ctrl = controller.clone();
                unsubs.push(event_source.on("session.model.selected", move |event| {
                    if let Some(session_id) = event.data.get("sessionID").and_then(Value::as_str) {
                        ctrl.reconcile(session_id);
                    }
                }));
            }
            {
                let ctrl = controller.clone();
                unsubs.push(event_source.on("session.agent.selected", move |event| {
                    if let Some(session_id) = event.data.get("sessionID").and_then(Value::as_str) {
                        ctrl.reconcile(session_id);
                    }
                }));
            }
            {
                let ctrl = controller.clone();
                unsubs.push(event_source.on("session.deleted", move |event| {
                    if let Some(session_id) = event.data.get("sessionID").and_then(Value::as_str) {
                        ctrl.inner.pending.lock().unwrap().remove(session_id);
                        ctrl.set_saved_session(session_id, None);
                    }
                }));
            }
            *controller.inner.unsubscribes.lock().unwrap() = unsubs;
        }

        controller.sync();
        controller
    })
}

/// Resolves the active local selection controller, mirroring `useLocal`.
pub fn use_local(provider: Option<&LocalProvider>) -> Result<&LocalController> {
    let ctx = create_local_context();
    ctx.require(provider.map(LocalProvider::controller))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::models::configured::{
        BoxFuture, ConfigModelEntry, ConfiguredModelDataSource, UseConfiguredModelInput,
        use_configured_model,
    };
    use crate::providers::models::models::{
        ModelsDirectory, ModelsProvider, ModelsProviderProps, use_models,
    };
    use crate::runtime::persistence::storage::MemoryKvStorage;
    use crate::runtime::platform::platform::PlatformKind;
    use crate::runtime::server::client::{
        OpenCodeEvent, ServerConnectionStatus, create_open_code_event_source,
    };
    use crate::runtime::server::intelligence::{
        IntelligenceSettingsInput, use_intelligence_settings,
    };
    use crate::runtime::server::runtime::create_global_models;
    use crate::runtime::server::types::{AgentModelRef, Model};
    use crate::schema::{credential, provider as schema_provider};
    use crate::settings::model::SettingsProviderProps;
    use serde_json::json;

    struct StubConfigData {
        configs: Mutex<HashMap<String, Vec<ConfigModelEntry>>>,
    }

    impl ConfiguredModelDataSource for StubConfigData {
        fn sync_config(&self, _directory: &str) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn list_config(&self, directory: &str) -> Option<Vec<ConfigModelEntry>> {
            self.configs.lock().unwrap().get(directory).cloned()
        }
    }

    struct StubLocalData {
        agents: Mutex<Vec<Agent>>,
        sessions: Mutex<HashMap<String, DurableSession>>,
        providers: Mutex<BTreeMap<String, Provider>>,
        connected: Mutex<Vec<String>>,
    }

    impl LocalDataSource for StubLocalData {
        fn agent_list(&self, _directory: &str) -> Option<AgentListInput> {
            Some(AgentListInput::Normalized(
                self.agents.lock().unwrap().clone(),
            ))
        }

        fn session_get(&self, session_id: &str) -> Option<DurableSession> {
            self.sessions.lock().unwrap().get(session_id).cloned()
        }

        fn providers_all(&self, _directory: &str) -> BTreeMap<String, Provider> {
            self.providers.lock().unwrap().clone()
        }

        fn providers_connected(&self, _directory: &str) -> Vec<Provider> {
            let connected: HashSet<String> =
                self.connected.lock().unwrap().iter().cloned().collect();
            self.providers
                .lock()
                .unwrap()
                .values()
                .filter(|p| connected.contains(&p.id))
                .cloned()
                .collect()
        }
    }

    fn make_agent(name: &str, mode: AgentMode, model: Option<(&str, &str)>, variant: Option<&str>) -> Agent {
        Agent {
            name: name.to_owned(),
            description: None,
            mode,
            native: None,
            hidden: None,
            top_p: None,
            temperature: None,
            color: None,
            permission: Vec::new(),
            model: model.map(|(p, m)| AgentModelRef {
                provider_id: p.to_owned(),
                model_id: m.to_owned(),
            }),
            variant: variant.map(str::to_owned),
            prompt: None,
            options: BTreeMap::new(),
            steps: None,
        }
    }

    fn make_model(provider_id: &str, id: &str, name: &str, variants: &[&str]) -> Model {
        let map = if variants.is_empty() {
            None
        } else {
            Some(
                variants
                    .iter()
                    .map(|&v| (v.to_owned(), BTreeMap::new()))
                    .collect(),
            )
        };
        Model {
            id: id.to_owned(),
            provider_id: provider_id.to_owned(),
            name: name.to_owned(),
            variants: map,
            ..Default::default()
        }
    }

    fn make_provider(id: &str, name: &str, models: Vec<Model>) -> Provider {
        let mut map = BTreeMap::new();
        for m in models {
            map.insert(m.id.clone(), m);
        }
        Provider {
            id: id.to_owned(),
            name: name.to_owned(),
            models: map,
            ..Default::default()
        }
    }

    #[test]
    fn schema_migrates_legacy_pick_drops_workspace_key_and_preserves_null_variant() {
        let legacy = json!({
            "pick": {
                "__workspace__": {
                    "agent": "build",
                    "model": { "providerID": "openai", "modelID": "gpt-5" }
                },
                "ses_1": {
                    "agent": "plan",
                    "model": { "providerID": "anthropic", "modelID": "claude-sonnet" },
                    "variant": null,
                    "choices": {
                        "build": {
                            "model": { "providerID": "openai", "modelID": "gpt-5" },
                            "variant": "high"
                        }
                    }
                },
                "ses_corrupt": "not-an-object"
            }
        });

        let decoded = ModelSelectionSchema::decode(&legacy);
        assert!(!decoded.session.contains_key(WORKSPACE_KEY));
        assert!(!decoded.session.contains_key("ses_corrupt"));
        let ses = decoded.session.get("ses_1").unwrap();
        assert_eq!(ses.agent.as_deref(), Some("plan"));
        assert_eq!(ses.variant, Some(None));
        assert_eq!(
            ses.choices
                .as_ref()
                .and_then(|c| c.get("build"))
                .and_then(|c| c.variant.clone()),
            Some(Some("high".to_owned()))
        );

        let reencoded = ModelSelectionSchema::encode(&decoded);
        assert_eq!(reencoded["session"]["ses_1"]["variant"], Value::Null);
    }

    #[tokio::test]
    async fn selects_models_agents_variants_handles_handoff_restore_and_event_reconciliation() {
        let missing = use_local(None).err().unwrap();
        assert_eq!(
            missing.to_string(),
            "Local context must be used within a context provider"
        );

        let dir = "/repo-selection-test";
        let active_session = Arc::new(Mutex::new(None::<String>));
        let providers = BTreeMap::from([
            (
                "anthropic".to_owned(),
                make_provider(
                    "anthropic",
                    "Anthropic",
                    vec![make_model(
                        "anthropic",
                        "claude-sonnet",
                        "Claude Sonnet",
                        &["high", "low"],
                    )],
                ),
            ),
            (
                "openai".to_owned(),
                make_provider(
                    "openai",
                    "OpenAI",
                    vec![make_model(
                        "openai",
                        "gpt-5",
                        "GPT-5",
                        &["low", "medium", "xhigh"],
                    )],
                ),
            ),
        ]);

        let local_data = Arc::new(StubLocalData {
            agents: Mutex::new(vec![
                make_agent("build", AgentMode::Primary, None, None),
                make_agent(
                    "plan",
                    AgentMode::Primary,
                    Some(("openai", "gpt-5")),
                    Some("xhigh"),
                ),
                make_agent("helper", AgentMode::Subagent, None, None),
            ]),
            sessions: Mutex::new(HashMap::new()),
            providers: Mutex::new(providers),
            connected: Mutex::new(vec!["anthropic".to_owned(), "openai".to_owned()]),
        });

        let providers_for_models = Arc::clone(&local_data);
        let models_provider = ModelsProvider::new(ModelsProviderProps {
            directory: ModelsDirectory::Static(Some(dir.to_owned())),
            connected_providers: Arc::new(move |_| providers_for_models.providers_connected(dir)),
            global_models: create_global_models(None),
        });
        let models = use_models(Some(&models_provider)).unwrap().clone();

        let intelligence = use_intelligence_settings(IntelligenceSettingsInput {
            scope: ServerScope::local(),
            connection_status: Arc::new(|| ServerConnectionStatus::Connected),
            fetch_status: Arc::new(|_| Box::pin(async { Ok(json!({ "settings": { "enabled": false } })) })),
        });
        intelligence.fetch().await;

        let config_data = Arc::new(StubConfigData {
            configs: Mutex::new(HashMap::from([(dir.to_owned(), Vec::new())])),
        });
        let configured = use_configured_model(UseConfiguredModelInput {
            directory: Arc::new(move || dir.to_owned()),
            connection_status: Arc::new(|| ServerConnectionStatus::Connected),
            intelligence,
            data: config_data,
        });

        let settings = SettingsModel::new(SettingsProviderProps::default());
        settings.general().set_show_agent(true);

        let events = create_open_code_event_source();
        let kv = Arc::new(MemoryKvStorage::new());
        let session_reader = Arc::clone(&active_session);

        let provider = LocalProvider::new(LocalProviderProps {
            session_id: Arc::new(move || session_reader.lock().unwrap().clone()),
            directory: Arc::new(move || dir.to_owned()),
            server_scope: ServerScope::make("selection-test"),
            models,
            settings,
            configured_model: configured,
            data: Arc::clone(&local_data) as Arc<dyn LocalDataSource>,
            event_source: Some(events.event.clone()),
            persistence: Some(PersistencePlatformHost {
                kind: PlatformKind::Web,
                window_id: None,
                local_storage: kv,
                draft_remove: None,
            }),
        });

        let local = use_local(Some(&provider)).unwrap();
        assert!(local.model().ready());
        assert!(local.session().ready());
        assert_eq!(local.slug(), base64_encode(dir));

        // Subagent is filtered out from visible agent list.
        let visible_agents: Vec<String> =
            local.agent().list().into_iter().map(|a| a.name).collect();
        assert_eq!(visible_agents, vec!["build", "plan"]);
        assert_eq!(local.agent().name().as_deref(), Some("build"));

        // Default model comes from first connected provider (anthropic/claude-sonnet).
        assert_eq!(local.model().current().unwrap().id(), "claude-sonnet");

        // Setting a variant updates current variant and cycling advances through variants.
        local.model().variant().set(Some("high"));
        assert_eq!(local.model().variant().current().as_deref(), Some("high"));
        local.model().variant().cycle();
        assert_eq!(local.model().variant().current().as_deref(), Some("low"));
        local.model().variant().cycle();
        assert_eq!(local.model().variant().current(), None);

        // Switching agent to "plan" saves "build"'s choice and applies "plan"'s configured model+variant.
        local.agent().set(Some("plan"));
        assert_eq!(local.agent().name().as_deref(), Some("plan"));
        assert_eq!(local.model().current().unwrap().id(), "gpt-5");
        assert_eq!(local.model().variant().current().as_deref(), Some("xhigh"));

        // Moving agent wraps back to "build" and restores build's remembered model.
        local.agent().move_by(1);
        assert_eq!(local.agent().name().as_deref(), Some("build"));
        assert_eq!(local.model().current().unwrap().id(), "claude-sonnet");

        // Promote draft to session "ses_promoted", navigate to it, and absorb handoff.
        local.model().set(
            Some(ModelKey {
                provider_id: "openai".to_owned(),
                model_id: "gpt-5".to_owned(),
                variant: None,
                connection: Some(connection::Ref::Credential {
                    id: credential::ID("cred_1".to_owned()),
                }),
            }),
            true,
        );
        local.session().promote(dir, "ses_promoted", None);
        *active_session.lock().unwrap() = Some("ses_promoted".to_owned());
        local.sync();
        assert_eq!(local.model().current().unwrap().id(), "gpt-5");
        assert_eq!(
            local.model().current().unwrap().connection,
            Some(connection::Ref::Credential {
                id: credential::ID("cred_1".to_owned()),
            })
        );

        // Track session commit and reconcile when server confirms matching durable selection.
        let _untrack = local.model().track_session_commit(
            "ses_promoted",
            CommitSelection {
                agent: "build".to_owned(),
                model: ModelKey {
                    provider_id: "openai".to_owned(),
                    model_id: "gpt-5".to_owned(),
                    variant: None,
                    connection: Some(connection::Ref::Credential {
                        id: credential::ID("cred_1".to_owned()),
                    }),
                },
                variant: None,
            },
        );
        local_data.sessions.lock().unwrap().insert(
            "ses_promoted".to_owned(),
            DurableSession {
                agent: Some("build".to_owned()),
                model: Some(schema_model::Ref {
                    id: schema_model::ID::make("gpt-5"),
                    provider_id: schema_provider::ID::make("openai"),
                    variant: None,
                    connection: Some(connection::Ref::Credential {
                        id: credential::ID("cred_1".to_owned()),
                    }),
                }),
            },
        );
        events.publish(Arc::new(OpenCodeEvent {
            id: "ev_1".to_owned(),
            created: None,
            r#type: "session.model.selected".to_owned(),
            location: None,
            data: json!({ "sessionID": "ses_promoted" }),
        }));
        // Draft was cleared after reconciliation; model still resolves from durable session.
        assert_eq!(local.model().current().unwrap().id(), "gpt-5");

        // Restore fallback populates an empty session without durable model.
        *active_session.lock().unwrap() = Some("ses_restored".to_owned());
        local.session().restore(RestoreMessage {
            session_id: "ses_restored".to_owned(),
            agent: "plan".to_owned(),
            model: ModelKey {
                provider_id: "openai".to_owned(),
                model_id: "gpt-5".to_owned(),
                variant: Some("medium".to_owned()),
                connection: None,
            },
        });
        assert_eq!(local.agent().name().as_deref(), Some("plan"));
        assert_eq!(local.model().current().unwrap().id(), "gpt-5");
        assert_eq!(local.model().variant().current().as_deref(), Some("medium"));

        // Deleting session cleans saved state.
        events.publish(Arc::new(OpenCodeEvent {
            id: "ev_2".to_owned(),
            created: None,
            r#type: "session.deleted".to_owned(),
            location: None,
            data: json!({ "sessionID": "ses_restored" }),
        }));
        assert!(
            !local
                .inner
                .saved
                .lock()
                .unwrap()
                .session
                .contains_key("ses_restored")
        );

        local.dispose();
    }
}
