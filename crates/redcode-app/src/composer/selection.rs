//! 1:1 port of `packages/app/src/composer/selection.ts`.
//!
//! Headless composer agent/model/variant controls and draft-scoped model selection
//! (Rule 6: no DOM/JSX).

use crate::composer::adapter::{
    ComposerAgentControls, ComposerAgentInfo, ComposerControls, ComposerModelControls,
    ComposerModelSelection, ComposerSelectedModel, ComposerVariantSelection, ModelCapabilities,
    ModelInputCapabilities,
};
use crate::composer::persistence::ComposerPersistence;
use crate::composer::state::{ComposerState, PromptModel};
use crate::composer::submit::{ComposerSelection, TrackSessionCommitFn};
use crate::providers::models::agent::{NamedAgent, agent_color};
use crate::providers::models::configured::ConfiguredModelHandle;
use crate::providers::models::models::{ListedModel, ModelsController};
use crate::providers::models::selection::{
    CommitSelection, LocalController, ModelKey, ModelSelection, SelectedModel, SelectionChoice,
};
use crate::providers::models::variant::{
    AgentModelRef, AgentVariantConfig, ModelVariantConfig, SelectedVariant, VariantInput,
    cycle_model_variant, get_configured_agent_variant, resolve_model_variant,
};
use crate::runtime::server::client::UnsubscribeFn;
use crate::runtime::server::global_sync::utils::{AgentListInput, normalize_agent_list};
use crate::runtime::server::types::{Agent, AgentMode, Provider};
use crate::schema::model_presentation::ModelRef;
use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex};

pub type DirectoryAccessorFn = Arc<dyn Fn() -> String + Send + Sync>;
pub type AgentListAccessorFn = Arc<dyn Fn(&str) -> Option<AgentListInput> + Send + Sync>;
pub type ComposerAgentAccessorFn =
    Arc<dyn Fn() -> Option<ComposerModelAgentInfo> + Send + Sync>;
pub type ControlsAccessorFn = Arc<dyn Fn() -> ComposerControls + Send + Sync>;

/// Provider catalog read surface consumed by [`create_composer_controls`] and
/// [`create_composer_model_selection`].
pub trait ComposerProvidersSource: Send + Sync {
    fn all(&self, directory: &str) -> BTreeMap<String, Provider>;
    fn connected(&self, directory: &str) -> Vec<Provider>;
    fn paid_count(&self, directory: &str) -> usize;
    fn ready(&self, directory: &str) -> bool;
}

/// Prompt model persistence surface consumed by [`create_composer_model_selection`].
pub trait PromptModelStore: Send + Sync {
    fn model_current(&self) -> Option<PromptModel>;
    fn model_set(&self, model: Option<PromptModel>);
}

impl PromptModelStore for ComposerState {
    fn model_current(&self) -> Option<PromptModel> {
        ComposerState::model_current(self)
    }

    fn model_set(&self, model: Option<PromptModel>) {
        ComposerState::model_set(self, model);
    }
}

impl PromptModelStore for ComposerPersistence {
    fn model_current(&self) -> Option<PromptModel> {
        ComposerPersistence::model_current(self)
    }

    fn model_set(&self, model: Option<PromptModel>) {
        ComposerPersistence::model_set(self, model);
    }
}

/// Minimal agent descriptor read by [`create_composer_model_selection`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposerModelAgentInfo {
    pub name: String,
    pub model: Option<ModelKey>,
    pub variant: Option<String>,
}

impl From<Agent> for ComposerModelAgentInfo {
    fn from(agent: Agent) -> Self {
        Self {
            name: agent.name,
            model: agent
                .model
                .map(|m| ModelKey::new(m.provider_id, m.model_id)),
            variant: agent.variant,
        }
    }
}

/// Selects whether [`create_composer_controls`] binds to `local.model` or a draft
/// [`DraftComposerModelSelection`].
#[derive(Clone)]
pub enum ComposerControlsModelSource {
    Local(ModelSelection),
    Draft(DraftComposerModelSelection),
}

impl ComposerControlsModelSource {
    fn ready(&self) -> bool {
        match self {
            Self::Local(sel) => sel.ready(),
            Self::Draft(sel) => sel.ready(),
        }
    }

    fn to_adapter_selection(&self) -> ComposerModelSelection {
        match self {
            Self::Local(sel) => local_selection_to_adapter(sel),
            Self::Draft(sel) => sel.to_adapter_selection(),
        }
    }
}

fn agent_mode_str(mode: AgentMode) -> &'static str {
    match mode {
        AgentMode::Subagent => "subagent",
        AgentMode::Primary => "primary",
        AgentMode::All => "all",
    }
}

struct VisibleAgent<'a>(&'a Agent);

impl NamedAgent for VisibleAgent<'_> {
    fn name(&self) -> &str {
        &self.0.name
    }

    fn color(&self) -> Option<&str> {
        self.0.color.as_deref()
    }
}

fn selected_to_adapter(model: SelectedModel) -> ComposerSelectedModel {
    ComposerSelectedModel {
        id: model.model.model.id,
        provider_id: model.model.provider.id,
        connection: model.connection,
        capabilities: ModelCapabilities {
            input: ModelInputCapabilities {
                image: model.model.model.capabilities.input.image,
                pdf: model.model.model.capabilities.input.pdf,
            },
        },
    }
}

fn commit_tracker(local_model: ModelSelection) -> TrackSessionCommitFn {
    Arc::new(move |session_id: &str, selection: &ComposerSelection| {
        local_model.track_session_commit(
            session_id,
            CommitSelection {
                agent: selection.agent.clone(),
                model: ModelKey {
                    provider_id: selection.model.provider_id.clone(),
                    model_id: selection.model.model_id.clone(),
                    variant: None,
                    connection: selection.model.connection.clone(),
                },
                variant: selection.variant.clone(),
            },
        )
    })
}

fn local_selection_to_adapter(selection: &ModelSelection) -> ComposerModelSelection {
    let sel_ready = selection.clone();
    let sel_current = selection.clone();
    let sel_var_current = selection.clone();
    let sel_var_list = selection.clone();
    let sel_var_set = selection.clone();
    let track = commit_tracker(selection.clone());

    ComposerModelSelection {
        ready: Arc::new(move || sel_ready.ready()),
        current: Arc::new(move || sel_current.current().map(selected_to_adapter)),
        variant: ComposerVariantSelection {
            current: Arc::new(move || sel_var_current.variant().current()),
            list: Arc::new(move || sel_var_list.variant().list()),
            set: Arc::new(move |value| sel_var_set.variant().set(value)),
        },
        track_session_commit: Some(track),
    }
}

/// Inputs for [`create_composer_controls`].
pub struct CreateComposerControlsInput {
    pub local: LocalController,
    pub directory: DirectoryAccessorFn,
    pub agent_list: AgentListAccessorFn,
    pub providers: Arc<dyn ComposerProvidersSource>,
    pub model: Option<ComposerControlsModelSource>,
}

/// Reactive handle returned by [`create_composer_controls`].
#[derive(Clone)]
pub struct ComposerControlsHandle {
    local: LocalController,
    directory: DirectoryAccessorFn,
    agent_list: AgentListAccessorFn,
    providers: Arc<dyn ComposerProvidersSource>,
    model: Option<ComposerControlsModelSource>,
}

impl ComposerControlsHandle {
    pub fn get(&self) -> ComposerControls {
        let dir = (self.directory)();
        let raw_agents = (self.agent_list)(&dir);
        let agents_missing = raw_agents.is_none();
        let available = normalize_agent_list(
            raw_agents.unwrap_or_else(|| AgentListInput::Normalized(Vec::new())),
        );

        let visible_agents: Vec<Agent> = available
            .iter()
            .filter(|agent| !agent.hidden.unwrap_or(false))
            .cloned()
            .collect();

        let available_info: Vec<ComposerAgentInfo> = available
            .iter()
            .map(|agent| ComposerAgentInfo {
                name: agent.name.clone(),
                hidden: agent.hidden,
                mode: agent_mode_str(agent.mode).to_owned(),
            })
            .collect();

        let options: Vec<String> = self
            .local
            .agent()
            .list()
            .into_iter()
            .map(|agent| agent.name)
            .collect();

        let local_agent = self.local.agent();
        let agent_visible = local_agent.visible();
        let agent_current = local_agent.name().unwrap_or_default();
        let select_agent = local_agent.clone();

        let model_source = self
            .model
            .clone()
            .unwrap_or_else(|| ComposerControlsModelSource::Local(self.local.model()));

        let model_ready = model_source.ready();
        let providers_ready = self.providers.ready(&dir);
        let paid = self.providers.paid_count(&dir) > 0;

        ComposerControls {
            agents: ComposerAgentControls {
                available: available_info,
                options,
                color: Arc::new(move |name| {
                    let wrapped: Vec<VisibleAgent<'_>> =
                        visible_agents.iter().map(VisibleAgent).collect();
                    agent_color(&wrapped, name)
                }),
                current: agent_current,
                visible: agent_visible,
                select: Arc::new(move |next| select_agent.set(next)),
            },
            model: ComposerModelControls {
                selection: model_source.to_adapter_selection(),
                paid,
                loading: !model_ready || (agent_visible && agents_missing) || !providers_ready,
            },
        }
    }

    pub fn as_accessor(&self) -> ControlsAccessorFn {
        let handle = self.clone();
        Arc::new(move || handle.get())
    }
}

/// Builds the reactive [`ComposerControlsHandle`] mirroring `createComposerControls`.
pub fn create_composer_controls(input: CreateComposerControlsInput) -> ComposerControlsHandle {
    ComposerControlsHandle {
        local: input.local,
        directory: input.directory,
        agent_list: input.agent_list,
        providers: input.providers,
        model: input.model,
    }
}

/// Inputs for [`create_composer_model_selection`].
pub struct CreateComposerModelSelectionInput {
    pub agent: ComposerAgentAccessorFn,
    pub directory: DirectoryAccessorFn,
    pub models: ModelsController,
    pub local: LocalController,
    pub prompt: Arc<dyn PromptModelStore>,
    pub configured_model: ConfiguredModelHandle,
    pub providers: Arc<dyn ComposerProvidersSource>,
}

struct DraftSelectionState {
    remembered: BTreeMap<String, Option<ModelKey>>,
    last_agent: Option<String>,
}

struct DraftComposerModelSelectionInner {
    agent: ComposerAgentAccessorFn,
    directory: DirectoryAccessorFn,
    models: ModelsController,
    local: LocalController,
    prompt: Arc<dyn PromptModelStore>,
    configured_model: ConfiguredModelHandle,
    providers: Arc<dyn ComposerProvidersSource>,
    state: Mutex<DraftSelectionState>,
}

/// Draft-scoped model selection mirroring `createComposerModelSelection` in `selection.ts`.
#[derive(Clone)]
pub struct DraftComposerModelSelection {
    inner: Arc<DraftComposerModelSelectionInner>,
}

/// Variant controls exposed by [`DraftComposerModelSelection::variant`].
#[derive(Clone)]
pub struct DraftModelVariantSelection {
    selection: DraftComposerModelSelection,
}

impl DraftModelVariantSelection {
    pub fn configured(&self) -> Option<String> {
        let item = (self.selection.inner.agent)()?;
        let model = self.selection.current()?;
        let model_cfg = ModelVariantConfig {
            provider_id: model.provider_id(),
            model_id: model.id(),
            has_variants: model.model.model.variants.is_some(),
        };

        let agent_cfg = AgentVariantConfig {
            model: item.model.as_ref().map(|m| AgentModelRef {
                provider_id: m.provider_id.as_str(),
                model_id: m.model_id.as_str(),
            }),
            variant: item.variant.as_deref(),
        };
        if let Some(found) = get_configured_agent_variant(Some(&agent_cfg), Some(&model_cfg)) {
            return Some(found.to_owned());
        }

        let global = self.selection.inner.configured_model.model();
        let global_cfg = AgentVariantConfig {
            model: global.as_ref().map(|m| AgentModelRef {
                provider_id: m.provider_id.as_str(),
                model_id: m.model_id.as_str(),
            }),
            variant: global.as_ref().and_then(|m| m.variant.as_deref()),
        };
        get_configured_agent_variant(Some(&global_cfg), Some(&model_cfg)).map(str::to_owned)
    }

    pub fn selected(&self) -> Option<Option<String>> {
        self.selection.sync_agent();
        let model = self.selection.inner.prompt.model_current()?;
        let key = ModelKey::new(model.provider_id, model.model_id);
        if self.selection.valid(&key) {
            model.variant
        } else {
            None
        }
    }

    pub fn list(&self) -> Vec<String> {
        let Some(model) = self.selection.current() else {
            return Vec::new();
        };
        match model.model.model.variants {
            Some(ref variants) => variants.keys().cloned().collect(),
            None => Vec::new(),
        }
    }

    pub fn current(&self) -> Option<String> {
        let model = self.selection.current();
        let variants = self.list();
        let variant_refs: Vec<&str> = variants.iter().map(String::as_str).collect();
        let selected_owned = self.selected();
        let selected = match selected_owned {
            None => SelectedVariant::Unset,
            Some(None) => SelectedVariant::Default,
            Some(Some(ref name)) => SelectedVariant::Named(name.as_str()),
        };
        let configured = self.configured();
        let preferred = model.as_ref().and_then(|m| {
            self.selection.inner.models.variant().get(&ModelRef {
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

    pub fn set(&self, value: Option<&str>) {
        let Some(model) = self.selection.current() else {
            return;
        };
        let provider_id = model.provider_id().to_owned();
        let model_id = model.id().to_owned();
        self.selection.inner.prompt.model_set(Some(PromptModel {
            provider_id: provider_id.clone(),
            model_id: model_id.clone(),
            variant: Some(value.map(str::to_owned)),
            connection: model.connection,
        }));
        self.selection.inner.models.variant().set(
            &ModelRef {
                provider_id,
                model_id,
            },
            value,
        );
    }

    pub fn cycle(&self) {
        let variants = self.list();
        if variants.is_empty() {
            return;
        }
        let variant_refs: Vec<&str> = variants.iter().map(String::as_str).collect();
        let current_owned = self.current();
        let selected = match current_owned.as_deref() {
            Some(name) => SelectedVariant::Named(name),
            None => SelectedVariant::Default,
        };
        let next = cycle_model_variant(VariantInput {
            variants: &variant_refs,
            selected,
            configured: None,
            preferred: None,
        })
        .map(str::to_owned);
        self.set(next.as_deref());
    }
}

impl DraftComposerModelSelection {
    /// Synchronizes remembered per-agent models when the active agent name changes
    /// (mirrors `createEffect(on(() => input.agent()?.name, ...))`).
    pub fn sync_agent(&self) {
        let next_name = (self.inner.agent)().map(|a| a.name);
        let swapped = {
            let mut state = self.inner.state.lock().unwrap();
            let previous = state.last_agent.clone();
            if next_name == previous {
                return;
            }
            state.last_agent = next_name.clone();
            match (next_name, previous) {
                (Some(name), Some(prev)) => {
                    let current_model = self.inner.prompt.model_current();
                    let remembered_prev = current_model
                        .map(|m| ModelKey::new(m.provider_id, m.model_id));
                    state.remembered.insert(prev, remembered_prev);
                    let restored = state.remembered.get(&name).and_then(|v| v.clone());
                    Some(restored)
                }
                _ => None,
            }
        };

        if let Some(restored) = swapped {
            self.inner.prompt.model_set(restored.map(|m| PromptModel {
                provider_id: m.provider_id,
                model_id: m.model_id,
                connection: m.connection,
                variant: m.variant.map(Some),
            }));
        }
    }

    fn connected_ids(&self) -> HashSet<String> {
        let dir = (self.inner.directory)();
        self.inner
            .providers
            .connected(&dir)
            .into_iter()
            .map(|item| item.id)
            .collect()
    }

    fn valid(&self, model: &ModelKey) -> bool {
        let dir = (self.inner.directory)();
        let all = self.inner.providers.all(&dir);
        let Some(provider) = all.get(&model.provider_id) else {
            return false;
        };
        provider.models.contains_key(&model.model_id)
            && self.connected_ids().contains(&model.provider_id)
    }

    fn recent_valid(&self) -> Option<ModelKey> {
        self.inner
            .models
            .recent()
            .list()
            .into_iter()
            .map(ModelKey::from_ref)
            .find(|item| self.valid(item))
    }

    fn fallback(&self) -> Option<ModelKey> {
        let dir = (self.inner.directory)();
        self.inner
            .providers
            .connected(&dir)
            .into_iter()
            .find_map(|provider| {
                let model_id = provider.models.values().next()?.id.clone();
                Some(ModelKey::new(provider.id, model_id))
            })
    }

    pub fn track_session_commit(
        &self,
        session_id: &str,
        selection: CommitSelection,
    ) -> UnsubscribeFn {
        self.inner
            .local
            .model()
            .track_session_commit(session_id, selection)
    }

    pub fn remembered(&self) -> BTreeMap<String, SelectionChoice> {
        self.sync_agent();
        self.inner
            .state
            .lock()
            .unwrap()
            .remembered
            .iter()
            .map(|(name, model)| {
                (
                    name.clone(),
                    SelectionChoice {
                        model: model.clone(),
                        variant: None,
                    },
                )
            })
            .collect()
    }

    pub fn ready(&self) -> bool {
        self.inner.models.ready() && self.inner.configured_model.ready()
    }

    pub fn current(&self) -> Option<SelectedModel> {
        self.sync_agent();
        if !self.inner.configured_model.ready() {
            return None;
        }

        let key = self
            .inner
            .prompt
            .model_current()
            .map(|m| ModelKey {
                provider_id: m.provider_id,
                model_id: m.model_id,
                variant: m.variant.flatten(),
                connection: m.connection,
            })
            .or_else(|| {
                self.inner
                    .configured_model
                    .principal()
                    .map(ModelKey::from_configured)
            })
            .or_else(|| (self.inner.agent)().and_then(|a| a.model))
            .or_else(|| {
                self.inner
                    .configured_model
                    .model()
                    .map(ModelKey::from_configured)
            })
            .or_else(|| self.recent_valid())
            .or_else(|| self.fallback())?;

        let model = self.inner.models.find(&key.to_ref())?;
        Some(SelectedModel {
            model,
            connection: key.connection,
        })
    }

    pub fn recent(&self) -> Vec<ListedModel> {
        self.inner
            .models
            .recent()
            .list()
            .into_iter()
            .filter_map(|key| self.inner.models.find(&key))
            .collect()
    }

    pub fn list(&self) -> Vec<ListedModel> {
        self.inner.models.list()
    }

    pub fn cycle(&self, direction: i8) {
        let items = self.recent();
        let Some(item) = self.current() else {
            return;
        };
        if items.is_empty() {
            return;
        }

        let index = items
            .iter()
            .position(|entry| entry.provider.id == item.provider_id() && entry.model.id == item.id());

        let next_index = match index {
            None => {
                if direction == 1 {
                    0
                } else {
                    items.len() - 1
                }
            }
            Some(idx) => ((idx as isize + direction as isize).rem_euclid(items.len() as isize))
                as usize,
        };

        if let Some(next) = items.get(next_index) {
            self.set(
                Some(ModelKey::new(next.provider.id.clone(), next.model.id.clone())),
                false,
            );
        }
    }

    pub fn set(&self, item: Option<ModelKey>, recent: bool) {
        self.sync_agent();
        if let Some(ref model) = item
            && !self.valid(model)
        {
            return;
        }
        let previous = self.current();
        let same = item.as_ref().is_some_and(|m| {
            previous
                .as_ref()
                .is_some_and(|p| p.provider_id() == m.provider_id && p.id() == m.model_id)
        });
        let variant = if same {
            Some(self.variant().current())
        } else {
            None
        };

        self.inner.prompt.model_set(item.as_ref().map(|m| PromptModel {
            provider_id: m.provider_id.clone(),
            model_id: m.model_id.clone(),
            connection: m.connection.clone(),
            variant,
        }));

        let Some(model) = item else {
            return;
        };
        let model_ref = model.to_ref();
        self.inner.models.set_visibility(&model_ref, true);
        if recent {
            self.inner.models.recent().push(&model_ref);
        }
    }

    pub fn visible(&self, item: &ModelKey) -> bool {
        self.inner.models.visible(&item.to_ref())
    }

    pub fn set_visibility(&self, item: &ModelKey, visible: bool) {
        self.inner.models.set_visibility(&item.to_ref(), visible);
    }

    pub fn variant(&self) -> DraftModelVariantSelection {
        DraftModelVariantSelection {
            selection: self.clone(),
        }
    }

    pub fn to_adapter_selection(&self) -> ComposerModelSelection {
        let sel_ready = self.clone();
        let sel_current = self.clone();
        let sel_var_current = self.clone();
        let sel_var_list = self.clone();
        let sel_var_set = self.clone();
        let track = commit_tracker(self.inner.local.model());

        ComposerModelSelection {
            ready: Arc::new(move || sel_ready.ready()),
            current: Arc::new(move || sel_current.current().map(selected_to_adapter)),
            variant: ComposerVariantSelection {
                current: Arc::new(move || sel_var_current.variant().current()),
                list: Arc::new(move || sel_var_list.variant().list()),
                set: Arc::new(move |value| sel_var_set.variant().set(value)),
            },
            track_session_commit: Some(track),
        }
    }
}

/// Builds a draft-scoped [`DraftComposerModelSelection`] mirroring `createComposerModelSelection`.
pub fn create_composer_model_selection(
    input: CreateComposerModelSelectionInput,
) -> DraftComposerModelSelection {
    let initial_agent = (input.agent)().map(|a| a.name);
    DraftComposerModelSelection {
        inner: Arc::new(DraftComposerModelSelectionInner {
            agent: input.agent,
            directory: input.directory,
            models: input.models,
            local: input.local,
            prompt: input.prompt,
            configured_model: input.configured_model,
            providers: input.providers,
            state: Mutex::new(DraftSelectionState {
                remembered: BTreeMap::new(),
                last_agent: initial_agent,
            }),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::state::create_memory_composer_state;
    use crate::providers::models::configured::{
        ConfigModelDocumentInfo, ConfigModelEntry, ConfigModelSelection, ConfiguredModelDataSource,
        UseConfiguredModelInput, use_configured_model,
    };
    use crate::providers::models::models::{
        ModelsDirectory, ModelsProvider, ModelsProviderProps,
    };
    use crate::providers::models::selection::{
        DurableSession, LocalDataSource, LocalProvider, LocalProviderProps,
    };
    use crate::runtime::server::client::ServerConnectionStatus;
    use crate::runtime::server::intelligence::{
        IntelligenceSettingsInput, use_intelligence_settings,
    };
    use crate::runtime::server::persistence::ModelState;
    use crate::runtime::server::runtime::GlobalModels;
    use crate::runtime::server::scope::ServerScope;
    use crate::runtime::server::types::{
        AgentModelRef as ServerAgentModelRef, Model, ModelCapabilities as ServerModelCapabilities,
        ModelModalities,
    };
    use crate::settings::model::{SettingsModel, SettingsProviderProps};
    use serde_json::json;

    fn make_model(provider_id: &str, id: &str, variants: &[&str]) -> Model {
        let variant_map = if variants.is_empty() {
            None
        } else {
            Some(
                variants
                    .iter()
                    .map(|v| ((*v).to_owned(), BTreeMap::new()))
                    .collect(),
            )
        };
        Model {
            id: id.to_owned(),
            provider_id: provider_id.to_owned(),
            name: id.to_owned(),
            capabilities: ServerModelCapabilities {
                input: ModelModalities {
                    text: true,
                    image: true,
                    pdf: provider_id == "anthropic",
                    ..Default::default()
                },
                ..Default::default()
            },
            variants: variant_map,
            ..Default::default()
        }
    }

    fn make_provider(id: &str, models: Vec<Model>) -> Provider {
        let map = models
            .into_iter()
            .map(|m| (m.id.clone(), m))
            .collect();
        Provider {
            id: id.to_owned(),
            name: id.to_owned(),
            models: map,
            ..Default::default()
        }
    }

    struct StubProviders {
        all: BTreeMap<String, Provider>,
        connected: Vec<Provider>,
        paid_count: Mutex<usize>,
        ready: Mutex<bool>,
    }

    impl ComposerProvidersSource for StubProviders {
        fn all(&self, _directory: &str) -> BTreeMap<String, Provider> {
            self.all.clone()
        }

        fn connected(&self, _directory: &str) -> Vec<Provider> {
            self.connected.clone()
        }

        fn paid_count(&self, _directory: &str) -> usize {
            *self.paid_count.lock().unwrap()
        }

        fn ready(&self, _directory: &str) -> bool {
            *self.ready.lock().unwrap()
        }
    }

    struct StubLocalData {
        agents: Mutex<Option<Vec<Agent>>>,
        providers: Arc<StubProviders>,
    }

    impl LocalDataSource for StubLocalData {
        fn agent_list(&self, _directory: &str) -> Option<AgentListInput> {
            self.agents
                .lock()
                .unwrap()
                .clone()
                .map(AgentListInput::Normalized)
        }

        fn session_get(&self, _session_id: &str) -> Option<DurableSession> {
            None
        }

        fn providers_all(&self, directory: &str) -> BTreeMap<String, Provider> {
            self.providers.all(directory)
        }

        fn providers_connected(&self, directory: &str) -> Vec<Provider> {
            self.providers.connected(directory)
        }
    }

    struct StubConfigData {
        entries: Mutex<Option<Vec<ConfigModelEntry>>>,
    }

    impl ConfiguredModelDataSource for StubConfigData {
        fn sync_config(
            &self,
            _directory: &str,
        ) -> crate::providers::models::configured::BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn list_config(&self, _directory: &str) -> Option<Vec<ConfigModelEntry>> {
            self.entries.lock().unwrap().clone()
        }
    }

    fn make_agent(name: &str, model: Option<(&str, &str)>, variant: Option<&str>) -> Agent {
        Agent {
            name: name.to_owned(),
            description: None,
            mode: AgentMode::Primary,
            native: Some(true),
            hidden: None,
            top_p: None,
            temperature: None,
            color: None,
            permission: Vec::new(),
            model: model.map(|(p, m)| ServerAgentModelRef {
                provider_id: p.to_owned(),
                model_id: m.to_owned(),
            }),
            variant: variant.map(str::to_owned),
            prompt: None,
            options: BTreeMap::new(),
            steps: None,
        }
    }

    #[tokio::test]
    async fn draft_model_selection_remembers_per_agent_models_resolves_precedence_and_cycles_variants()
    {
        let anthropic = make_provider(
            "anthropic",
            vec![make_model("anthropic", "claude-4", &["low", "high"])],
        );
        let openai = make_provider(
            "openai",
            vec![make_model("openai", "gpt-5", &["medium", "xhigh"])],
        );
        let all = BTreeMap::from([
            ("anthropic".to_owned(), anthropic.clone()),
            ("openai".to_owned(), openai.clone()),
        ]);
        let providers = Arc::new(StubProviders {
            all,
            connected: vec![anthropic, openai],
            paid_count: Mutex::new(1),
            ready: Mutex::new(true),
        });

        let global_models = GlobalModels::new(ModelState::default());
        let providers_for_models = Arc::clone(&providers);
        let models = ModelsProvider::new(ModelsProviderProps {
            directory: ModelsDirectory::Static(Some("/repo".to_owned())),
            connected_providers: Arc::new(move |_| providers_for_models.connected("/repo")),
            global_models,
        })
        .controller()
        .clone();

        let intel = use_intelligence_settings(IntelligenceSettingsInput {
            scope: ServerScope::local(),
            connection_status: Arc::new(|| ServerConnectionStatus::Connected),
            fetch_status: Arc::new(|_| {
                Box::pin(async { Ok(json!({ "settings": { "enabled": false } })) })
            }),
        });
        intel.fetch().await;

        let config_data = Arc::new(StubConfigData {
            entries: Mutex::new(Some(vec![ConfigModelEntry::Document {
                path: Some("/repo/opencode.json".to_owned()),
                info: ConfigModelDocumentInfo {
                    model: Some(ConfigModelSelection::Short(
                        "openai/gpt-5".to_owned(),
                    )),
                },
            }])),
        });
        let configured_model = use_configured_model(UseConfiguredModelInput {
            directory: Arc::new(|| "/repo".to_owned()),
            connection_status: Arc::new(|| ServerConnectionStatus::Connected),
            intelligence: intel,
            data: config_data,
        });

        let build_agent = make_agent("build", Some(("anthropic", "claude-4")), Some("high"));
        let plan_agent = make_agent("plan", None, None);

        let local_data = Arc::new(StubLocalData {
            agents: Mutex::new(Some(vec![build_agent.clone(), plan_agent.clone()])),
            providers: Arc::clone(&providers),
        });
        let local = LocalProvider::new(LocalProviderProps {
            session_id: Arc::new(|| None),
            directory: Arc::new(|| "/repo".to_owned()),
            server_scope: ServerScope::local(),
            models: models.clone(),
            settings: SettingsModel::new(SettingsProviderProps::default()),
            configured_model: configured_model.clone(),
            data: local_data.clone(),
            event_source: None,
            persistence: None,
        })
        .controller()
        .clone();

        let active_agent = Arc::new(Mutex::new(Some(ComposerModelAgentInfo::from(build_agent))));
        let agent_reader = Arc::clone(&active_agent);
        let prompt = Arc::new(create_memory_composer_state(None));

        let selection = create_composer_model_selection(CreateComposerModelSelectionInput {
            agent: Arc::new(move || agent_reader.lock().unwrap().clone()),
            directory: Arc::new(|| "/repo".to_owned()),
            models: models.clone(),
            local: local.clone(),
            prompt: prompt.clone(),
            configured_model: configured_model.clone(),
            providers: providers.clone(),
        });

        assert!(selection.ready());
        // Agent model takes precedence over configured document model.
        let current = selection.current().unwrap();
        assert_eq!(current.provider_id(), "anthropic");
        assert_eq!(current.id(), "claude-4");
        assert_eq!(selection.variant().configured().as_deref(), Some("high"));
        assert_eq!(selection.variant().current().as_deref(), Some("high"));

        // Cycling from `high` advances to `low` (BTreeMap order: ["high", "low"]), then wraps to default (`None`).
        selection.variant().cycle();
        assert_eq!(selection.variant().current().as_deref(), Some("low"));
        selection.variant().cycle();
        assert_eq!(selection.variant().current(), None);
        selection.variant().cycle();
        assert_eq!(selection.variant().current().as_deref(), Some("high"));
        selection.variant().cycle();
        assert_eq!(selection.variant().current().as_deref(), Some("low"));

        // Setting the same model preserves the current variant; setting a new model clears it.
        selection.set(Some(ModelKey::new("anthropic", "claude-4")), true);
        assert_eq!(selection.variant().current().as_deref(), Some("low"));
        selection.set(Some(ModelKey::new("openai", "gpt-5")), true);
        assert_eq!(selection.current().unwrap().id(), "gpt-5");

        // Switching to `plan` remembers `build`'s explicit model (`openai/gpt-5`) and clears draft model.
        *active_agent.lock().unwrap() = Some(ComposerModelAgentInfo::from(plan_agent));
        selection.sync_agent();
        assert!(prompt.model_current().is_none());
        let remembered = selection.remembered();
        assert_eq!(
            remembered
                .get("build")
                .and_then(|c| c.model.as_ref())
                .map(|m| m.model_id.as_str()),
            Some("gpt-5")
        );

        // Switching back to `build` restores `openai/gpt-5`.
        *active_agent.lock().unwrap() = Some(ComposerModelAgentInfo {
            name: "build".to_owned(),
            model: Some(ModelKey::new("anthropic", "claude-4")),
            variant: Some("high".to_owned()),
        });
        assert_eq!(selection.current().unwrap().id(), "gpt-5");

        // Cycling recent models steps between recent entries (`openai/gpt-5` and `anthropic/claude-4`).
        selection.cycle(1);
        assert_eq!(selection.current().unwrap().id(), "claude-4");

        // `create_composer_controls` wires agents, color, paid flag, and loading boundary.
        let selection_ref = selection.clone();
        let local_data_ref = Arc::clone(&local_data);
        let controls_handle = create_composer_controls(CreateComposerControlsInput {
            local,
            directory: Arc::new(|| "/repo".to_owned()),
            agent_list: Arc::new(move |dir| local_data_ref.agent_list(dir)),
            providers: providers.clone(),
            model: Some(ComposerControlsModelSource::Draft(selection)),
        });

        let snapshot = controls_handle.get();
        assert_eq!(snapshot.agents.options, vec!["build", "plan"]);
        assert_eq!(snapshot.agents.current, "build");
        assert_eq!((snapshot.agents.color)("build"), "var(--reddb-color-series-1)");
        assert!(snapshot.model.paid);
        assert!(!snapshot.model.loading);
        assert!((snapshot.model.selection.current)().unwrap().capabilities.input.pdf);

        // When providers are not ready or agents list is missing while visible, `loading` flips true.
        *providers.ready.lock().unwrap() = false;
        assert!(controls_handle.get().model.loading);
        *providers.ready.lock().unwrap() = true;
        *local_data.agents.lock().unwrap() = None;
        assert!(controls_handle.get().model.loading);

        // Invalid model keys are ignored by `set`.
        let before_id = selection_ref.current().unwrap().id().to_owned();
        selection_ref.set(Some(ModelKey::new("missing", "unknown")), false);
        assert_eq!(selection_ref.current().unwrap().id(), before_id);
    }
}
