//! 1:1 port of `packages/app/src/providers/models/manage.tsx`.
//!
//! Headless model-visibility action controller and dialog service bridge (Rule 6: no DOM/JSX).

use crate::providers::models::selection::{LocalController, ModelKey};
use crate::runtime::i18n::language::{Direction, LanguageContext};
use crate::runtime::persistence::base64::decode64;
use crate::runtime::server::types::{ModelCost, Provider};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub type ModalOpenFn = Arc<dyn Fn() -> bool + Send + Sync>;
pub type CloseModalFn = Arc<dyn Fn() + Send + Sync>;
pub type ShowConnectProviderFn = Arc<dyn Fn(Option<String>) + Send + Sync>;

/// Language metadata snapshot mirrored from `sharedLanguage(language)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedLanguageSnapshot {
    pub locale: String,
    pub intl: String,
    pub direction: Direction,
}

impl From<&LanguageContext> for SharedLanguageSnapshot {
    fn from(language: &LanguageContext) -> Self {
        Self {
            locale: language.locale().to_owned(),
            intl: language.intl().to_owned(),
            direction: language.direction(),
        }
    }
}

/// Flattened model visibility row exposed in [`ModelVisibilitySnapshot::models`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ManagedModelItem {
    pub id: String,
    pub name: String,
    pub provider: Provider,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<ModelCost>,
    pub visible: bool,
}

/// Reactive snapshot produced by [`ModelVisibilityServices::snapshot`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelVisibilitySnapshot {
    pub language: SharedLanguageSnapshot,
    pub open: bool,
    pub models: Vec<ManagedModelItem>,
}

/// Dependencies required by [`create_model_visibility_services`] and [`DialogManageModels`].
pub struct ModelVisibilityServicesInput {
    pub local: LocalController,
    pub language: LanguageContext,
    pub modal_open: ModalOpenFn,
    pub on_close: CloseModalFn,
    pub on_show_connect: ShowConnectProviderFn,
}

/// Headless action controller returned by [`create_model_visibility_services`].
#[derive(Clone)]
pub struct ModelVisibilityServices {
    local: LocalController,
    language: LanguageContext,
    modal_open: ModalOpenFn,
    on_close: CloseModalFn,
    on_show_connect: ShowConnectProviderFn,
}

impl ModelVisibilityServices {
    /// Builds the current dialog snapshot (language metadata, open flag, and model visibility list).
    pub fn snapshot(&self) -> ModelVisibilitySnapshot {
        let model_selection = self.local.model();
        let models = model_selection
            .list()
            .into_iter()
            .map(|item| {
                let id = item.model.id.clone();
                let provider_id = item.provider.id.clone();
                let visible = model_selection.visible(&ModelKey::new(provider_id, id.clone()));
                ManagedModelItem {
                    id,
                    name: item.name,
                    provider: item.provider,
                    cost: Some(item.model.cost),
                    visible,
                }
            })
            .collect();

        ModelVisibilitySnapshot {
            language: SharedLanguageSnapshot::from(&self.language),
            open: (self.modal_open)(),
            models,
        }
    }

    /// Toggles visibility for a single model.
    pub fn visible(&self, provider_id: &str, model_id: &str, checked: bool) {
        self.local
            .model()
            .set_visibility(&ModelKey::new(provider_id, model_id), checked);
    }

    /// Toggles visibility for every listed model belonging to `provider_id`.
    pub fn provider(&self, provider_id: &str, checked: bool) {
        let model_selection = self.local.model();
        for item in model_selection.list() {
            if item.provider.id == provider_id {
                model_selection.set_visibility(&ModelKey::new(provider_id, item.model.id), checked);
            }
        }
    }

    /// Opens the provider-connection dialog for the active workspace directory (`decode64(local.slug())`).
    pub fn connect(&self) {
        let slug = self.local.slug();
        let directory = decode64(Some(slug.as_str()));
        (self.on_show_connect)(directory);
    }

    /// Closes the manage-models modal.
    pub fn close(&self) {
        (self.on_close)();
    }

    pub fn language(&self) -> &LanguageContext {
        &self.language
    }
}

/// Builds the manage-models service handle matching `createModelVisibilityServices` in `manage.tsx`.
pub fn create_model_visibility_services(
    input: ModelVisibilityServicesInput,
) -> ModelVisibilityServices {
    ModelVisibilityServices {
        local: input.local,
        language: input.language,
        modal_open: input.modal_open,
        on_close: input.on_close,
        on_show_connect: input.on_show_connect,
    }
}

/// Headless dialog controller matching `DialogManageModels` in `manage.tsx`.
#[derive(Clone)]
pub struct DialogManageModels {
    pub services: ModelVisibilityServices,
}

impl DialogManageModels {
    pub fn new(input: ModelVisibilityServicesInput) -> Self {
        Self {
            services: create_model_visibility_services(input),
        }
    }
}

/// Constructs [`DialogManageModels`], mirroring `DialogManageModels()`.
pub fn dialog_manage_models(input: ModelVisibilityServicesInput) -> DialogManageModels {
    DialogManageModels::new(input)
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
    use crate::providers::models::selection::{
        DurableSession, LocalDataSource, LocalProvider, LocalProviderProps, use_local,
    };
    use crate::runtime::i18n::language::LanguageProviderProps;
    use crate::runtime::server::client::ServerConnectionStatus;
    use crate::runtime::server::global_sync::utils::AgentListInput;
    use crate::runtime::server::intelligence::{
        IntelligenceSettingsInput, use_intelligence_settings,
    };
    use crate::runtime::server::runtime::create_global_models;
    use crate::runtime::server::scope::ServerScope;
    use crate::runtime::server::types::{Agent, AgentMode, Model};
    use crate::settings::model::{SettingsModel, SettingsProviderProps};
    use serde_json::json;
    use std::collections::{BTreeMap, HashMap};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    struct EmptyConfigData;

    impl ConfiguredModelDataSource for EmptyConfigData {
        fn sync_config(&self, _directory: &str) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn list_config(&self, _directory: &str) -> Option<Vec<ConfigModelEntry>> {
            Some(Vec::new())
        }
    }

    struct StubData {
        providers: BTreeMap<String, Provider>,
    }

    impl LocalDataSource for StubData {
        fn agent_list(&self, _directory: &str) -> Option<AgentListInput> {
            Some(AgentListInput::Normalized(vec![Agent {
                name: "build".to_owned(),
                description: None,
                mode: AgentMode::Primary,
                native: None,
                hidden: None,
                top_p: None,
                temperature: None,
                color: None,
                permission: Vec::new(),
                model: None,
                variant: None,
                prompt: None,
                options: BTreeMap::new(),
                steps: None,
            }]))
        }

        fn session_get(&self, _session_id: &str) -> Option<DurableSession> {
            None
        }

        fn providers_all(&self, _directory: &str) -> BTreeMap<String, Provider> {
            self.providers.clone()
        }

        fn providers_connected(&self, _directory: &str) -> Vec<Provider> {
            self.providers.values().cloned().collect()
        }
    }

    fn make_provider(id: &str, name: &str, models: &[(&str, &str, f64)]) -> Provider {
        let mut map = BTreeMap::new();
        for &(model_id, model_name, input_cost) in models {
            let mut model = Model {
                id: model_id.to_owned(),
                provider_id: id.to_owned(),
                name: model_name.to_owned(),
                ..Default::default()
            };
            model.cost.input = input_cost;
            map.insert(model_id.to_owned(), model);
        }
        Provider {
            id: id.to_owned(),
            name: name.to_owned(),
            models: map,
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn manages_model_and_provider_visibility_connects_decoded_directory_and_closes() {
        let dir = "/workspace/redcode";
        let providers = BTreeMap::from([
            (
                "anthropic".to_owned(),
                make_provider(
                    "anthropic",
                    "Anthropic",
                    &[
                        ("claude-sonnet", "Claude Sonnet (latest)", 3.0),
                        ("claude-haiku", "Claude Haiku", 0.8),
                    ],
                ),
            ),
            (
                "openai".to_owned(),
                make_provider("openai", "OpenAI", &[("gpt-5", "GPT-5", 5.0)]),
            ),
        ]);

        let data = Arc::new(StubData { providers });
        let data_for_models = Arc::clone(&data);
        let models_provider = ModelsProvider::new(ModelsProviderProps {
            directory: ModelsDirectory::Static(Some(dir.to_owned())),
            connected_providers: Arc::new(move |_| data_for_models.providers_connected(dir)),
            global_models: create_global_models(None),
        });
        let models = use_models(Some(&models_provider)).unwrap().clone();

        let intelligence = use_intelligence_settings(IntelligenceSettingsInput {
            scope: ServerScope::local(),
            connection_status: Arc::new(|| ServerConnectionStatus::Connected),
            fetch_status: Arc::new(|_| Box::pin(async { Ok(json!({ "settings": { "enabled": false } })) })),
        });
        intelligence.fetch().await;

        let configured = use_configured_model(UseConfiguredModelInput {
            directory: Arc::new(move || dir.to_owned()),
            connection_status: Arc::new(|| ServerConnectionStatus::Connected),
            intelligence,
            data: Arc::new(EmptyConfigData),
        });

        let local_provider = LocalProvider::new(LocalProviderProps {
            session_id: Arc::new(|| None),
            directory: Arc::new(move || dir.to_owned()),
            server_scope: ServerScope::make("manage-test"),
            models,
            settings: SettingsModel::new(SettingsProviderProps::default()),
            configured_model: configured,
            data,
            event_source: None,
            persistence: None,
        });
        let local = use_local(Some(&local_provider)).unwrap().clone();

        let is_open = Arc::new(AtomicBool::new(true));
        let is_open_reader = Arc::clone(&is_open);
        let close_count = Arc::new(AtomicUsize::new(0));
        let close_count_cb = Arc::clone(&close_count);
        let connect_dirs = Arc::new(Mutex::new(Vec::<Option<String>>::new()));
        let connect_dirs_cb = Arc::clone(&connect_dirs);

        let dialog = dialog_manage_models(ModelVisibilityServicesInput {
            local,
            language: LanguageContext::new(LanguageProviderProps::default()),
            modal_open: Arc::new(move || is_open_reader.load(Ordering::SeqCst)),
            on_close: Arc::new(move || {
                close_count_cb.fetch_add(1, Ordering::SeqCst);
            }),
            on_show_connect: Arc::new(move |directory| {
                connect_dirs_cb.lock().unwrap().push(directory);
            }),
        });

        let snap = dialog.services.snapshot();
        assert!(snap.open);
        assert_eq!(snap.language.locale, "en");
        assert_eq!(snap.language.direction, Direction::Ltr);
        assert_eq!(snap.models.len(), 3);
        assert!(snap.models.iter().all(|m| m.visible));
        let sonnet = snap
            .models
            .iter()
            .find(|m| m.id == "claude-sonnet")
            .unwrap();
        assert_eq!(sonnet.name, "Claude Sonnet");
        assert_eq!(sonnet.cost.as_ref().map(|c| c.input), Some(3.0));

        // Hide a single model.
        dialog.services.visible("openai", "gpt-5", false);
        let snap = dialog.services.snapshot();
        assert!(
            !snap
                .models
                .iter()
                .find(|m| m.id == "gpt-5")
                .unwrap()
                .visible
        );
        assert!(
            snap.models
                .iter()
                .find(|m| m.id == "claude-sonnet")
                .unwrap()
                .visible
        );

        // Hide all models for "anthropic", leaving "openai" unchanged.
        dialog.services.provider("anthropic", false);
        let snap = dialog.services.snapshot();
        let vis_by_id: HashMap<String, bool> = snap
            .models
            .iter()
            .map(|m| (m.id.clone(), m.visible))
            .collect();
        assert_eq!(vis_by_id.get("claude-sonnet"), Some(&false));
        assert_eq!(vis_by_id.get("claude-haiku"), Some(&false));
        assert_eq!(vis_by_id.get("gpt-5"), Some(&false));

        // Re-enable all models for "anthropic".
        dialog.services.provider("anthropic", true);
        let snap = dialog.services.snapshot();
        assert!(
            snap.models
                .iter()
                .filter(|m| m.provider.id == "anthropic")
                .all(|m| m.visible)
        );
        assert!(
            !snap
                .models
                .iter()
                .find(|m| m.id == "gpt-5")
                .unwrap()
                .visible
        );

        // connect() decodes local.slug() back to the workspace directory.
        dialog.services.connect();
        assert_eq!(
            *connect_dirs.lock().unwrap(),
            vec![Some(dir.to_owned())]
        );

        // close() invokes the modal close callback and open reflects updated signal.
        dialog.services.close();
        assert_eq!(close_count.load(Ordering::SeqCst), 1);
        is_open.store(false, Ordering::SeqCst);
        assert!(!dialog.services.snapshot().open);
        assert_eq!(dialog.services.language().locale(), "en");
    }
}
