//! 1:1 port of `packages/app/src/providers/catalog/providers.ts`.

use crate::providers::catalog::integrations::{
    BoxFuture, ConnectionStatusFn, DirectoryAccessorFn, IntegrationsDataSource, IntegrationsHandle,
    UseIntegrationsInput, integration_location, use_integrations,
};
use crate::runtime::server::client::ServerConnectionStatus;
use crate::runtime::server::global_sync::utils::{
    ProviderListInput, RawModelInfo, normalize_provider_list,
};
use crate::runtime::server::types::{Provider, ProviderListResponse};
use crate::schema::integration;
use crate::workspaces::location::LocationRef;
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

/// Location/catalog data surface consumed by [`use_providers`].
pub trait ProvidersDataSource: IntegrationsDataSource {
    fn provider_list(&self, location: Option<&LocationRef>) -> Option<ProviderListInput>;
    fn model_list(&self, location: Option<&LocationRef>) -> Option<Vec<RawModelInfo>>;
}

struct IntegrationsAdapter(Arc<dyn ProvidersDataSource>);

impl IntegrationsDataSource for IntegrationsAdapter {
    fn sync_info(&self) -> BoxFuture<Result<(), String>> {
        self.0.sync_info()
    }

    fn default_location(&self) -> Option<LocationRef> {
        self.0.default_location()
    }

    fn sync_catalog(&self, location: Option<LocationRef>) -> BoxFuture<Result<(), String>> {
        self.0.sync_catalog(location)
    }

    fn integration_list(&self, location: Option<&LocationRef>) -> Option<Vec<integration::Info>> {
        self.0.integration_list(location)
    }
}

pub struct UseProvidersInput {
    pub directory: DirectoryAccessorFn,
    pub connection_status: ConnectionStatusFn,
    pub data: Arc<dyn ProvidersDataSource>,
}

fn empty_provider_catalog() -> ProviderListResponse {
    ProviderListResponse {
        all: BTreeMap::new(),
        default: BTreeMap::new(),
        connected: Vec::new(),
    }
}

/// Reactive providers catalog view returned by [`use_providers`].
#[derive(Clone)]
pub struct ProvidersHandle {
    directory: DirectoryAccessorFn,
    connection_status: ConnectionStatusFn,
    data: Arc<dyn ProvidersDataSource>,
    integrations: IntegrationsHandle,
}

impl ProvidersHandle {
    pub fn location(&self) -> Option<LocationRef> {
        let dir = (self.directory)();
        integration_location(dir.as_deref())
    }

    /// Runs the sync effect: when connected, ensures default location info when no directory
    /// is specified and syncs the catalog for the resolved location, swallowing errors.
    pub async fn sync(&self) {
        if (self.connection_status)() != ServerConnectionStatus::Connected {
            return;
        }
        let location = self.location();
        if location.is_none() && self.data.sync_info().await.is_err() {
            return;
        }
        let resolved = location.or_else(|| self.data.default_location());
        let _ = self.data.sync_catalog(resolved).await;
    }

    pub fn integrations(&self) -> &IntegrationsHandle {
        &self.integrations
    }

    pub fn ready(&self) -> bool {
        let location = self.location();
        self.data.provider_list(location.as_ref()).is_some()
            && self.data.model_list(location.as_ref()).is_some()
    }

    pub fn catalog(&self) -> ProviderListResponse {
        let location = self.location();
        let Some(provider) = self.data.provider_list(location.as_ref()) else {
            return empty_provider_catalog();
        };
        let Some(model) = self.data.model_list(location.as_ref()) else {
            return empty_provider_catalog();
        };
        normalize_provider_list(provider, Some(&model))
    }

    pub fn all(&self) -> BTreeMap<String, Provider> {
        self.catalog().all
    }

    /// Default model id per provider (`default()` in `providers.ts`).
    pub fn default_models(&self) -> BTreeMap<String, String> {
        self.catalog().default
    }

    pub fn connected(&self) -> Vec<Provider> {
        let catalog = self.catalog();
        let connected: HashSet<&str> = catalog.connected.iter().map(String::as_str).collect();
        catalog
            .all
            .into_values()
            .filter(|provider| connected.contains(provider.id.as_str()))
            .collect()
    }

    /// Any stored or detected connection, or a provider with models beyond the keyless OpenCode catalog.
    /// Returns `None` until both catalogs load, so callers never mistake loading for a first run.
    pub fn any_connection(&self) -> Option<bool> {
        if !self.integrations.ready() || !self.ready() {
            return None;
        }

        if self
            .integrations
            .list()
            .iter()
            .any(|integration| !integration.connections.is_empty())
        {
            return Some(true);
        }

        let catalog = self.catalog();
        Some(catalog.connected.iter().any(|id| {
            id != "opencode"
                && catalog
                    .all
                    .get(id)
                    .is_some_and(|provider| !provider.models.is_empty())
        }))
    }

    /// Connected providers excluding a keyless `opencode` catalog with no paid models.
    pub fn paid(&self) -> Vec<(String, Provider)> {
        let catalog = self.catalog();
        let connected: HashSet<&str> = catalog.connected.iter().map(String::as_str).collect();
        catalog
            .all
            .into_iter()
            .filter(|(id, provider)| {
                connected.contains(id.as_str())
                    && (id != "opencode"
                        || provider
                            .models
                            .values()
                            .any(|model| model.cost.input != 0.0 && !model.cost.input.is_nan()))
            })
            .collect()
    }
}

pub fn use_providers(input: UseProvidersInput) -> ProvidersHandle {
    let integrations = use_integrations(UseIntegrationsInput {
        directory: Arc::clone(&input.directory),
        connection_status: Arc::clone(&input.connection_status),
        data: Arc::new(IntegrationsAdapter(Arc::clone(&input.data))),
    });
    ProvidersHandle {
        directory: input.directory,
        connection_status: input.connection_status,
        data: input.data,
        integrations,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::global_sync::utils::{
        RawModelCost, RawProviderInfo,
    };
    use crate::runtime::server::types::ModelStatus;
    use crate::schema::connection::{self, EnvInfo};
    use crate::schema::integration_id::IntegrationID;
    use std::collections::HashMap;
    use std::sync::Mutex;

    struct StubProvidersData {
        default_loc: Mutex<Option<LocationRef>>,
        info_syncs: Mutex<usize>,
        catalog_syncs: Mutex<Vec<Option<LocationRef>>>,
        integrations: Mutex<HashMap<Option<String>, Vec<integration::Info>>>,
        providers: Mutex<HashMap<Option<String>, ProviderListInput>>,
        models: Mutex<HashMap<Option<String>, Vec<RawModelInfo>>>,
    }

    impl StubProvidersData {
        fn new() -> Self {
            Self {
                default_loc: Mutex::new(Some(LocationRef {
                    directory: "/default".to_owned(),
                    workspace_id: None,
                })),
                info_syncs: Mutex::new(0),
                catalog_syncs: Mutex::new(Vec::new()),
                integrations: Mutex::new(HashMap::new()),
                providers: Mutex::new(HashMap::new()),
                models: Mutex::new(HashMap::new()),
            }
        }
    }

    impl IntegrationsDataSource for StubProvidersData {
        fn sync_info(&self) -> BoxFuture<Result<(), String>> {
            *self.info_syncs.lock().unwrap() += 1;
            Box::pin(async { Ok(()) })
        }

        fn default_location(&self) -> Option<LocationRef> {
            self.default_loc.lock().unwrap().clone()
        }

        fn sync_catalog(&self, location: Option<LocationRef>) -> BoxFuture<Result<(), String>> {
            self.catalog_syncs.lock().unwrap().push(location);
            Box::pin(async { Ok(()) })
        }

        fn integration_list(
            &self,
            location: Option<&LocationRef>,
        ) -> Option<Vec<integration::Info>> {
            let key = location.map(|loc| loc.directory.clone());
            self.integrations.lock().unwrap().get(&key).cloned()
        }
    }

    impl ProvidersDataSource for StubProvidersData {
        fn provider_list(&self, location: Option<&LocationRef>) -> Option<ProviderListInput> {
            let key = location.map(|loc| loc.directory.clone());
            self.providers.lock().unwrap().get(&key).cloned()
        }

        fn model_list(&self, location: Option<&LocationRef>) -> Option<Vec<RawModelInfo>> {
            let key = location.map(|loc| loc.directory.clone());
            self.models.lock().unwrap().get(&key).cloned()
        }
    }

    fn raw_model(id: &str, provider_id: &str, input_cost: f64) -> RawModelInfo {
        RawModelInfo {
            id: id.to_owned(),
            model_id: id.to_owned(),
            provider_id: provider_id.to_owned(),
            name: id.to_owned(),
            cost: vec![RawModelCost {
                input: input_cost,
                ..RawModelCost::default()
            }],
            status: ModelStatus::Active,
            enabled: true,
            ..RawModelInfo::default()
        }
    }

    #[tokio::test]
    async fn syncs_catalog_and_computes_connected_any_connection_and_paid() {
        let dir = Arc::new(Mutex::new(None::<String>));
        let status = Arc::new(Mutex::new(ServerConnectionStatus::Disconnected));
        let data = Arc::new(StubProvidersData::new());

        let dir_cb = Arc::clone(&dir);
        let status_cb = Arc::clone(&status);
        let handle = use_providers(UseProvidersInput {
            directory: Arc::new(move || dir_cb.lock().unwrap().clone()),
            connection_status: Arc::new(move || *status_cb.lock().unwrap()),
            data: data.clone(),
        });

        assert!(!handle.ready());
        assert!(handle.all().is_empty());
        assert!(handle.connected().is_empty());
        assert_eq!(handle.any_connection(), None);

        // Disconnected sync is a no-op.
        handle.sync().await;
        assert_eq!(*data.info_syncs.lock().unwrap(), 0);

        // Connected without directory calls sync_info then sync_catalog(default).
        *status.lock().unwrap() = ServerConnectionStatus::Connected;
        handle.sync().await;
        assert_eq!(*data.info_syncs.lock().unwrap(), 1);
        assert_eq!(
            *data.catalog_syncs.lock().unwrap(),
            vec![Some(LocationRef {
                directory: "/default".to_owned(),
                workspace_id: None,
            })]
        );

        // Populate free-only opencode provider + empty integrations -> ready, any_connection = false, paid = [].
        data.integrations.lock().unwrap().insert(None, Vec::new());
        data.providers.lock().unwrap().insert(
            None,
            ProviderListInput::Raw(vec![RawProviderInfo {
                id: "opencode".to_owned(),
                name: "OpenCode".to_owned(),
                ..RawProviderInfo::default()
            }]),
        );
        data.models
            .lock()
            .unwrap()
            .insert(None, vec![raw_model("free-1", "opencode", 0.0)]);

        assert!(handle.ready());
        assert_eq!(handle.connected().len(), 1);
        assert_eq!(
            handle.default_models().get("opencode").map(String::as_str),
            Some("free-1")
        );
        assert_eq!(handle.any_connection(), Some(false));
        assert!(handle.paid().is_empty());

        // Adding a paid model to opencode includes opencode in `paid()`.
        data.models
            .lock()
            .unwrap()
            .insert(None, vec![raw_model("pro-1", "opencode", 2.5)]);
        assert_eq!(handle.paid().len(), 1);
        assert_eq!(handle.paid()[0].0, "opencode");
        // Still keyless opencode with no integration connections -> any_connection remains false.
        assert_eq!(handle.any_connection(), Some(false));

        // Adding a non-opencode provider with models sets any_connection = true.
        data.providers.lock().unwrap().insert(
            None,
            ProviderListInput::Raw(vec![
                RawProviderInfo {
                    id: "opencode".to_owned(),
                    name: "OpenCode".to_owned(),
                    ..RawProviderInfo::default()
                },
                RawProviderInfo {
                    id: "openai".to_owned(),
                    name: "OpenAI".to_owned(),
                    ..RawProviderInfo::default()
                },
            ]),
        );
        data.models.lock().unwrap().insert(
            None,
            vec![
                raw_model("free-1", "opencode", 0.0),
                raw_model("gpt-5", "openai", 0.0),
            ],
        );
        assert_eq!(handle.any_connection(), Some(true));
        let paid_ids: Vec<String> = handle.paid().into_iter().map(|(id, _)| id).collect();
        assert_eq!(paid_ids, vec!["openai"]);

        // Integration connection alone also yields any_connection = true.
        *dir.lock().unwrap() = Some("/repo".to_owned());
        data.integrations.lock().unwrap().insert(
            Some("/repo".to_owned()),
            vec![integration::Info {
                id: IntegrationID::new("anthropic"),
                name: "Anthropic".to_owned(),
                metadata: None,
                methods: Vec::new(),
                connections: vec![connection::Info::Env(EnvInfo {
                    name: "ANTHROPIC_API_KEY".to_owned(),
                })],
            }],
        );
        data.providers
            .lock()
            .unwrap()
            .insert(Some("/repo".to_owned()), ProviderListInput::Raw(Vec::new()));
        data.models
            .lock()
            .unwrap()
            .insert(Some("/repo".to_owned()), Vec::new());
        assert_eq!(handle.any_connection(), Some(true));
    }
}
