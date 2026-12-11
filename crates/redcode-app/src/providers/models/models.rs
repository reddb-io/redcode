//! 1:1 port of `packages/app/src/providers/models/models.tsx`.
//!
//! Headless models controller and context provider (Rule 6: no DOM/JSX).

use crate::runtime::server::persistence::{ModelRefEntry, ModelVisibility, UserModelEntry};
use crate::runtime::server::runtime::GlobalModels;
use crate::runtime::server::types::{Model, Provider};
use crate::schema::model_presentation::{
    ModelRef, favorite_models, preference_key, recent_models,
};
use crate::ui::context::helper::{SimpleContext, create_simple_context};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub const MODELS_CONTEXT_NAME: &str = "Models";

/// Model identifier matching `export type ModelKey = { providerID: string; modelID: string }`.
pub type ModelKey = ModelRef;

pub type DirectoryAccessorFn = Arc<dyn Fn() -> Option<String> + Send + Sync>;
pub type ConnectedProvidersFn = Arc<dyn Fn(Option<&str>) -> Vec<Provider> + Send + Sync>;

/// Static or dynamic directory input matching `directory?: string | Accessor<string | undefined>`.
#[derive(Clone)]
pub enum ModelsDirectory {
    Static(Option<String>),
    Accessor(DirectoryAccessorFn),
}

impl Default for ModelsDirectory {
    fn default() -> Self {
        Self::Static(None)
    }
}

impl ModelsDirectory {
    pub fn resolve(&self) -> Option<String> {
        match self {
            Self::Static(value) => value.clone(),
            Self::Accessor(accessor) => accessor(),
        }
    }
}

/// Flattened connected model entry exposed by [`ModelsController::list`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ListedModel {
    pub model: Model,
    pub provider: Provider,
    pub name: String,
    pub latest: bool,
}

impl ListedModel {
    pub fn id(&self) -> &str {
        &self.model.id
    }

    pub fn provider_id(&self) -> &str {
        &self.provider.id
    }
}

fn model_key_str(model: &ModelKey) -> String {
    format!("{}:{}", model.provider_id, model.model_id)
}

fn variant_key(model: &ModelKey) -> String {
    format!("{}/{}", model.provider_id, model.model_id)
}

fn to_model_key(entry: &ModelRefEntry) -> ModelKey {
    ModelKey {
        provider_id: entry.provider_id.clone(),
        model_id: entry.model_id.clone(),
    }
}

fn to_ref_entry(model: &ModelKey) -> ModelRefEntry {
    ModelRefEntry {
        provider_id: model.provider_id.clone(),
        model_id: model.model_id.clone(),
    }
}

/// Props accepted by [`ModelsProvider`].
#[derive(Clone)]
pub struct ModelsProviderProps {
    pub directory: ModelsDirectory,
    pub connected_providers: ConnectedProvidersFn,
    pub global_models: GlobalModels,
}

/// Recent-models sub-API exposed on [`ModelsController`].
#[derive(Clone)]
pub struct ModelsRecent {
    global_models: GlobalModels,
}

impl ModelsRecent {
    pub fn list(&self) -> Vec<ModelKey> {
        self.global_models
            .recent()
            .iter()
            .map(to_model_key)
            .collect()
    }

    pub fn push(&self, model: &ModelKey) {
        self.global_models.set(|store| {
            let current: Vec<ModelKey> = store.recent.iter().map(to_model_key).collect();
            store.recent = recent_models(model, &current)
                .iter()
                .map(to_ref_entry)
                .collect();
        });
    }
}

/// Favorite-models sub-API exposed on [`ModelsController`].
#[derive(Clone)]
pub struct ModelsFavorite {
    global_models: GlobalModels,
}

impl ModelsFavorite {
    pub fn list(&self) -> Vec<ModelKey> {
        self.global_models
            .store()
            .favorite
            .iter()
            .map(to_model_key)
            .collect()
    }

    fn favorite_keys(&self) -> HashSet<String> {
        self.global_models
            .store()
            .favorite
            .iter()
            .map(|entry| preference_key(&to_model_key(entry)))
            .collect()
    }

    pub fn has(&self, model: &ModelKey) -> bool {
        self.favorite_keys().contains(&preference_key(model))
    }

    pub fn set(&self, model: &ModelKey, enabled: bool) {
        self.global_models.set(|store| {
            let current: Vec<ModelKey> = store.favorite.iter().map(to_model_key).collect();
            store.favorite = favorite_models(model, &current, enabled)
                .iter()
                .map(to_ref_entry)
                .collect();
        });
    }

    pub fn toggle(&self, model: &ModelKey) {
        let enabled = !self.has(model);
        self.set(model, enabled);
    }
}

/// Variant-selection sub-API exposed on [`ModelsController`].
#[derive(Clone)]
pub struct ModelsVariant {
    global_models: GlobalModels,
}

impl ModelsVariant {
    pub fn get(&self, model: &ModelKey) -> Option<String> {
        let key = variant_key(model);
        self.global_models.store().variant.get(&key).cloned()
    }

    pub fn set(&self, model: &ModelKey, value: Option<&str>) {
        let key = variant_key(model);
        let next = value.unwrap_or("default").to_owned();
        self.global_models.set(|store| {
            store.variant.insert(key, next);
        });
    }
}

/// Headless models controller matching the value returned by `useModels()`.
#[derive(Clone)]
pub struct ModelsController {
    directory: ModelsDirectory,
    connected_providers: ConnectedProvidersFn,
    global_models: GlobalModels,
}

impl ModelsController {
    pub fn ready(&self) -> bool {
        self.global_models.ready()
    }

    pub fn list(&self) -> Vec<ListedModel> {
        let dir = self.directory.resolve();
        let providers = (self.connected_providers)(dir.as_deref());
        let mut out = Vec::new();
        for provider in providers {
            for model in provider.models.values() {
                let latest = model.name.contains("(latest)");
                let name = model.name.replacen("(latest)", "", 1).trim().to_owned();
                let mut normalized_model = model.clone();
                normalized_model.name = name.clone();
                out.push(ListedModel {
                    model: normalized_model,
                    provider: provider.clone(),
                    name,
                    latest,
                });
            }
        }
        out
    }

    pub fn find(&self, key: &ModelKey) -> Option<ListedModel> {
        self.list()
            .into_iter()
            .find(|item| item.model.id == key.model_id && item.provider.id == key.provider_id)
    }

    fn visibility_map(&self) -> HashMap<String, ModelVisibility> {
        let store = self.global_models.store();
        let mut map = HashMap::with_capacity(store.user.len());
        for item in store.user {
            map.insert(format!("{}:{}", item.provider_id, item.model_id), item.visibility);
        }
        map
    }

    /// Every connected model can be picked; the Models settings only hide the ones a person turned off.
    pub fn visible(&self, model: &ModelKey) -> bool {
        self.visibility_map().get(&model_key_str(model)) != Some(&ModelVisibility::Hide)
    }

    pub fn set_visibility(&self, model: &ModelKey, state: bool) {
        let visibility = if state {
            ModelVisibility::Show
        } else {
            ModelVisibility::Hide
        };
        self.global_models.set(|store| {
            if let Some(existing) = store
                .user
                .iter_mut()
                .find(|x| x.model_id == model.model_id && x.provider_id == model.provider_id)
            {
                existing.visibility = visibility;
                return;
            }
            store.user.push(UserModelEntry {
                provider_id: model.provider_id.clone(),
                model_id: model.model_id.clone(),
                visibility,
                favorite: None,
            });
        });
    }

    pub fn recent(&self) -> ModelsRecent {
        ModelsRecent {
            global_models: self.global_models.clone(),
        }
    }

    pub fn favorite(&self) -> ModelsFavorite {
        ModelsFavorite {
            global_models: self.global_models.clone(),
        }
    }

    pub fn variant(&self) -> ModelsVariant {
        ModelsVariant {
            global_models: self.global_models.clone(),
        }
    }
}

/// Headless provider wrapper matching `ModelsProvider`.
#[derive(Clone)]
pub struct ModelsProvider {
    controller: ModelsController,
}

impl ModelsProvider {
    pub fn new(props: ModelsProviderProps) -> Self {
        Self {
            controller: create_models_context().provide(props),
        }
    }

    pub fn controller(&self) -> &ModelsController {
        &self.controller
    }
}

/// Builds the `SimpleContext` descriptor for `Models` (`gate: false`).
pub fn create_models_context() -> SimpleContext<ModelsController, ModelsProviderProps> {
    create_simple_context(
        MODELS_CONTEXT_NAME,
        Some(false),
        |props: ModelsProviderProps| ModelsController {
            directory: props.directory,
            connected_providers: props.connected_providers,
            global_models: props.global_models,
        },
    )
}

/// Resolves the active models controller, mirroring `useModels`.
pub fn use_models(provider: Option<&ModelsProvider>) -> Result<&ModelsController> {
    let ctx = create_models_context();
    ctx.require(provider.map(ModelsProvider::controller))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::runtime::create_global_models;
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    fn make_provider(id: &str, name: &str, models: &[(&str, &str)]) -> Provider {
        let mut map = BTreeMap::new();
        for &(model_id, model_name) in models {
            map.insert(
                model_id.to_owned(),
                Model {
                    id: model_id.to_owned(),
                    provider_id: id.to_owned(),
                    name: model_name.to_owned(),
                    ..Default::default()
                },
            );
        }
        Provider {
            id: id.to_owned(),
            name: name.to_owned(),
            models: map,
            ..Default::default()
        }
    }

    #[test]
    fn lists_models_strips_latest_tag_finds_and_manages_visibility_favorites_recents_and_variants() {
        let missing = use_models(None).err().unwrap();
        assert_eq!(
            missing.to_string(),
            "Models context must be used within a context provider"
        );
        assert!(!create_models_context().gate());

        let active_dir = Arc::new(Mutex::new(Some("/repo-a".to_owned())));
        let dir_reader = Arc::clone(&active_dir);
        let global_models = create_global_models(None);

        let provider = ModelsProvider::new(ModelsProviderProps {
            directory: ModelsDirectory::Accessor(Arc::new(move || {
                dir_reader.lock().unwrap().clone()
            })),
            connected_providers: Arc::new(|dir| match dir {
                Some("/repo-a") => vec![
                    make_provider(
                        "anthropic",
                        "Anthropic",
                        &[
                            ("claude-sonnet", "Claude Sonnet (latest)"),
                            ("claude-haiku", "Claude Haiku"),
                        ],
                    ),
                    make_provider("openai", "OpenAI", &[("gpt-5", "GPT-5")]),
                ],
                _ => vec![],
            }),
            global_models,
        });

        let models = use_models(Some(&provider)).unwrap();
        assert!(models.ready());

        // List strips "(latest)" and records `latest: true`.
        let listed = models.list();
        assert_eq!(listed.len(), 3);

        let sonnet_key = ModelKey {
            provider_id: "anthropic".to_owned(),
            model_id: "claude-sonnet".to_owned(),
        };
        let haiku_key = ModelKey {
            provider_id: "anthropic".to_owned(),
            model_id: "claude-haiku".to_owned(),
        };
        let gpt_key = ModelKey {
            provider_id: "openai".to_owned(),
            model_id: "gpt-5".to_owned(),
        };

        let found_sonnet = models.find(&sonnet_key).unwrap();
        assert_eq!(found_sonnet.name, "Claude Sonnet");
        assert!(found_sonnet.latest);
        assert_eq!(found_sonnet.provider.name, "Anthropic");

        let found_haiku = models.find(&haiku_key).unwrap();
        assert_eq!(found_haiku.name, "Claude Haiku");
        assert!(!found_haiku.latest);

        // Visibility defaults to true; hiding and re-showing updates existing user entry in place.
        assert!(models.visible(&sonnet_key));
        models.set_visibility(&sonnet_key, false);
        assert!(!models.visible(&sonnet_key));
        models.set_visibility(&sonnet_key, true);
        assert!(models.visible(&sonnet_key));

        // Favorites toggle, set, and order newest-first.
        assert!(!models.favorite().has(&sonnet_key));
        models.favorite().toggle(&sonnet_key);
        assert!(models.favorite().has(&sonnet_key));
        models.favorite().set(&gpt_key, true);
        assert_eq!(
            models.favorite().list(),
            vec![gpt_key.clone(), sonnet_key.clone()]
        );
        models.favorite().toggle(&gpt_key);
        assert!(!models.favorite().has(&gpt_key));
        assert_eq!(models.favorite().list(), vec![sonnet_key.clone()]);

        // Recents are newest-first, unique, capped at 10.
        models.recent().push(&sonnet_key);
        models.recent().push(&gpt_key);
        models.recent().push(&sonnet_key);
        assert_eq!(
            models.recent().list(),
            vec![sonnet_key.clone(), gpt_key.clone()]
        );

        // Variants store under `providerID/modelID` and default `None` to `"default"`.
        assert_eq!(models.variant().get(&sonnet_key), None);
        models.variant().set(&sonnet_key, Some("high"));
        assert_eq!(models.variant().get(&sonnet_key).as_deref(), Some("high"));
        models.variant().set(&sonnet_key, None);
        assert_eq!(
            models.variant().get(&sonnet_key).as_deref(),
            Some("default")
        );

        // Switching directory dynamically updates connected providers list.
        *active_dir.lock().unwrap() = Some("/empty".to_owned());
        assert!(models.list().is_empty());
        assert_eq!(models.find(&sonnet_key), None);
    }
}
