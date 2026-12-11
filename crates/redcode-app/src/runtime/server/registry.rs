//! 1:1 port of `packages/app/src/runtime/server/registry.tsx`.

use crate::runtime::server::persistence::{
    ProjectEntry, ServerHttp, ServerHttpBase, ServerKey, ServerState,
};
use crate::runtime::server::scope::ServerScope;
use crate::workspaces::path_key::path_key;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};

pub type ServerConnectionKey = ServerKey;

/// Retain closed paths until reopened so settings can exclude them from the server inventory.
/// The Home page independently limits the visible recently closed entries.
pub const RECENTLY_CLOSED_DISPLAY_LIMIT: usize = 5;

pub type ScopeAccessorFn = Arc<dyn Fn() -> ServerScope + Send + Sync>;

pub fn normalize_server_url(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    let with_protocol = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("http://{trimmed}")
    };
    Some(with_protocol.trim_end_matches('/').to_string())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerSidecar {
    pub variant: String,
    pub http: ServerHttpBase,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerExtension {
    pub key: String,
    pub extension: String,
    pub state: String,
    pub connecting: bool,
    pub authentication_required: bool,
    pub managed: bool,
    pub http: ServerHttpBase,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ServerConnectionAny {
    Http(ServerHttp),
    Sidecar(ServerSidecar),
    Extension(ServerExtension),
}

impl ServerConnectionAny {
    pub fn http(&self) -> &ServerHttpBase {
        match self {
            Self::Http(s) => &s.http,
            Self::Sidecar(s) => &s.http,
            Self::Extension(s) => &s.http,
        }
    }

    pub fn display_name(&self) -> Option<&str> {
        match self {
            Self::Http(s) => s.display_name.as_deref(),
            Self::Sidecar(s) => s.display_name.as_deref(),
            Self::Extension(s) => s.display_name.as_deref(),
        }
    }

    pub fn label(&self) -> Option<&str> {
        match self {
            Self::Http(s) => s.label.as_deref(),
            Self::Sidecar(s) => s.label.as_deref(),
            Self::Extension(s) => s.label.as_deref(),
        }
    }
}

pub fn server_name(conn: Option<&ServerConnectionAny>, ignore_display_name: bool) -> String {
    let Some(conn) = conn else {
        return String::new();
    };
    if !ignore_display_name
        && let Some(name) = conn.display_name()
        && !name.is_empty()
    {
        return name.to_string();
    }
    let url = conn.http().url.as_str();
    let without_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    without_scheme.trim_end_matches('/').to_string()
}

fn is_local_host(url: &str) -> bool {
    let without_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let host = without_scheme.split(':').next().unwrap_or("");
    host == "localhost" || host == "127.0.0.1"
}

/// Scoped project list and recently-closed controller backed by a shared `ServerState`.
#[derive(Clone)]
pub struct ServerProjects {
    scope: ScopeAccessorFn,
    store: Arc<Mutex<ServerState>>,
}

impl ServerProjects {
    fn current_scope(&self) -> String {
        (self.scope)().as_str().to_string()
    }

    pub fn list(&self) -> Vec<ProjectEntry> {
        let scope = self.current_scope();
        self.store
            .lock()
            .unwrap()
            .projects
            .get(&scope)
            .cloned()
            .unwrap_or_default()
    }

    pub fn closed(&self) -> Vec<String> {
        let scope = self.current_scope();
        self.store
            .lock()
            .unwrap()
            .recently_closed
            .get(&scope)
            .cloned()
            .unwrap_or_default()
    }

    pub fn recently_closed(&self) -> Vec<String> {
        self.closed()
    }

    pub fn remove(&self, directory: &str) {
        let scope = self.current_scope();
        let mut store = self.store.lock().unwrap();
        let next = store
            .projects
            .get(&scope)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|project| project.worktree != directory)
            .collect();
        store.projects.insert(scope, next);
    }

    pub fn open(&self, directory: &str) {
        let scope = self.current_scope();
        let key = path_key(directory);
        let mut store = self.store.lock().unwrap();

        let closed = store
            .recently_closed
            .get(&scope)
            .cloned()
            .unwrap_or_default();
        if closed.iter().any(|worktree| path_key(worktree) == key) {
            let filtered = closed
                .into_iter()
                .filter(|worktree| path_key(worktree) != key)
                .collect();
            store.recently_closed.insert(scope.clone(), filtered);
        }

        let mut current = store.projects.get(&scope).cloned().unwrap_or_default();
        if current.iter().any(|project| project.worktree == directory) {
            return;
        }
        current.insert(
            0,
            ProjectEntry {
                worktree: directory.to_string(),
                expanded: true,
            },
        );
        store.projects.insert(scope, current);
    }

    /// User-initiated close: removes the project and records it in recently closed.
    /// Internal, non-user removals (e.g. sandbox/worktree normalization) should use `remove()`.
    pub fn close(&self, directory: &str) {
        let scope = self.current_scope();
        let key = path_key(directory);
        let mut store = self.store.lock().unwrap();

        let next_projects = store
            .projects
            .get(&scope)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|project| project.worktree != directory)
            .collect();
        store.projects.insert(scope.clone(), next_projects);

        let mut closed = vec![directory.to_string()];
        if let Some(existing) = store.recently_closed.get(&scope) {
            for worktree in existing {
                if path_key(worktree) != key {
                    closed.push(worktree.clone());
                }
            }
        }
        store.recently_closed.insert(scope, closed);
    }

    pub fn expand(&self, directory: &str) {
        let scope = self.current_scope();
        let mut store = self.store.lock().unwrap();
        if let Some(list) = store.projects.get_mut(&scope)
            && let Some(project) = list.iter_mut().find(|p| p.worktree == directory)
        {
            project.expanded = true;
        }
    }

    pub fn collapse(&self, directory: &str) {
        let scope = self.current_scope();
        let mut store = self.store.lock().unwrap();
        if let Some(list) = store.projects.get_mut(&scope)
            && let Some(project) = list.iter_mut().find(|p| p.worktree == directory)
        {
            project.expanded = false;
        }
    }

    pub fn move_project(&self, directory: &str, to_index: usize) {
        let scope = self.current_scope();
        let mut store = self.store.lock().unwrap();
        let Some(list) = store.projects.get_mut(&scope) else {
            return;
        };
        let Some(from_index) = list.iter().position(|p| p.worktree == directory) else {
            return;
        };
        if from_index == to_index {
            return;
        }
        let item = list.remove(from_index);
        let target = to_index.min(list.len());
        list.insert(target, item);
    }

    pub fn last(&self) -> Option<String> {
        let scope = self.current_scope();
        self.store.lock().unwrap().last_project.get(&scope).cloned()
    }

    pub fn touch(&self, directory: &str) {
        let scope = self.current_scope();
        self.store
            .lock()
            .unwrap()
            .last_project
            .insert(scope, directory.to_string());
    }
}

pub fn create_server_projects(
    scope: ScopeAccessorFn,
    store: Arc<Mutex<ServerState>>,
) -> ServerProjects {
    ServerProjects { scope, store }
}

/// Merges provided (props) server connections with persisted HTTP connections,
/// preserving insertion order and letting omitted persisted fields fall back to provided fields.
pub fn resolve_server_list(
    props: Option<&[ServerConnectionAny]>,
    stored: &[ServerHttp],
) -> Vec<ServerConnectionAny> {
    let mut order: Vec<ServerConnectionAny> = Vec::new();
    let mut index_by_key: HashMap<ServerKey, usize> = HashMap::new();

    if let Some(provided) = props {
        for conn in provided {
            let key = ServerConnection::key(conn);
            if let Some(&idx) = index_by_key.get(&key) {
                order[idx] = conn.clone();
            } else {
                index_by_key.insert(key, order.len());
                order.push(conn.clone());
            }
        }
    }

    for conn in stored {
        let key = ServerConnection::key_http(conn);
        if let Some(&idx) = index_by_key.get(&key) {
            let existing = &order[idx];
            let merged_http = ServerHttpBase {
                url: conn.http.url.clone(),
                password: conn
                    .http
                    .password
                    .clone()
                    .or_else(|| existing.http().password.clone()),
            };
            let merged = ServerConnectionAny::Http(ServerHttp {
                kind: conn.kind.clone(),
                http: merged_http,
                display_name: conn
                    .display_name
                    .clone()
                    .or_else(|| existing.display_name().map(str::to_string)),
                label: conn
                    .label
                    .clone()
                    .or_else(|| existing.label().map(str::to_string)),
            });
            order[idx] = merged;
        } else {
            index_by_key.insert(key, order.len());
            order.push(ServerConnectionAny::Http(conn.clone()));
        }
    }

    order
}

pub fn can_remove_server(
    key: &ServerConnectionKey,
    provided: Option<&[ServerConnectionAny]>,
    stored: &[ServerHttp],
) -> bool {
    if let Some(provided) = provided
        && provided
            .iter()
            .any(|server| &ServerConnection::key(server) == key)
    {
        return false;
    }
    stored.iter().any(|server| server.http.url == key.as_str())
}

pub struct ServerConnection;

impl ServerConnection {
    pub fn key(conn: &ServerConnectionAny) -> ServerKey {
        match conn {
            ServerConnectionAny::Http(s) => ServerKey::make(s.http.url.clone()),
            ServerConnectionAny::Sidecar(_) => ServerKey::make("sidecar"),
            ServerConnectionAny::Extension(s) => ServerKey::make(s.key.clone()),
        }
    }

    pub fn key_http(conn: &ServerHttp) -> ServerKey {
        ServerKey::make(conn.http.url.clone())
    }

    pub fn builtin(conn: &ServerConnectionAny) -> bool {
        matches!(conn, ServerConnectionAny::Sidecar(s) if s.variant == "base")
    }

    /// Starts sign-in for a server that asks for it; returns `false` when it does not.
    pub async fn authenticate<F, Fut, C>(
        conn: &ServerConnectionAny,
        connect: Option<F>,
        on_connected: Option<C>,
    ) -> bool
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = bool>,
        C: FnOnce(),
    {
        let ServerConnectionAny::Extension(ext) = conn else {
            return false;
        };
        if !ext.authentication_required {
            return false;
        }
        let Some(connect_fn) = connect else {
            return false;
        };
        if connect_fn().await
            && let Some(cb) = on_connected
        {
            cb();
        }
        true
    }

    pub fn local(conn: Option<&ServerConnectionAny>) -> bool {
        let Some(conn) = conn else {
            return false;
        };
        Self::builtin(conn)
            || matches!(conn, ServerConnectionAny::Http(s) if is_local_host(&s.http.url))
    }
}

#[derive(Clone, Debug, Default)]
pub struct ServersRegistryOptions {
    pub canonical_local_server: Option<ServerConnectionKey>,
    pub servers: Vec<ServerConnectionAny>,
    pub initial_state: ServerState,
    pub hydrated: bool,
}

/// Headless state controller matching `ServersProvider` / `useServers`.
pub struct ServersRegistry {
    canonical_local_server: Option<ServerConnectionKey>,
    provided: Vec<ServerConnectionAny>,
    store: Arc<Mutex<ServerState>>,
    hydrated: bool,
    project_stores: Mutex<HashMap<ServerConnectionKey, ServerProjects>>,
}

impl ServersRegistry {
    pub fn list(&self) -> Vec<ServerConnectionAny> {
        let stored = self.store.lock().unwrap().list.clone();
        resolve_server_list(Some(&self.provided), &stored)
    }

    pub fn visible(&self) -> Vec<ServerConnectionAny> {
        let all = self.list();
        let store = self.store.lock().unwrap();
        all.into_iter()
            .filter(|conn| {
                let key = ServerConnection::key(conn);
                !store.hidden.get(key.as_str()).copied().unwrap_or(false)
            })
            .collect()
    }

    pub fn hydrated(&self) -> bool {
        self.hydrated
    }

    pub fn set_hydrated(&mut self, value: bool) {
        self.hydrated = value;
    }

    pub fn is_hidden(&self, key: &ServerConnectionKey) -> bool {
        self.store
            .lock()
            .unwrap()
            .hidden
            .get(key.as_str())
            .copied()
            .unwrap_or(false)
    }

    pub fn set_hidden(&self, key: &ServerConnectionKey, hidden: bool) {
        self.store
            .lock()
            .unwrap()
            .hidden
            .insert(key.as_str().to_string(), hidden);
    }

    pub fn add(&self, mut input: ServerHttp) -> Option<ServerHttp> {
        let normalized = normalize_server_url(&input.http.url)?;
        input.http.url = normalized.clone();

        let mut store = self.store.lock().unwrap();
        if let Some(existing) = store.list.iter_mut().find(|x| x.http.url == normalized) {
            *existing = input.clone();
        } else {
            store.list.push(input.clone());
        }
        Some(input)
    }

    pub fn remove(&self, key: &ServerConnectionKey) {
        let mut store = self.store.lock().unwrap();
        store.list.retain(|x| x.http.url != key.as_str());
    }

    pub fn can_remove(&self, key: &ServerConnectionKey) -> bool {
        let stored = self.store.lock().unwrap().list.clone();
        can_remove_server(key, Some(&self.provided), &stored)
    }

    pub fn scope(&self, key: &ServerConnectionKey) -> ServerScope {
        ServerScope::from_server_key(key, self.canonical_local_server.as_ref())
            .unwrap_or_else(|_| ServerScope::make(key.as_str()))
    }

    pub fn projects_for_server(&self, key: &ServerConnectionKey) -> ServerProjects {
        let mut cache = self.project_stores.lock().unwrap();
        if let Some(existing) = cache.get(key) {
            return existing.clone();
        }
        let key_owned = key.clone();
        let canonical = self.canonical_local_server.clone();
        let scope_fn: ScopeAccessorFn = Arc::new(move || {
            ServerScope::from_server_key(&key_owned, canonical.as_ref())
                .unwrap_or_else(|_| ServerScope::make(key_owned.as_str()))
        });
        let next = create_server_projects(scope_fn, Arc::clone(&self.store));
        cache.insert(key.clone(), next.clone());
        next
    }

    pub fn state(&self) -> Arc<Mutex<ServerState>> {
        Arc::clone(&self.store)
    }
}

pub fn create_servers_registry(options: ServersRegistryOptions) -> ServersRegistry {
    ServersRegistry {
        canonical_local_server: options.canonical_local_server,
        provided: options.servers,
        store: Arc::new(Mutex::new(options.initial_state)),
        hydrated: options.hydrated,
        project_stores: Mutex::new(HashMap::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::persistence::server_state;
    use serde_json::json;

    #[test]
    fn provided_credentials_survive_persisted_same_url_server_and_without_one_persisted_password_stays()
    {
        let url = "https://server.example.test";

        let stored_without_pw = server_state(&json!({ "list": [{ "url": url }] }), || None).list;
        let props_with_pw = vec![ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_string(),
            http: ServerHttpBase {
                url: url.to_string(),
                password: Some("secret".to_string()),
            },
            display_name: None,
            label: None,
        })];

        let override_list = resolve_server_list(Some(&props_with_pw), &stored_without_pw);
        assert_eq!(override_list, props_with_pw);
        assert_eq!(ServerConnection::key(&override_list[0]).as_str(), url);

        let stored_with_pw =
            server_state(&json!({ "list": [{ "url": url, "password": "saved" }] }), || {
                None
            })
            .list;
        let props_without_pw = vec![ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_string(),
            http: ServerHttpBase {
                url: url.to_string(),
                password: None,
            },
            display_name: None,
            label: None,
        })];

        let kept = resolve_server_list(Some(&props_without_pw), &stored_with_pw);
        assert_eq!(kept.len(), 1);
        assert_eq!(
            kept[0].http(),
            &ServerHttpBase {
                url: url.to_string(),
                password: Some("saved".to_string()),
            }
        );
    }

    #[test]
    fn treats_wsl_sidecars_as_remote_server_connections() {
        let wsl = ServerConnectionAny::Extension(ServerExtension {
            key: "wsl:Debian".to_string(),
            extension: "wsl".to_string(),
            state: "ready".to_string(),
            connecting: false,
            authentication_required: false,
            managed: false,
            http: ServerHttpBase {
                url: "http://127.0.0.1:4097".to_string(),
                password: None,
            },
            display_name: None,
            label: None,
        });
        assert!(!ServerConnection::local(Some(&wsl)));

        let sidecar = ServerConnectionAny::Sidecar(ServerSidecar {
            variant: "base".to_string(),
            http: ServerHttpBase {
                url: "http://127.0.0.1:4096".to_string(),
                password: None,
            },
            display_name: None,
            label: None,
        });
        assert!(ServerConnection::local(Some(&sidecar)));

        let localhost = ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_string(),
            http: ServerHttpBase {
                url: "http://localhost:4096".to_string(),
                password: None,
            },
            display_name: None,
            label: None,
        });
        assert!(ServerConnection::local(Some(&localhost)));

        let remote = ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_string(),
            http: ServerHttpBase {
                url: "https://server.example.test".to_string(),
                password: None,
            },
            display_name: None,
            label: None,
        });
        assert!(!ServerConnection::local(Some(&remote)));
    }

    #[test]
    fn keeps_exact_persisted_server_identities_and_prevents_removing_provided_servers() {
        let stored = server_state(
            &json!({
                "list": [
                    "http://localhost:4096",
                    "http://localhost:4096/",
                    "http://127.0.0.1:4096"
                ]
            }),
            || None,
        )
        .list;

        let keys: Vec<String> = resolve_server_list(None, &stored)
            .iter()
            .map(|server| ServerConnection::key(server).to_string())
            .collect();
        assert_eq!(
            keys,
            vec![
                "http://localhost:4096",
                "http://localhost:4096/",
                "http://127.0.0.1:4096",
            ]
        );

        let key = ServerKey::make("http://localhost:4096");
        assert!(can_remove_server(&key, None, &stored));

        let provided = vec![ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_string(),
            http: ServerHttpBase {
                url: key.to_string(),
                password: None,
            },
            display_name: None,
            label: None,
        })];
        assert!(!can_remove_server(&key, Some(&provided), &stored));
    }

    #[test]
    fn project_actions_update_schema_derived_state_and_follow_dynamic_server_scopes() {
        let store = Arc::new(Mutex::new(server_state(&json!({}), || None)));
        let server_key = ServerKey::make("https://remote.example");
        let canonical_local: Arc<Mutex<Option<ServerKey>>> = Arc::new(Mutex::new(None));

        let server_for_scope = server_key.clone();
        let canonical_for_scope = Arc::clone(&canonical_local);
        let projects = create_server_projects(
            Arc::new(move || {
                let canonical = canonical_for_scope.lock().unwrap().clone();
                ServerScope::from_server_key(&server_for_scope, canonical.as_ref()).unwrap()
            }),
            Arc::clone(&store),
        );

        projects.open("/remote");
        projects.collapse("/remote");
        projects.touch("/remote");
        assert_eq!(
            projects.list(),
            vec![ProjectEntry {
                worktree: "/remote".to_string(),
                expanded: false,
            }]
        );
        assert_eq!(projects.last().as_deref(), Some("/remote"));

        *canonical_local.lock().unwrap() = Some(server_key.clone());
        assert!(projects.list().is_empty());

        projects.open("/local");
        projects.close("/local");
        assert_eq!(projects.recently_closed(), vec!["/local".to_string()]);

        projects.open("/local");
        assert!(projects.recently_closed().is_empty());

        let locked = store.lock().unwrap();
        assert_eq!(
            locked.projects.get("local"),
            Some(&vec![ProjectEntry {
                worktree: "/local".to_string(),
                expanded: true,
            }])
        );
        assert_eq!(
            locked.projects.get(server_key.as_str()),
            Some(&vec![ProjectEntry {
                worktree: "/remote".to_string(),
                expanded: false,
            }])
        );
    }

    #[tokio::test]
    async fn registry_manages_add_remove_hidden_and_authenticate() {
        let registry = create_servers_registry(ServersRegistryOptions::default());
        let added = registry
            .add(ServerHttp {
                kind: "http".to_string(),
                http: ServerHttpBase {
                    url: "example.com/".to_string(),
                    password: None,
                },
                display_name: None,
                label: None,
            })
            .unwrap();
        assert_eq!(added.http.url, "http://example.com");

        let key = ServerKey::make("http://example.com");
        assert!(registry.can_remove(&key));
        assert_eq!(registry.visible().len(), 1);
        registry.set_hidden(&key, true);
        assert!(registry.is_hidden(&key));
        assert!(registry.visible().is_empty());
        registry.remove(&key);
        assert!(registry.list().is_empty());

        let ext = ServerConnectionAny::Extension(ServerExtension {
            key: "ssh:prod".to_string(),
            extension: "ssh".to_string(),
            state: "stopped".to_string(),
            connecting: false,
            authentication_required: true,
            managed: true,
            http: ServerHttpBase {
                url: "http://127.0.0.1:4100".to_string(),
                password: None,
            },
            display_name: None,
            label: None,
        });
        let connected = Arc::new(Mutex::new(false));
        let connected_ref = Arc::clone(&connected);
        let started = ServerConnection::authenticate(
            &ext,
            Some(|| async { true }),
            Some(move || *connected_ref.lock().unwrap() = true),
        )
        .await;
        assert!(started);
        assert!(*connected.lock().unwrap());
    }
}
