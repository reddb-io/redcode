//! 1:1 port of `packages/app/src/home/projects/add.ts`.

use crate::runtime::server::runtime::{EnrichedProject, ServerCtx};

pub fn unresolved_project_directories(
    known: &[EnrichedProject],
    directories: &[String],
) -> Vec<String> {
    directories
        .iter()
        .filter(|item| {
            !known.iter().any(|project| {
                project.worktree == **item
                    && project.id.as_deref().is_some_and(|id| !id.is_empty())
            })
        })
        .cloned()
        .collect()
}

pub fn add_projects(context: &ServerCtx, directories: &[String]) -> Option<String> {
    let directory = directories.first().filter(|d| !d.is_empty())?;

    let known = context.projects().list();
    let unresolved = unresolved_project_directories(&known, directories);
    if !unresolved.is_empty()
        && let Ok(handle) = tokio::runtime::Handle::try_current()
    {
        let project_api = context.sync().project();
        handle.spawn(async move {
            project_api.resolve_directories(&unresolved).await;
        });
    }

    for item in directories {
        context.projects().open(item);
    }
    context.projects().touch(directory);

    Some(directory.clone())
}

pub async fn add_projects_async(context: &ServerCtx, directories: &[String]) -> Option<String> {
    let directory = directories.first().filter(|d| !d.is_empty())?;

    let known = context.projects().list();
    let unresolved = unresolved_project_directories(&known, directories);
    if !unresolved.is_empty() {
        context.sync().project().resolve_directories(&unresolved).await;
    }

    for item in directories {
        context.projects().open(item);
    }
    context.projects().touch(directory);

    Some(directory.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::i18n::language::LanguageContext;
    use crate::runtime::platform::platform::PlatformKind;
    use crate::runtime::server::global_sync::bootstrap::{
        BootstrapLocationOutput, BootstrapLocationProject,
    };
    use crate::runtime::server::global_sync::utils::ProjectInfoInput;
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase};
    use crate::runtime::server::registry::{
        ServerConnection, ServerConnectionAny, ServersRegistryOptions, create_servers_registry,
    };
    use crate::runtime::server::runtime::{GlobalRuntime, GlobalRuntimeConfig};
    use crate::runtime::server::sync::{
        BoxFuture, IntegrationInfo, McpServerListItem, OAuthConnectAttempt, ServerSyncApi,
    };
    use crate::runtime::server::types::{LspStatus, Project, WorktreeDirectory};
    use crate::util::retry::RetryError;
    use serde_json::Value;
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct RecordingApi {
        resolved_dirs: Mutex<Vec<String>>,
    }

    impl ServerSyncApi for RecordingApi {
        fn location_get(
            &self,
            directory: Option<&str>,
        ) -> BoxFuture<Result<BootstrapLocationOutput, RetryError>> {
            let dir = directory.unwrap_or_default().to_owned();
            self.resolved_dirs.lock().unwrap().push(dir.clone());
            let id = format!("prj:{}", dir.trim_start_matches('/'));
            Box::pin(async move {
                Ok(BootstrapLocationOutput {
                    directory: dir.clone(),
                    project: BootstrapLocationProject {
                        id,
                        directory: dir,
                        canonical: None,
                    },
                })
            })
        }

        fn lsp_status(&self, _directory: &str) -> BoxFuture<Result<Vec<LspStatus>, RetryError>> {
            Box::pin(async { Ok(Vec::new()) })
        }

        fn project_list(&self) -> BoxFuture<Result<Vec<ProjectInfoInput>, RetryError>> {
            Box::pin(async { Ok(Vec::new()) })
        }

        fn worktree_list(
            &self,
            _project_id: &str,
        ) -> BoxFuture<Result<Vec<WorktreeDirectory>, String>> {
            Box::pin(async { Ok(Vec::new()) })
        }

        fn worktree_refresh(&self, _project_id: &str) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn config_update(&self, _patch: Value) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn mcp_connect(&self, _directory: &str, _server: &str) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn mcp_disconnect(&self, _directory: &str, _server: &str) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn mcp_list(&self, _directory: &str) -> BoxFuture<Result<Vec<McpServerListItem>, String>> {
            Box::pin(async { Ok(Vec::new()) })
        }

        fn integration_get(
            &self,
            _directory: &str,
            _integration_id: &str,
        ) -> BoxFuture<Result<Option<IntegrationInfo>, String>> {
            Box::pin(async { Ok(None) })
        }

        fn integration_oauth_connect(
            &self,
            _directory: &str,
            _integration_id: &str,
            _method_id: &str,
        ) -> BoxFuture<Result<OAuthConnectAttempt, String>> {
            Box::pin(async { Err("none".to_owned()) })
        }
    }

    fn make_ctx(api: Arc<RecordingApi>) -> ServerCtx {
        let conn = ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_owned(),
            http: ServerHttpBase {
                url: "http://127.0.0.1:4096".to_owned(),
                password: None,
            },
            display_name: None,
            label: None,
        });
        let key = ServerConnection::key(&conn);
        let servers = Arc::new(create_servers_registry(ServersRegistryOptions {
            canonical_local_server: None,
            servers: vec![conn],
            initial_state: Default::default(),
            hydrated: true,
        }));
        let runtime = GlobalRuntime::new(GlobalRuntimeConfig {
            owner_id: Some(1),
            servers,
            language: LanguageContext::default(),
            timeline_detail: None,
            platform_kind: PlatformKind::Desktop,
            window_id: None,
            version: None,
            storage: None,
            fetch: None,
            initial_models: None,
            on_toast: None,
            api_factory: Some(Arc::new(move |_, _| {
                Arc::clone(&api) as Arc<dyn ServerSyncApi>
            })),
            data_factory: None,
            persist_factory: None,
            now: None,
        })
        .unwrap();
        runtime.server_ctx(&key).unwrap()
    }

    #[tokio::test]
    async fn returns_none_for_empty_list_or_empty_first_directory() {
        let api = Arc::new(RecordingApi::default());
        let ctx = make_ctx(Arc::clone(&api));

        assert_eq!(add_projects(&ctx, &[]), None);
        assert_eq!(add_projects(&ctx, &[String::new()]), None);
        assert!(ctx.projects().list().is_empty());
        assert!(api.resolved_dirs.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn resolves_only_unknown_or_idless_directories_opens_all_and_touches_first() {
        let api = Arc::new(RecordingApi::default());
        let ctx = make_ctx(Arc::clone(&api));

        // Pre-seed `/known` as an opened project with a resolved id.
        ctx.sync().set(|store| {
            store.project.push(Project {
                id: "prj_known".to_owned(),
                worktree: "/known".to_owned(),
                ..Project::default()
            });
        });
        ctx.projects().open("/known");

        let dirs = vec!["/new-a".to_owned(), "/known".to_owned(), "/new-b".to_owned()];
        let first = add_projects_async(&ctx, &dirs).await;
        assert_eq!(first.as_deref(), Some("/new-a"));

        let mut resolved = api.resolved_dirs.lock().unwrap().clone();
        resolved.sort();
        assert_eq!(resolved, vec!["/new-a", "/new-b"]);

        let opened: Vec<String> = ctx.projects().list().into_iter().map(|p| p.worktree).collect();
        assert!(opened.contains(&"/known".to_owned()));
        assert!(opened.contains(&"/new-a".to_owned()));
        assert!(opened.contains(&"/new-b".to_owned()));
        assert_eq!(ctx.projects().last().as_deref(), Some("/new-a"));
    }
}
