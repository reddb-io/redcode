//! 1:1 port of `packages/app/src/providers/models/configured.ts`.

use crate::runtime::server::client::ServerConnectionStatus;
use crate::runtime::server::intelligence::IntelligenceSettings;
use crate::schema::connection;
use crate::schema::model;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type DirectoryAccessorFn = Arc<dyn Fn() -> String + Send + Sync>;
pub type ConnectionStatusFn = Arc<dyn Fn() -> ServerConnectionStatus + Send + Sync>;

/// Resolved configured model returned by [`ConfiguredModelHandle::model`] and
/// [`ConfiguredModelHandle::principal`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfiguredModel {
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(rename = "modelID")]
    pub model_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<connection::Ref>,
}

/// Model entry inside a config document (`ConfigModel.Selection` in `@opencode/schema`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ConfigModelSelection {
    Short(String),
    Explicit {
        #[serde(rename = "providerID")]
        provider_id: String,
        model: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        variant: Option<String>,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigModelDocumentInfo {
    #[serde(default)]
    pub model: Option<ConfigModelSelection>,
}

/// Config list entry mirroring `Config.Entry` (`document` or `directory`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ConfigModelEntry {
    Document {
        #[serde(skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        info: ConfigModelDocumentInfo,
    },
    Directory {
        path: String,
    },
}

/// Config data source consumed by [`use_configured_model`].
pub trait ConfiguredModelDataSource: Send + Sync {
    fn sync_config(&self, directory: &str) -> BoxFuture<Result<(), String>>;
    fn list_config(&self, directory: &str) -> Option<Vec<ConfigModelEntry>>;
}

pub struct UseConfiguredModelInput {
    pub directory: DirectoryAccessorFn,
    pub connection_status: ConnectionStatusFn,
    pub intelligence: IntelligenceSettings,
    pub data: Arc<dyn ConfiguredModelDataSource>,
}

/// Extracts the principal model from an intelligence status payload when `settings.enabled` is true.
pub fn resolve_principal_model(status: Option<&Value>) -> Option<ConfiguredModel> {
    let settings = status?.get("settings")?.as_object()?;
    if settings.get("enabled").and_then(Value::as_bool) != Some(true) {
        return None;
    }
    let principal_val = settings.get("principal")?;
    let model_ref: model::Ref = serde_json::from_value(principal_val.clone()).ok()?;
    Some(ConfiguredModel {
        provider_id: model_ref.provider_id.as_str().to_owned(),
        model_id: model_ref.id.as_str().to_owned(),
        variant: model_ref.variant.map(|v| v.as_str().to_owned()),
        connection: model_ref.connection,
    })
}

/// Resolves the last config document defining `info.model`.
pub fn resolve_document_model(documents: Option<&[ConfigModelEntry]>) -> Option<ConfiguredModel> {
    let entry = documents?.iter().rev().find(|entry| {
        matches!(
            entry,
            ConfigModelEntry::Document {
                info: ConfigModelDocumentInfo { model: Some(_) },
                ..
            }
        )
    })?;

    let ConfigModelEntry::Document { info, .. } = entry else {
        return None;
    };
    let model = info.model.as_ref()?;

    match model {
        ConfigModelSelection::Explicit {
            provider_id,
            model,
            variant,
        } => Some(ConfiguredModel {
            provider_id: provider_id.clone(),
            model_id: model.clone(),
            variant: variant.clone(),
            connection: None,
        }),
        ConfigModelSelection::Short(raw) => {
            if raw.is_empty() {
                return None;
            }
            let mut parts = raw.split('/');
            let provider_id = parts.next().unwrap_or_default().to_owned();
            let model_id = parts.collect::<Vec<_>>().join("/");
            Some(ConfiguredModel {
                provider_id,
                model_id,
                variant: None,
                connection: None,
            })
        }
    }
}

/// Handle returned by [`use_configured_model`].
#[derive(Clone)]
pub struct ConfiguredModelHandle {
    directory: DirectoryAccessorFn,
    connection_status: ConnectionStatusFn,
    intelligence: IntelligenceSettings,
    data: Arc<dyn ConfiguredModelDataSource>,
    last_sync_key: Arc<Mutex<Option<(String, ServerConnectionStatus)>>>,
}

impl ConfiguredModelHandle {
    /// Synchronizes config when `(location.directory, connection.status)` changes
    /// (matching Solid's `createEffect(on(() => [location().directory, server.connection.status()], ...))`).
    pub async fn sync(&self) {
        let directory = (self.directory)();
        let status = (self.connection_status)();
        let key = (directory.clone(), status);
        {
            let mut last = self.last_sync_key.lock().unwrap();
            if last.as_ref() == Some(&key) {
                return;
            }
            *last = Some(key);
        }
        let _ = self.data.sync_config(&directory).await;
    }

    pub fn principal(&self) -> Option<ConfiguredModel> {
        let status = self.intelligence.status();
        resolve_principal_model(status.as_ref())
    }

    pub fn model(&self) -> Option<ConfiguredModel> {
        if let Some(principal) = self.principal() {
            return Some(principal);
        }
        let directory = (self.directory)();
        let documents = self.data.list_config(&directory);
        resolve_document_model(documents.as_deref())
    }

    pub fn ready(&self) -> bool {
        let directory = (self.directory)();
        self.data.list_config(&directory).is_some() && self.intelligence.ready()
    }
}

pub fn use_configured_model(input: UseConfiguredModelInput) -> ConfiguredModelHandle {
    ConfiguredModelHandle {
        directory: input.directory,
        connection_status: input.connection_status,
        intelligence: input.intelligence,
        data: input.data,
        last_sync_key: Arc::new(Mutex::new(None)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::intelligence::{
        IntelligenceSettingsInput, use_intelligence_settings,
    };
    use crate::runtime::server::scope::ServerScope;
    use crate::schema::credential;
    use serde_json::json;
    use std::collections::HashMap;

    struct StubConfigData {
        synced: Mutex<Vec<String>>,
        configs: Mutex<HashMap<String, Vec<ConfigModelEntry>>>,
    }

    impl StubConfigData {
        fn new() -> Self {
            Self {
                synced: Mutex::new(Vec::new()),
                configs: Mutex::new(HashMap::new()),
            }
        }
    }

    impl ConfiguredModelDataSource for StubConfigData {
        fn sync_config(&self, directory: &str) -> BoxFuture<Result<(), String>> {
            self.synced.lock().unwrap().push(directory.to_owned());
            Box::pin(async { Ok(()) })
        }

        fn list_config(&self, directory: &str) -> Option<Vec<ConfigModelEntry>> {
            self.configs.lock().unwrap().get(directory).cloned()
        }
    }

    #[tokio::test]
    async fn resolves_principal_over_documents_handles_short_and_explicit_and_tracks_ready() {
        let dir = Arc::new(Mutex::new("/repo".to_owned()));
        let status = Arc::new(Mutex::new(ServerConnectionStatus::Connected));
        let intel_payload = Arc::new(Mutex::new(json!({
            "settings": {
                "enabled": false,
                "principal": {
                    "providerID": "anthropic",
                    "id": "claude-opus"
                }
            }
        })));

        let status_for_intel = Arc::clone(&status);
        let payload_for_intel = Arc::clone(&intel_payload);
        let intelligence = use_intelligence_settings(IntelligenceSettingsInput {
            scope: ServerScope::local(),
            connection_status: Arc::new(move || *status_for_intel.lock().unwrap()),
            fetch_status: Arc::new(move |_| {
                let value = payload_for_intel.lock().unwrap().clone();
                Box::pin(async move { Ok(value) })
            }),
        });

        let data = Arc::new(StubConfigData::new());
        let dir_cb = Arc::clone(&dir);
        let status_cb = Arc::clone(&status);
        let configured = use_configured_model(UseConfiguredModelInput {
            directory: Arc::new(move || dir_cb.lock().unwrap().clone()),
            connection_status: Arc::new(move || *status_cb.lock().unwrap()),
            intelligence: intelligence.clone(),
            data: data.clone(),
        });

        // Sync runs once per (directory, status) change.
        configured.sync().await;
        configured.sync().await;
        assert_eq!(*data.synced.lock().unwrap(), vec!["/repo"]);

        *status.lock().unwrap() = ServerConnectionStatus::Reconnecting;
        configured.sync().await;
        assert_eq!(*data.synced.lock().unwrap(), vec!["/repo", "/repo"]);
        *status.lock().unwrap() = ServerConnectionStatus::Connected;

        // Neither config documents nor intelligence settings are loaded yet.
        assert!(!configured.ready());
        assert_eq!(configured.principal(), None);
        assert_eq!(configured.model(), None);

        // Fetch intelligence with enabled=false: intelligence ready, config still missing.
        intelligence.fetch().await;
        assert!(!configured.ready());
        assert_eq!(configured.principal(), None);

        // Populate documents: last document with a model wins, preserving multi-slash IDs.
        data.configs.lock().unwrap().insert(
            "/repo".to_owned(),
            vec![
                ConfigModelEntry::Document {
                    path: Some("/global.json".to_owned()),
                    info: ConfigModelDocumentInfo {
                        model: Some(ConfigModelSelection::Short("openai/gpt-4o".to_owned())),
                    },
                },
                ConfigModelEntry::Directory {
                    path: "/repo/.opencode".to_owned(),
                },
                ConfigModelEntry::Document {
                    path: Some("/repo/opencode.json".to_owned()),
                    info: ConfigModelDocumentInfo {
                        model: Some(ConfigModelSelection::Short(
                            "openrouter/openai/gpt-5".to_owned(),
                        )),
                    },
                },
                ConfigModelEntry::Document {
                    path: Some("/repo/empty.json".to_owned()),
                    info: ConfigModelDocumentInfo { model: None },
                },
            ],
        );

        assert!(configured.ready());
        assert_eq!(
            configured.model(),
            Some(ConfiguredModel {
                provider_id: "openrouter".to_owned(),
                model_id: "openai/gpt-5".to_owned(),
                variant: None,
                connection: None,
            })
        );

        // Explicit object model selection preserves variant.
        data.configs.lock().unwrap().insert(
            "/repo".to_owned(),
            vec![ConfigModelEntry::Document {
                path: Some("/repo/opencode.json".to_owned()),
                info: ConfigModelDocumentInfo {
                    model: Some(ConfigModelSelection::Explicit {
                        provider_id: "anthropic".to_owned(),
                        model: "claude-sonnet".to_owned(),
                        variant: Some("high".to_owned()),
                    }),
                },
            }],
        );
        assert_eq!(
            configured.model(),
            Some(ConfiguredModel {
                provider_id: "anthropic".to_owned(),
                model_id: "claude-sonnet".to_owned(),
                variant: Some("high".to_owned()),
                connection: None,
            })
        );

        // Enabled intelligence principal overrides document configuration and preserves connection.
        *intel_payload.lock().unwrap() = json!({
            "settings": {
                "enabled": true,
                "principal": {
                    "providerID": "anthropic",
                    "id": "claude-opus",
                    "variant": "max",
                    "connection": { "type": "credential", "id": "cred_1" }
                }
            }
        });
        intelligence.refetch().await;

        let expected_principal = ConfiguredModel {
            provider_id: "anthropic".to_owned(),
            model_id: "claude-opus".to_owned(),
            variant: Some("max".to_owned()),
            connection: Some(connection::Ref::Credential {
                id: credential::ID("cred_1".to_owned()),
            }),
        };
        assert_eq!(configured.principal(), Some(expected_principal.clone()));
        assert_eq!(configured.model(), Some(expected_principal));
    }
}
