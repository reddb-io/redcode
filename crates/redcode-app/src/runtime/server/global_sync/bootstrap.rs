//! 1:1 port of `packages/app/src/runtime/server/global-sync/bootstrap.ts`.

use crate::runtime::server::global_sync::types::{State, SyncStatus};
use crate::runtime::server::global_sync::utils::{
    ProjectInfoInput, cmp, normalize_project_info,
};
use crate::runtime::server::scope::ServerScope;
use crate::runtime::server::types::{
    LspStatus, Path, Project, ProviderAuthResponse, WorktreeDirectory,
};
use crate::util::path::get_filename;
use crate::util::retry::{RetryError, is_transient_error};
use crate::workspaces::inventory::{with_worktree_inventory, worktree_inventory_key};
use std::collections::HashMap;
use std::future::Future;
use std::time::Duration;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GlobalStore {
    pub path: Path,
    pub project: Vec<Project>,
    pub provider_auth: ProviderAuthResponse,
    pub reload: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BootstrapLocationProject {
    pub id: String,
    pub directory: String,
    pub canonical: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BootstrapLocationOutput {
    pub directory: String,
    pub project: BootstrapLocationProject,
}

pub trait BootstrapLspApi: Send + Sync {
    fn status(
        &self,
        directory: &str,
    ) -> impl Future<Output = Result<Vec<LspStatus>, RetryError>> + Send;
}

pub trait BootstrapProjectApi: Send + Sync {
    fn list(&self) -> impl Future<Output = Result<Vec<ProjectInfoInput>, RetryError>> + Send;
}

pub trait BootstrapLocationApi: Send + Sync {
    fn get(
        &self,
        directory: Option<&str>,
    ) -> impl Future<Output = Result<BootstrapLocationOutput, RetryError>> + Send;
}

#[derive(Clone, Debug, Default)]
pub struct BootstrapQueryClient {
    worktrees: HashMap<(String, &'static str, String), Vec<WorktreeDirectory>>,
}

impl BootstrapQueryClient {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_worktree_inventory(
        &mut self,
        key: (String, &'static str, String),
        items: Vec<WorktreeDirectory>,
    ) {
        self.worktrees.insert(key, items);
    }

    pub fn get_worktree_inventory(
        &self,
        key: &(String, &'static str, String),
    ) -> Option<&[WorktreeDirectory]> {
        self.worktrees.get(key).map(Vec::as_slice)
    }

    pub fn clear(&mut self) {
        self.worktrees.clear();
    }
}

pub struct LspQuery<'a, A> {
    pub query_key: (String, String, &'static str),
    directory: String,
    api: &'a A,
}

impl<A: BootstrapLspApi> LspQuery<'_, A> {
    pub async fn fetch(&self) -> Result<Vec<LspStatus>, RetryError> {
        self.api.status(&self.directory).await
    }
}

pub fn load_lsp_query<'a, A: BootstrapLspApi>(
    scope: &ServerScope,
    directory: &str,
    api: &'a A,
) -> LspQuery<'a, A> {
    LspQuery {
        query_key: (scope.as_str().to_string(), directory.to_string(), "lsp"),
        directory: directory.to_string(),
        api,
    }
}

async fn retry_async<T, F, Fut>(
    mut operation: F,
    attempts: usize,
    delay_ms: u64,
) -> Result<T, RetryError>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, RetryError>>,
{
    let mut last_error: Option<RetryError> = None;
    for attempt in 0..attempts {
        match operation().await {
            Ok(value) => return Ok(value),
            Err(error) => {
                if attempt + 1 == attempts || !is_transient_error(&error) {
                    return Err(error);
                }
                last_error = Some(error);
                let wait_ms = (delay_ms as f64 * 2.0f64.powi(attempt as i32)).min(10_000.0) as u64;
                if wait_ms > 0 {
                    tokio::time::sleep(Duration::from_millis(wait_ms)).await;
                }
            }
        }
    }
    Err(last_error.unwrap_or_else(|| RetryError::new("retry exhausted")))
}

pub struct ProjectsQuery<'a, A> {
    pub query_key: (String, &'static str),
    projects: &'a A,
    retry_delay_ms: u64,
}

impl<A: BootstrapProjectApi> ProjectsQuery<'_, A> {
    pub fn with_retry_delay_ms(mut self, delay_ms: u64) -> Self {
        self.retry_delay_ms = delay_ms;
        self
    }

    pub async fn fetch(&self) -> Result<Vec<Project>, RetryError> {
        retry_async(
            || async {
                let items = self.projects.list().await?;
                let mut normalized: Vec<Project> = items
                    .into_iter()
                    .filter(|project| match project {
                        ProjectInfoInput::Project(p) => !p.id.is_empty(),
                        ProjectInfoInput::Current(p) => !p.id.is_empty(),
                    })
                    .map(normalize_project_info)
                    .filter(|p| !p.worktree.is_empty() && !p.worktree.contains("opencode-test"))
                    .collect();
                normalized.sort_by(|a, b| cmp(&a.id, &b.id).cmp(&0));
                Ok(normalized)
            },
            3,
            self.retry_delay_ms,
        )
        .await
    }
}

/// Metadata only. Worktree inventories load per project when a view shows it (see `workspaces::inventory`).
pub fn load_projects_query<'a, A: BootstrapProjectApi>(
    scope: &ServerScope,
    projects: &'a A,
) -> ProjectsQuery<'a, A> {
    ProjectsQuery {
        query_key: (scope.as_str().to_string(), "project"),
        projects,
        retry_delay_ms: 500,
    }
}

pub struct PathQuery<'a, A> {
    pub query_key: (String, Option<String>, &'static str),
    directory: Option<String>,
    api: &'a A,
}

impl<A: BootstrapLocationApi> PathQuery<'_, A> {
    pub async fn fetch(&self) -> Result<Path, RetryError> {
        let location = self.api.get(self.directory.as_deref()).await?;
        Ok(Path {
            state: String::new(),
            config: String::new(),
            worktree: location.project.directory,
            directory: location.directory,
            home: String::new(),
        })
    }
}

pub fn load_path_query<'a, A: BootstrapLocationApi>(
    scope: &ServerScope,
    directory: Option<&str>,
    api: &'a A,
) -> PathQuery<'a, A> {
    PathQuery {
        query_key: (
            scope.as_str().to_string(),
            directory.map(str::to_string),
            "path",
        ),
        directory: directory.map(str::to_string),
        api,
    }
}

pub async fn bootstrap_global<L, P>(
    location_api: &L,
    project_api: &P,
    scope: &ServerScope,
    store: &mut GlobalStore,
    query_client: &BootstrapQueryClient,
) where
    L: BootstrapLocationApi,
    P: BootstrapProjectApi,
{
    let path_query = load_path_query(scope, None, location_api);
    let projects_query = load_projects_query(scope, project_api);

    let (path_res, projects_res) = tokio::join!(path_query.fetch(), projects_query.fetch());

    if let Ok(path) = path_res {
        store.path = path;
    }

    if let Ok(projects) = projects_res {
        store.project = projects
            .into_iter()
            .map(|project| {
                let key = worktree_inventory_key(scope, &project.id);
                let cached = query_client.get_worktree_inventory(&key);
                with_worktree_inventory(&project, cached)
            })
            .collect();
    }
}

fn project_id_for_directory<'a>(directory: &str, projects: &'a [Project]) -> Option<&'a str> {
    projects
        .iter()
        .find(|project| {
            project.worktree == directory || project.sandboxes.iter().any(|s| s == directory)
        })
        .map(|p| p.id.as_str())
}

pub struct BootstrapDirectoryError {
    pub project: String,
    pub error: RetryError,
}

pub async fn bootstrap_directory<L>(
    directory: &str,
    location_api: &L,
    store: &mut State,
    global_projects: &[Project],
    mut on_error: impl FnMut(BootstrapDirectoryError),
) where
    L: BootstrapLocationApi,
{
    let loading = store.status != SyncStatus::Complete;
    let seeded_project = project_id_for_directory(directory, global_projects).map(str::to_string);

    if let Some(ref project_id) = seeded_project {
        store.project = project_id.clone();
    }

    if loading {
        store.status = SyncStatus::Partial;
    }

    let mut had_error = false;
    if seeded_project.is_none() {
        match retry_async(|| location_api.get(Some(directory)), 3, 500).await {
            Ok(location) => {
                store.project = location.project.id;
            }
            Err(error) => {
                had_error = true;
                let project = get_filename(Some(directory));
                on_error(BootstrapDirectoryError { project, error });
            }
        }
    }

    if loading && !had_error {
        store.status = SyncStatus::Complete;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::global_sync::utils::CurrentProject;
    use crate::runtime::server::types::ProjectTime;
    use std::collections::BTreeMap;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct MockApi {
        projects: Mutex<Vec<ProjectInfoInput>>,
        location_calls: Mutex<Vec<Option<String>>>,
        project_calls: AtomicUsize,
        drop_first_n: AtomicUsize,
    }

    impl MockApi {
        fn new(projects: Vec<ProjectInfoInput>) -> Self {
            Self {
                projects: Mutex::new(projects),
                location_calls: Mutex::new(Vec::new()),
                project_calls: AtomicUsize::new(0),
                drop_first_n: AtomicUsize::new(0),
            }
        }
    }

    impl BootstrapLocationApi for MockApi {
        async fn get(
            &self,
            directory: Option<&str>,
        ) -> Result<BootstrapLocationOutput, RetryError> {
            self.location_calls
                .lock()
                .unwrap()
                .push(directory.map(str::to_string));
            let dir = directory.unwrap_or("/repo");
            Ok(BootstrapLocationOutput {
                directory: dir.to_string(),
                project: BootstrapLocationProject {
                    id: "project".to_string(),
                    directory: "/repo".to_string(),
                    canonical: Some("/repo".to_string()),
                },
            })
        }
    }

    impl BootstrapProjectApi for MockApi {
        async fn list(&self) -> Result<Vec<ProjectInfoInput>, RetryError> {
            self.project_calls.fetch_add(1, Ordering::SeqCst);
            let remaining = self.drop_first_n.load(Ordering::SeqCst);
            if remaining > 0 {
                self.drop_first_n.fetch_sub(1, Ordering::SeqCst);
                return Err(RetryError::new("Transport").with_cause(
                    RetryError::new("socket hang up").with_code("ECONNRESET"),
                ));
            }
            Ok(self.projects.lock().unwrap().clone())
        }
    }

    fn current_project(id: &str, canonical: &str, sandboxes: Vec<&str>) -> ProjectInfoInput {
        ProjectInfoInput::Current(CurrentProject {
            id: id.to_string(),
            canonical: canonical.to_string(),
            name: None,
            vcs: None,
            time: Some(ProjectTime {
                created: 1.0,
                updated: 1.0,
                active: None,
                initialized: None,
            }),
            sandboxes: sandboxes.into_iter().map(str::to_string).collect(),
            extra: BTreeMap::new(),
        })
    }

    #[tokio::test]
    async fn bootstraps_projects_and_preserves_subsequent_updates_and_worktree_inventory() {
        let api = MockApi::new(vec![current_project("project", "/repo", vec![])]);
        let mut store = GlobalStore::default();
        let mut query_client = BootstrapQueryClient::new();

        bootstrap_global(&api, &api, &ServerScope::local(), &mut store, &query_client).await;
        let pairs: Vec<(&str, &str)> = store
            .project
            .iter()
            .map(|p| (p.id.as_str(), p.worktree.as_str()))
            .collect();
        assert_eq!(pairs, vec![("project", "/repo")]);

        store.project[0].name = Some("Renamed".to_string());
        assert_eq!(store.project[0].name.as_deref(), Some("Renamed"));
        store.project.clear();
        assert!(store.project.is_empty());

        bootstrap_global(&api, &api, &ServerScope::local(), &mut store, &query_client).await;
        assert_eq!(store.project.len(), 1);
        assert_eq!(store.project[0].worktree, "/repo");

        // A refetch keeps the inventory a view already loaded for this project.
        let cached = vec![
            WorktreeDirectory {
                directory: "/repo".to_string(),
                branch: None,
            },
            WorktreeDirectory {
                directory: "/repo/feature".to_string(),
                branch: Some("git".to_string()),
            },
        ];
        query_client.set_worktree_inventory(
            worktree_inventory_key(&ServerScope::local(), "project"),
            cached.clone(),
        );
        bootstrap_global(&api, &api, &ServerScope::local(), &mut store, &query_client).await;
        assert_eq!(store.project[0].sandboxes, vec!["/repo/feature"]);
        assert_eq!(store.project[0].worktrees, cached);

        query_client.clear();
    }

    #[tokio::test]
    async fn recovers_project_metadata_after_the_connection_to_the_server_is_dropped() {
        let api = MockApi::new(vec![current_project("project", "/repo", vec![])]);
        api.drop_first_n.store(2, Ordering::SeqCst);

        let result = load_projects_query(&ServerScope::local(), &api)
            .with_retry_delay_ms(0)
            .fetch()
            .await
            .unwrap();

        assert_eq!(api.project_calls.load(Ordering::SeqCst), 3);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].id, "project");
        assert_eq!(result[0].worktree, "/repo");
    }

    #[tokio::test]
    async fn partitions_identical_directories_by_server_scope_and_loads_current_location_metadata() {
        let api = MockApi::new(vec![]);
        let remote = ServerScope::make("https://debian.example");

        assert_eq!(
            load_path_query(&ServerScope::local(), Some("/repo"), &api).query_key,
            ("local".to_string(), Some("/repo".to_string()), "path")
        );
        assert_eq!(
            load_path_query(&remote, Some("/repo"), &api).query_key,
            (
                "https://debian.example".to_string(),
                Some("/repo".to_string()),
                "path"
            )
        );

        let result = load_path_query(&ServerScope::local(), Some("/repo/subpath"), &api)
            .fetch()
            .await
            .unwrap();
        assert_eq!(
            *api.location_calls.lock().unwrap(),
            vec![Some("/repo/subpath".to_string())]
        );
        assert_eq!(result.directory, "/repo/subpath");
        assert_eq!(result.worktree, "/repo");
    }

    #[tokio::test]
    async fn loads_project_metadata_without_enumerating_any_projects_worktrees() {
        let mut list: Vec<ProjectInfoInput> = (0..300)
            .map(|index| {
                current_project(
                    &format!("historical-{index:03}"),
                    &format!("/history/{index}"),
                    vec![],
                )
            })
            .collect();
        list.push(current_project("b", "/b", vec![]));
        list.push(current_project("a", "/a", vec!["/a/legacy"]));
        list.push(current_project("test", "/tmp/opencode-test-1", vec![]));

        let api = MockApi::new(list);
        let result = load_projects_query(&ServerScope::local(), &api)
            .with_retry_delay_ms(0)
            .fetch()
            .await
            .unwrap();

        assert_eq!(api.project_calls.load(Ordering::SeqCst), 1);
        assert_eq!(result.len(), 302);
        assert_eq!(result[0].id, "a");
        assert_eq!(result[0].worktree, "/a");
        assert_eq!(result[0].sandboxes, vec!["/a/legacy"]);
        assert_eq!(result[0].worktrees.len(), 1);
        assert_eq!(result[0].worktrees[0].directory, "/a");
        assert_eq!(result[1].id, "b");
        assert_eq!(result[1].worktree, "/b");
        assert!(result[1].sandboxes.is_empty());
        assert!(!result.iter().any(|p| p.id == "test"));
    }
}
