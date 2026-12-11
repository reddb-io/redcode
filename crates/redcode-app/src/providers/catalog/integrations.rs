//! 1:1 port of `packages/app/src/providers/catalog/integrations.ts`.

use crate::runtime::server::client::ServerConnectionStatus;
use crate::schema::integration;
use crate::workspaces::location::LocationRef;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type DirectoryAccessorFn = Arc<dyn Fn() -> Option<String> + Send + Sync>;
pub type ConnectionStatusFn = Arc<dyn Fn() -> ServerConnectionStatus + Send + Sync>;

/// Location/catalog data surface consumed by [`use_integrations`].
pub trait IntegrationsDataSource: Send + Sync {
    fn sync_info(&self) -> BoxFuture<Result<(), String>>;
    fn default_location(&self) -> Option<LocationRef>;
    fn sync_catalog(&self, location: Option<LocationRef>) -> BoxFuture<Result<(), String>>;
    fn integration_list(&self, location: Option<&LocationRef>) -> Option<Vec<integration::Info>>;
}

pub struct UseIntegrationsInput {
    pub directory: DirectoryAccessorFn,
    pub connection_status: ConnectionStatusFn,
    pub data: Arc<dyn IntegrationsDataSource>,
}

/// Converts an optional directory string to a `LocationRef`, treating empty strings as absent.
pub fn integration_location(directory: Option<&str>) -> Option<LocationRef> {
    directory
        .filter(|value| !value.is_empty())
        .map(|value| LocationRef {
            directory: value.to_owned(),
            workspace_id: None,
        })
}

/// Reactive integrations view returned by [`use_integrations`].
#[derive(Clone)]
pub struct IntegrationsHandle {
    directory: DirectoryAccessorFn,
    connection_status: ConnectionStatusFn,
    data: Arc<dyn IntegrationsDataSource>,
}

impl IntegrationsHandle {
    pub fn location(&self) -> Option<LocationRef> {
        let value = (self.directory)();
        integration_location(value.as_deref())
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
        let target = location.or_else(|| self.data.default_location());
        let _ = self.data.sync_catalog(target).await;
    }

    pub fn ready(&self) -> bool {
        let location = self.location();
        self.data.integration_list(location.as_ref()).is_some()
    }

    pub fn list(&self) -> Vec<integration::Info> {
        let location = self.location();
        self.data
            .integration_list(location.as_ref())
            .unwrap_or_default()
    }
}

pub fn use_integrations(input: UseIntegrationsInput) -> IntegrationsHandle {
    IntegrationsHandle {
        directory: input.directory,
        connection_status: input.connection_status,
        data: input.data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::integration_id::IntegrationID;
    use std::collections::HashMap;
    use std::sync::Mutex;

    struct StubDataSource {
        default_loc: Mutex<Option<LocationRef>>,
        info_syncs: Mutex<usize>,
        catalog_syncs: Mutex<Vec<Option<LocationRef>>>,
        fail_info: Mutex<bool>,
        entries: Mutex<HashMap<Option<String>, Vec<integration::Info>>>,
    }

    impl StubDataSource {
        fn new() -> Self {
            Self {
                default_loc: Mutex::new(Some(LocationRef {
                    directory: "/default".to_owned(),
                    workspace_id: None,
                })),
                info_syncs: Mutex::new(0),
                catalog_syncs: Mutex::new(Vec::new()),
                fail_info: Mutex::new(false),
                entries: Mutex::new(HashMap::new()),
            }
        }
    }

    impl IntegrationsDataSource for StubDataSource {
        fn sync_info(&self) -> BoxFuture<Result<(), String>> {
            *self.info_syncs.lock().unwrap() += 1;
            let fail = *self.fail_info.lock().unwrap();
            Box::pin(async move {
                if fail {
                    Err("offline".to_owned())
                } else {
                    Ok(())
                }
            })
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
            let key = location.map(|l| l.directory.clone());
            self.entries.lock().unwrap().get(&key).cloned()
        }
    }

    fn sample_integration(id: &str, name: &str) -> integration::Info {
        integration::Info {
            id: IntegrationID::new(id),
            name: name.to_owned(),
            metadata: None,
            methods: Vec::new(),
            connections: Vec::new(),
        }
    }

    #[tokio::test]
    async fn syncs_default_or_explicit_location_only_when_connected_and_exposes_ready_and_list() {
        let dir = Arc::new(Mutex::new(None::<String>));
        let status = Arc::new(Mutex::new(ServerConnectionStatus::Disconnected));
        let data = Arc::new(StubDataSource::new());

        let dir_cb = Arc::clone(&dir);
        let status_cb = Arc::clone(&status);
        let handle = use_integrations(UseIntegrationsInput {
            directory: Arc::new(move || dir_cb.lock().unwrap().clone()),
            connection_status: Arc::new(move || *status_cb.lock().unwrap()),
            data: data.clone(),
        });

        // Not ready before data exists; list defaults to empty.
        assert!(!handle.ready());
        assert!(handle.list().is_empty());

        // Disconnected sync is a no-op.
        handle.sync().await;
        assert_eq!(*data.info_syncs.lock().unwrap(), 0);
        assert!(data.catalog_syncs.lock().unwrap().is_empty());

        // Connected without directory calls sync_info then sync_catalog(default_location).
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

        // Empty string directory behaves like None.
        *dir.lock().unwrap() = Some(String::new());
        assert_eq!(handle.location(), None);

        // Explicit directory skips sync_info and syncs that directory's catalog directly.
        *dir.lock().unwrap() = Some("/repo".to_owned());
        handle.sync().await;
        assert_eq!(*data.info_syncs.lock().unwrap(), 1);
        assert_eq!(
            data.catalog_syncs.lock().unwrap().last().cloned(),
            Some(Some(LocationRef {
                directory: "/repo".to_owned(),
                workspace_id: None,
            }))
        );

        // Populating entries marks handle ready and returns the list.
        let items = vec![sample_integration("openai", "OpenAI")];
        data.entries
            .lock()
            .unwrap()
            .insert(Some("/repo".to_owned()), items.clone());
        assert!(handle.ready());
        assert_eq!(handle.list(), items);
    }
}
