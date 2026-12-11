//! 1:1 port of `packages/app/src/settings/workspaces/queries.ts`.

use crate::runtime::server::client::ServerConnectionStatus;
use crate::runtime::server::global_sync::utils::{
    CurrentProject, ProjectInfoInput, normalize_project_info,
};
use crate::runtime::server::registry::ServerConnectionAny;
use crate::runtime::server::scope::ServerScope;
use crate::runtime::server::types::{Project, WorktreeDirectory};
use crate::workspaces::inventory::worktree_inventory_view_key;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub const WORKSPACE_QUERY_STALE_TIME_MS: u64 = 30_000;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type ProjectsListFn = Arc<dyn Fn() -> BoxFuture<Result<Vec<CurrentProject>, String>> + Send + Sync>;
pub type WorktreesListFn =
    Arc<dyn Fn(&str) -> BoxFuture<Option<Vec<WorktreeDirectory>>> + Send + Sync>;
pub type WorktreesRefreshFn = Arc<dyn Fn(&str) -> BoxFuture<()> + Send + Sync>;
pub type ConnectionStatusFn = Arc<dyn Fn() -> ServerConnectionStatus + Send + Sync>;
pub type OptionalServerAccessorFn = Arc<dyn Fn() -> Option<ServerConnectionAny> + Send + Sync>;
pub type OptionalProjectIdAccessorFn = Arc<dyn Fn() -> Option<String> + Send + Sync>;
pub type ContextResolverFn =
    Arc<dyn Fn(&ServerConnectionAny) -> Option<WorkspaceInventoryContext> + Send + Sync>;
pub type ClockFn = Arc<dyn Fn() -> u64 + Send + Sync>;

pub type WorkspaceProjectsQueryKey = (String, &'static str);
pub type WorkspaceInventoryQueryKey = (String, &'static str, Option<String>);

fn system_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Query key for `workspaceProjectsQuery`.
pub fn workspace_projects_query_key(scope: &ServerScope) -> WorkspaceProjectsQueryKey {
    (
        scope.as_str().to_owned(),
        "settings-workspace-project-metadata",
    )
}

/// Minimal `ServerCtx` surface required by workspace inventory queries and prefetch.
#[derive(Clone)]
pub struct WorkspaceInventoryContext {
    pub scope: ServerScope,
    pub connection_status: ConnectionStatusFn,
    pub list_projects: ProjectsListFn,
    pub list_worktrees: WorktreesListFn,
    pub refresh_worktrees: WorktreesRefreshFn,
}

/// Descriptor mirroring `workspaceProjectsQuery(sdk)`.
#[derive(Clone)]
pub struct WorkspaceProjectsQuery {
    pub query_key: WorkspaceProjectsQueryKey,
    pub stale_time_ms: u64,
    list_projects: ProjectsListFn,
}

impl WorkspaceProjectsQuery {
    pub fn new(scope: &ServerScope, list_projects: ProjectsListFn) -> Self {
        Self {
            query_key: workspace_projects_query_key(scope),
            stale_time_ms: WORKSPACE_QUERY_STALE_TIME_MS,
            list_projects,
        }
    }

    pub async fn fetch(&self) -> Result<Vec<CurrentProject>, String> {
        (self.list_projects)().await
    }
}

#[derive(Clone)]
struct CachedEntry<T> {
    data: T,
    fetched_at: u64,
}

/// Minimal TanStack-style query cache supporting `fetchQuery` and `prefetchQuery` with `staleTime`.
#[derive(Clone)]
pub struct WorkspaceQueryClient {
    projects: Arc<Mutex<HashMap<WorkspaceProjectsQueryKey, CachedEntry<Vec<CurrentProject>>>>>,
    inventories: Arc<Mutex<HashMap<WorkspaceInventoryQueryKey, CachedEntry<Vec<Project>>>>>,
    now: ClockFn,
}

impl Default for WorkspaceQueryClient {
    fn default() -> Self {
        Self::new(None)
    }
}

impl WorkspaceQueryClient {
    pub fn new(now: Option<ClockFn>) -> Self {
        Self {
            projects: Arc::new(Mutex::new(HashMap::new())),
            inventories: Arc::new(Mutex::new(HashMap::new())),
            now: now.unwrap_or_else(|| Arc::new(system_now_ms)),
        }
    }

    pub fn cached_projects(
        &self,
        key: &WorkspaceProjectsQueryKey,
    ) -> Option<Vec<CurrentProject>> {
        self.projects
            .lock()
            .unwrap()
            .get(key)
            .map(|entry| entry.data.clone())
    }

    pub fn cached_inventory(&self, key: &WorkspaceInventoryQueryKey) -> Option<Vec<Project>> {
        self.inventories
            .lock()
            .unwrap()
            .get(key)
            .map(|entry| entry.data.clone())
    }

    pub async fn fetch_projects(
        &self,
        query: &WorkspaceProjectsQuery,
    ) -> Result<Vec<CurrentProject>, String> {
        let now = (self.now)();
        if let Some(cached) = self.projects.lock().unwrap().get(&query.query_key)
            && now.saturating_sub(cached.fetched_at) < query.stale_time_ms
        {
            return Ok(cached.data.clone());
        }

        let data = query.fetch().await?;
        self.projects.lock().unwrap().insert(
            query.query_key.clone(),
            CachedEntry {
                data: data.clone(),
                fetched_at: (self.now)(),
            },
        );
        Ok(data)
    }

    pub async fn prefetch_projects(&self, query: &WorkspaceProjectsQuery) {
        let _ = self.fetch_projects(query).await;
    }

    pub async fn fetch_inventory(
        &self,
        query: &WorkspaceInventoryQuery,
    ) -> Result<Vec<Project>, String> {
        let now = (self.now)();
        if let Some(cached) = self.inventories.lock().unwrap().get(&query.query_key)
            && now.saturating_sub(cached.fetched_at) < query.stale_time_ms
        {
            return Ok(cached.data.clone());
        }

        let data = query.fetch().await?;
        self.inventories.lock().unwrap().insert(
            query.query_key.clone(),
            CachedEntry {
                data: data.clone(),
                fetched_at: (self.now)(),
            },
        );
        Ok(data)
    }

    pub async fn prefetch_inventory(&self, query: &WorkspaceInventoryQuery) {
        let _ = self.fetch_inventory(query).await;
    }
}

/// Query descriptor returned by [`workspace_inventory_query`].
#[derive(Clone)]
pub struct WorkspaceInventoryQuery {
    pub query_key: WorkspaceInventoryQueryKey,
    pub stale_time_ms: u64,
    context: WorkspaceInventoryContext,
    client: Arc<WorkspaceQueryClient>,
    project_id: Option<String>,
    should_refresh: bool,
}

impl WorkspaceInventoryQuery {
    pub fn should_refresh(&self) -> bool {
        self.should_refresh
    }

    pub async fn fetch(&self) -> Result<Vec<Project>, String> {
        let projects_query = WorkspaceProjectsQuery::new(
            &self.context.scope,
            Arc::clone(&self.context.list_projects),
        );
        let projects = self.client.fetch_projects(&projects_query).await?;

        let matching: Vec<CurrentProject> = projects
            .into_iter()
            .filter(|project| {
                self.project_id
                    .as_deref()
                    .is_none_or(|id| project.id == id)
            })
            .collect();

        let mut handles = Vec::with_capacity(matching.len());
        for project in matching {
            let list_worktrees = Arc::clone(&self.context.list_worktrees);
            let refresh_worktrees = Arc::clone(&self.context.refresh_worktrees);
            let should_refresh = self.should_refresh;
            handles.push(tokio::spawn(async move {
                let worktrees = match (list_worktrees)(&project.id).await {
                    Some(items) => items,
                    None => {
                        let mut fallback = Vec::with_capacity(1 + project.sandboxes.len());
                        fallback.push(WorktreeDirectory {
                            directory: project.canonical.clone(),
                            branch: None,
                        });
                        for directory in &project.sandboxes {
                            fallback.push(WorktreeDirectory {
                                directory: directory.clone(),
                                branch: None,
                            });
                        }
                        fallback
                    }
                };

                if should_refresh {
                    let fut = (refresh_worktrees)(&project.id);
                    tokio::spawn(fut);
                }

                let mut normalized = normalize_project_info(ProjectInfoInput::Current(project));
                normalized.worktrees = worktrees;
                normalized
            }));
        }

        let mut out = Vec::with_capacity(handles.len());
        for handle in handles {
            let item = handle
                .await
                .map_err(|err| format!("Workspace inventory task failed: {err}"))?;
            out.push(item);
        }
        Ok(out)
    }
}

/// Builds the workspace inventory query matching `workspaceInventoryQuery`.
///
/// Defaults `should_refresh` to `project_id.is_some()`.
pub fn workspace_inventory_query(
    context: WorkspaceInventoryContext,
    client: Arc<WorkspaceQueryClient>,
    project_id: Option<String>,
    should_refresh: Option<bool>,
) -> WorkspaceInventoryQuery {
    let query_key = worktree_inventory_view_key(&context.scope, project_id.as_deref());
    let should_refresh = should_refresh.unwrap_or(project_id.is_some());
    WorkspaceInventoryQuery {
        query_key,
        stale_time_ms: WORKSPACE_QUERY_STALE_TIME_MS,
        context,
        client,
        project_id,
        should_refresh,
    }
}

/// Prefetch handle returned by [`use_workspaces_prefetch`].
#[derive(Clone)]
pub struct WorkspacesPrefetch {
    server: OptionalServerAccessorFn,
    project_id: Option<OptionalProjectIdAccessorFn>,
    resolve_context: ContextResolverFn,
    client: Arc<WorkspaceQueryClient>,
}

impl WorkspacesPrefetch {
    /// Warms either one project's inventory (without triggering discovery refresh)
    /// or server-level project metadata without booting every project's Location.
    pub async fn run(&self) {
        let Some(conn) = (self.server)() else {
            return;
        };
        let Some(current) = (self.resolve_context)(&conn) else {
            return;
        };
        if (current.connection_status)() != ServerConnectionStatus::Connected {
            return;
        }

        let project = self
            .project_id
            .as_ref()
            .and_then(|accessor| accessor())
            .filter(|id| !id.is_empty());

        if let Some(project_id) = project {
            let query = workspace_inventory_query(
                current,
                Arc::clone(&self.client),
                Some(project_id),
                Some(false),
            );
            self.client.prefetch_inventory(&query).await;
            return;
        }

        // Server-level hover warms metadata without booting every project's Location.
        let projects_query =
            WorkspaceProjectsQuery::new(&current.scope, Arc::clone(&current.list_projects));
        self.client.prefetch_projects(&projects_query).await;
    }
}

pub fn use_workspaces_prefetch(
    server: OptionalServerAccessorFn,
    project_id: Option<OptionalProjectIdAccessorFn>,
    resolve_context: ContextResolverFn,
    client: Arc<WorkspaceQueryClient>,
) -> WorkspacesPrefetch {
    WorkspacesPrefetch {
        server,
        project_id,
        resolve_context,
        client,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase};
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

    fn sample_projects() -> Vec<CurrentProject> {
        vec![
            CurrentProject {
                id: "proj_a".to_owned(),
                canonical: "/repo-a".to_owned(),
                sandboxes: vec!["/repo-a-wt".to_owned()],
                ..Default::default()
            },
            CurrentProject {
                id: "proj_b".to_owned(),
                canonical: "/repo-b".to_owned(),
                sandboxes: vec![],
                ..Default::default()
            },
        ]
    }

    fn test_conn() -> ServerConnectionAny {
        ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_owned(),
            http: ServerHttpBase {
                url: "http://localhost:4096".to_owned(),
                password: None,
            },
            display_name: None,
            label: None,
        })
    }

    #[tokio::test]
    async fn inventory_query_filters_falls_back_on_missing_worktrees_and_refreshes_by_default() {
        let project_calls = Arc::new(AtomicUsize::new(0));
        let worktree_calls = Arc::new(Mutex::new(Vec::<String>::new()));
        let refresh_calls = Arc::new(Mutex::new(Vec::<String>::new()));

        let project_calls_cb = Arc::clone(&project_calls);
        let worktree_calls_cb = Arc::clone(&worktree_calls);
        let refresh_calls_cb = Arc::clone(&refresh_calls);

        let ctx = WorkspaceInventoryContext {
            scope: ServerScope::local(),
            connection_status: Arc::new(|| ServerConnectionStatus::Connected),
            list_projects: Arc::new(move || {
                project_calls_cb.fetch_add(1, Ordering::SeqCst);
                Box::pin(async { Ok(sample_projects()) })
            }),
            list_worktrees: Arc::new(move |id| {
                worktree_calls_cb.lock().unwrap().push(id.to_owned());
                let id_owned = id.to_owned();
                Box::pin(async move {
                    if id_owned == "proj_a" {
                        None
                    } else {
                        Some(vec![WorktreeDirectory {
                            directory: "/repo-b".to_owned(),
                            branch: Some("main".to_owned()),
                        }])
                    }
                })
            }),
            refresh_worktrees: Arc::new(move |id| {
                refresh_calls_cb.lock().unwrap().push(id.to_owned());
                Box::pin(async {})
            }),
        };

        let now = Arc::new(AtomicU64::new(1_000));
        let now_cb = Arc::clone(&now);
        let client = Arc::new(WorkspaceQueryClient::new(Some(Arc::new(move || {
            now_cb.load(Ordering::SeqCst)
        }))));

        // Server-wide inventory defaults shouldRefresh = false.
        let all_query = workspace_inventory_query(ctx.clone(), Arc::clone(&client), None, None);
        assert!(!all_query.should_refresh());
        assert_eq!(
            all_query.query_key,
            ("local".to_owned(), "settings-workspace-inventory", None)
        );
        let all = client.fetch_inventory(&all_query).await.unwrap();
        assert_eq!(all.len(), 2);
        // proj_a fell back to [canonical, ...sandboxes]
        assert_eq!(
            all[0].worktrees,
            vec![
                WorktreeDirectory {
                    directory: "/repo-a".to_owned(),
                    branch: None,
                },
                WorktreeDirectory {
                    directory: "/repo-a-wt".to_owned(),
                    branch: None,
                },
            ]
        );
        // proj_b kept its live worktree inventory
        assert_eq!(
            all[1].worktrees,
            vec![WorktreeDirectory {
                directory: "/repo-b".to_owned(),
                branch: Some("main".to_owned()),
            }]
        );
        assert!(refresh_calls.lock().unwrap().is_empty());
        assert_eq!(project_calls.load(Ordering::SeqCst), 1);

        // Single-project inventory defaults shouldRefresh = true and reuses cached project metadata within staleTime.
        let single_query = workspace_inventory_query(
            ctx,
            Arc::clone(&client),
            Some("proj_b".to_owned()),
            None,
        );
        assert!(single_query.should_refresh());
        let single = client.fetch_inventory(&single_query).await.unwrap();
        assert_eq!(single.len(), 1);
        assert_eq!(single[0].id, "proj_b");
        assert_eq!(project_calls.load(Ordering::SeqCst), 1);
        assert_eq!(*refresh_calls.lock().unwrap(), vec!["proj_b"]);
    }

    #[tokio::test]
    async fn prefetch_skips_when_disconnected_and_warms_metadata_or_single_project() {
        let status = Arc::new(Mutex::new(ServerConnectionStatus::Disconnected));
        let project_calls = Arc::new(AtomicUsize::new(0));
        let worktree_calls = Arc::new(Mutex::new(Vec::<String>::new()));
        let refresh_calls = Arc::new(Mutex::new(Vec::<String>::new()));

        let status_cb = Arc::clone(&status);
        let project_calls_cb = Arc::clone(&project_calls);
        let worktree_calls_cb = Arc::clone(&worktree_calls);
        let refresh_calls_cb = Arc::clone(&refresh_calls);

        let ctx = WorkspaceInventoryContext {
            scope: ServerScope::local(),
            connection_status: Arc::new(move || *status_cb.lock().unwrap()),
            list_projects: Arc::new(move || {
                project_calls_cb.fetch_add(1, Ordering::SeqCst);
                Box::pin(async { Ok(sample_projects()) })
            }),
            list_worktrees: Arc::new(move |id| {
                worktree_calls_cb.lock().unwrap().push(id.to_owned());
                Box::pin(async { None })
            }),
            refresh_worktrees: Arc::new(move |id| {
                refresh_calls_cb.lock().unwrap().push(id.to_owned());
                Box::pin(async {})
            }),
        };

        let client = Arc::new(WorkspaceQueryClient::default());
        let ctx_for_resolver = ctx.clone();

        // Server-level hover while disconnected does nothing.
        let server_prefetch = use_workspaces_prefetch(
            Arc::new(|| Some(test_conn())),
            None,
            Arc::new(move |_| Some(ctx_for_resolver.clone())),
            Arc::clone(&client),
        );
        server_prefetch.run().await;
        assert_eq!(project_calls.load(Ordering::SeqCst), 0);

        // Connected server-level hover warms project metadata only (no worktree calls).
        *status.lock().unwrap() = ServerConnectionStatus::Connected;
        server_prefetch.run().await;
        assert_eq!(project_calls.load(Ordering::SeqCst), 1);
        assert!(worktree_calls.lock().unwrap().is_empty());
        assert!(refresh_calls.lock().unwrap().is_empty());

        // Project-level hover prefetches that project's inventory with shouldRefresh = false.
        let project_prefetch = use_workspaces_prefetch(
            Arc::new(|| Some(test_conn())),
            Some(Arc::new(|| Some("proj_a".to_owned()))),
            Arc::new(move |_| Some(ctx.clone())),
            Arc::clone(&client),
        );
        project_prefetch.run().await;
        assert_eq!(*worktree_calls.lock().unwrap(), vec!["proj_a"]);
        assert!(refresh_calls.lock().unwrap().is_empty());
        assert!(
            client
                .cached_inventory(&(
                    "local".to_owned(),
                    "settings-workspace-inventory",
                    Some("proj_a".to_owned()),
                ))
                .is_some()
        );
    }
}
