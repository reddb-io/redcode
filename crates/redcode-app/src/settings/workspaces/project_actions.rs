//! 1:1 port of `packages/app/src/settings/workspaces/project-actions.ts`.

use crate::runtime::i18n::language::LanguageContext;
use crate::runtime::server::global_sync::utils::CurrentProject;
use crate::runtime::server::persistence::{ProjectCommandsMeta, ProjectIconMeta, ProjectMeta};
use crate::runtime::server::registry::ServerConnectionAny;
use crate::runtime::server::runtime::{GlobalRuntime, ServerCtx};
use crate::shell::state::layout::LocalProject;
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type ServerAccessorFn = Rc<dyn Fn() -> ServerConnectionAny>;
pub type ProjectRevealAvailableFn = Rc<dyn Fn(&ServerConnectionAny) -> bool>;
pub type ProjectRevealFn = Rc<dyn Fn(&ServerConnectionAny, &LocalProject)>;
pub type ProjectUpdateApiFn =
    Arc<dyn Fn(String, ProjectPatch) -> BoxFuture<Result<CurrentProject, String>> + Send + Sync>;
pub type ProjectActionToastFn = Rc<dyn Fn(ProjectActionToast)>;
pub type ProjectContextResolverFn =
    Rc<dyn Fn(&ServerConnectionAny) -> Rc<dyn ProjectActionsContext>>;

/// Operating system identifier matching `FileManagerOS` in `home/projects/file-manager.ts`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileManagerOs {
    Macos,
    Windows,
    Linux,
    #[default]
    Unknown,
}

impl FileManagerOs {
    /// Returns the translation key matching `fileManagerApp(os).actionLabel`.
    pub const fn reveal_action_label_key(self) -> &'static str {
        match self {
            Self::Macos => "session.header.reveal.finder",
            Self::Windows => "session.header.reveal.fileExplorer",
            Self::Linux | Self::Unknown => "session.header.reveal.containingFolder",
        }
    }
}

/// Patch subset matching `Pick<ProjectUpdateInput, "name" | "icon" | "commands">`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<ProjectIconMeta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commands: Option<ProjectCommandsMeta>,
}

impl From<ProjectPatch> for ProjectMeta {
    fn from(patch: ProjectPatch) -> Self {
        Self {
            name: patch.name,
            icon: patch.icon,
            commands: patch.commands,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectActionToastVariant {
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectActionToast {
    pub variant: ProjectActionToastVariant,
    pub title: String,
    pub description: String,
}

/// Mirrors JS `error: unknown` where `error instanceof Error` yields its message
/// and non-Error values fall back to `common.requestFailed`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectActionError {
    Error(String),
    Unknown,
}

impl From<String> for ProjectActionError {
    fn from(message: String) -> Self {
        Self::Error(message)
    }
}

impl From<&str> for ProjectActionError {
    fn from(message: &str) -> Self {
        Self::Error(message.to_owned())
    }
}

impl From<&anyhow::Error> for ProjectActionError {
    fn from(err: &anyhow::Error) -> Self {
        Self::Error(err.to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectPresentation {
    pub reveal: bool,
    pub reveal_label: String,
}

/// Per-server controller surface consumed by [`ProjectActions`], implemented directly for [`ServerCtx`].
pub trait ProjectActionsContext {
    fn project_unseen_count(&self, directory: &str) -> usize;
    fn project_mark_viewed(&self, directory: &str);
    fn close_project(&self, worktree: &str);
    fn sync_project_update(&self, value: CurrentProject);
    fn sync_project_meta(&self, directory: &str, patch: ProjectMeta) -> Result<(), String>;
}

impl ProjectActionsContext for ServerCtx {
    fn project_unseen_count(&self, directory: &str) -> usize {
        self.notification().project_unseen_count(directory)
    }

    fn project_mark_viewed(&self, directory: &str) {
        self.notification().project_mark_viewed(directory);
    }

    fn close_project(&self, worktree: &str) {
        self.projects().close(worktree);
    }

    fn sync_project_update(&self, value: CurrentProject) {
        self.sync().project().update(value);
    }

    fn sync_project_meta(&self, directory: &str, patch: ProjectMeta) -> Result<(), String> {
        self.sync().project().meta(directory, patch)
    }
}

/// Builds a [`ProjectContextResolverFn`] backed by [`GlobalRuntime::ensure_server_ctx`].
pub fn global_project_context_resolver(global: GlobalRuntime) -> ProjectContextResolverFn {
    Rc::new(move |conn| Rc::new(global.ensure_server_ctx(conn)))
}

/// Host dependencies wired into [`create_project_actions`].
#[derive(Clone)]
pub struct ProjectActionsDeps {
    pub resolve_context: ProjectContextResolverFn,
    pub language: LanguageContext,
    pub os: Option<FileManagerOs>,
    pub reveal_available: ProjectRevealAvailableFn,
    pub reveal: ProjectRevealFn,
    pub update_project: ProjectUpdateApiFn,
    pub show_toast: ProjectActionToastFn,
}

fn project_directories(project: &LocalProject) -> Vec<String> {
    let mut dirs = vec![project.worktree.clone()];
    if let Some(ref inner) = project.project {
        dirs.extend(inner.sandboxes.iter().cloned());
    }
    dirs
}

/// Actions for inspecting, clearing, closing, revealing, and persisting projects on a server.
#[derive(Clone)]
pub struct ProjectActions {
    server: ServerAccessorFn,
    deps: ProjectActionsDeps,
}

impl ProjectActions {
    fn context(&self) -> Rc<dyn ProjectActionsContext> {
        let conn = (self.server)();
        (self.deps.resolve_context)(&conn)
    }

    pub fn presentation(&self) -> ProjectPresentation {
        let conn = (self.server)();
        let os = self.deps.os.unwrap_or(FileManagerOs::Unknown);
        ProjectPresentation {
            reveal: (self.deps.reveal_available)(&conn),
            reveal_label: self.deps.language.t(os.reveal_action_label_key(), None),
        }
    }

    pub fn unseen(&self, project: &LocalProject) -> usize {
        let ctx = self.context();
        project_directories(project)
            .iter()
            .map(|directory| ctx.project_unseen_count(directory))
            .sum()
    }

    pub fn clear(&self, project: &LocalProject) {
        let ctx = self.context();
        for directory in project_directories(project) {
            if ctx.project_unseen_count(&directory) > 0 {
                ctx.project_mark_viewed(&directory);
            }
        }
    }

    pub fn close(&self, project: &LocalProject) {
        self.context().close_project(&project.worktree);
    }

    pub fn reveal(&self, project: &LocalProject) {
        let conn = (self.server)();
        (self.deps.reveal)(&conn, project);
    }

    pub async fn persist(
        &self,
        project: &LocalProject,
        patch: ProjectPatch,
    ) -> Result<(), String> {
        let project_id = project
            .project
            .as_ref()
            .map(|p| p.id.as_str())
            .filter(|id| !id.is_empty());

        if let Some(id) = project_id
            && id != "global"
        {
            let value = (self.deps.update_project)(id.to_owned(), patch).await?;
            self.context().sync_project_update(value);
            return Ok(());
        }

        self.context()
            .sync_project_meta(&project.worktree, ProjectMeta::from(patch))
    }

    pub fn notify(&self, error: ProjectActionError) {
        let fallback = self.deps.language.t("common.requestFailed", None);
        let description = match error {
            ProjectActionError::Error(message) => message,
            ProjectActionError::Unknown => fallback.clone(),
        };
        (self.deps.show_toast)(ProjectActionToast {
            variant: ProjectActionToastVariant::Error,
            title: fallback,
            description,
        });
    }
}

pub fn create_project_actions(
    server: ServerAccessorFn,
    deps: ProjectActionsDeps,
) -> ProjectActions {
    ProjectActions { server, deps }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::platform::platform::PlatformKind;
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase};
    use crate::runtime::server::registry::{ServersRegistryOptions, create_servers_registry};
    use crate::runtime::server::runtime::GlobalRuntimeConfig;
    use crate::runtime::server::types::Project;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::Mutex;

    fn local_http_server() -> ServerConnectionAny {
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

    fn make_runtime(conn: &ServerConnectionAny) -> GlobalRuntime {
        let servers = Arc::new(create_servers_registry(ServersRegistryOptions {
            servers: vec![conn.clone()],
            ..Default::default()
        }));
        GlobalRuntime::new(GlobalRuntimeConfig {
            owner_id: Some(1),
            servers,
            language: LanguageContext::default(),
            timeline_detail: None,
            platform_kind: PlatformKind::Desktop,
            window_id: Some("win-1".to_owned()),
            version: Some("1.0.0".to_owned()),
            storage: None,
            fetch: None,
            initial_models: None,
            on_toast: None,
            api_factory: None,
            data_factory: None,
            persist_factory: None,
            now: None,
        })
        .unwrap()
    }

    struct StubContext {
        unseen: RefCell<HashMap<String, usize>>,
        marked_viewed: RefCell<Vec<String>>,
        closed: RefCell<Vec<String>>,
        updated: RefCell<Vec<CurrentProject>>,
        meta: RefCell<Vec<(String, ProjectMeta)>>,
    }

    impl StubContext {
        fn new() -> Self {
            Self {
                unseen: RefCell::new(HashMap::new()),
                marked_viewed: RefCell::new(Vec::new()),
                closed: RefCell::new(Vec::new()),
                updated: RefCell::new(Vec::new()),
                meta: RefCell::new(Vec::new()),
            }
        }
    }

    impl ProjectActionsContext for StubContext {
        fn project_unseen_count(&self, directory: &str) -> usize {
            self.unseen.borrow().get(directory).copied().unwrap_or(0)
        }

        fn project_mark_viewed(&self, directory: &str) {
            self.marked_viewed.borrow_mut().push(directory.to_owned());
            self.unseen.borrow_mut().insert(directory.to_owned(), 0);
        }

        fn close_project(&self, worktree: &str) {
            self.closed.borrow_mut().push(worktree.to_owned());
        }

        fn sync_project_update(&self, value: CurrentProject) {
            self.updated.borrow_mut().push(value);
        }

        fn sync_project_meta(&self, directory: &str, patch: ProjectMeta) -> Result<(), String> {
            self.meta.borrow_mut().push((directory.to_owned(), patch));
            Ok(())
        }
    }

    #[tokio::test]
    async fn manages_presentation_unseen_clear_close_reveal_persist_and_notify() {
        let conn = local_http_server();
        let stub = Rc::new(StubContext::new());
        stub.unseen.borrow_mut().insert("/repo".to_owned(), 2);
        stub.unseen
            .borrow_mut()
            .insert("/repo-sandbox-a".to_owned(), 0);
        stub.unseen
            .borrow_mut()
            .insert("/repo-sandbox-b".to_owned(), 3);

        let revealed = Rc::new(RefCell::new(Vec::<String>::new()));
        let revealed_cb = Rc::clone(&revealed);
        let updated_calls = Arc::new(Mutex::new(Vec::<(String, ProjectPatch)>::new()));
        let updated_cb = Arc::clone(&updated_calls);
        let toasts = Rc::new(RefCell::new(Vec::<ProjectActionToast>::new()));
        let toasts_cb = Rc::clone(&toasts);

        let conn_for_server = conn.clone();
        let stub_for_resolver = Rc::clone(&stub);
        let actions = create_project_actions(
            Rc::new(move || conn_for_server.clone()),
            ProjectActionsDeps {
                resolve_context: Rc::new(move |_| stub_for_resolver.clone()),
                language: LanguageContext::default(),
                os: Some(FileManagerOs::Macos),
                reveal_available: Rc::new(|_| true),
                reveal: Rc::new(move |_, project| {
                    revealed_cb.borrow_mut().push(project.worktree.clone());
                }),
                update_project: Arc::new(move |project_id, patch| {
                    let calls = Arc::clone(&updated_cb);
                    Box::pin(async move {
                        calls.lock().unwrap().push((project_id.clone(), patch.clone()));
                        Ok(CurrentProject {
                            id: project_id,
                            canonical: "/repo".to_owned(),
                            name: patch.name,
                            ..Default::default()
                        })
                    })
                }),
                show_toast: Rc::new(move |toast| {
                    toasts_cb.borrow_mut().push(toast);
                }),
            },
        );

        let presentation = actions.presentation();
        assert!(presentation.reveal);
        assert!(!presentation.reveal_label.is_empty());

        let project = LocalProject {
            project: Some(Project {
                id: "proj_1".to_owned(),
                worktree: "/repo".to_owned(),
                sandboxes: vec![
                    "/repo-sandbox-a".to_owned(),
                    "/repo-sandbox-b".to_owned(),
                ],
                ..Default::default()
            }),
            worktree: "/repo".to_owned(),
            expanded: true,
        };

        // Unseen sums main worktree + sandboxes.
        assert_eq!(actions.unseen(&project), 5);

        // Clear marks only directories with unseen > 0 viewed.
        actions.clear(&project);
        assert_eq!(
            *stub.marked_viewed.borrow(),
            vec!["/repo", "/repo-sandbox-b"]
        );
        assert_eq!(actions.unseen(&project), 0);

        // Reveal forwards server + project.
        actions.reveal(&project);
        assert_eq!(*revealed.borrow(), vec!["/repo"]);

        // Persist on real project calls API update and applies to sync.
        let patch = ProjectPatch {
            name: Some("Renamed".to_owned()),
            icon: None,
            commands: None,
        };
        actions.persist(&project, patch.clone()).await.unwrap();
        assert_eq!(updated_calls.lock().unwrap().len(), 1);
        assert_eq!(updated_calls.lock().unwrap()[0].0, "proj_1");
        assert_eq!(updated_calls.lock().unwrap()[0].1, patch);
        assert_eq!(stub.updated.borrow().len(), 1);

        // Persist on global / id-less project writes local meta without API call.
        let global_project = LocalProject {
            project: Some(Project {
                id: "global".to_owned(),
                worktree: "/global-dir".to_owned(),
                ..Default::default()
            }),
            worktree: "/global-dir".to_owned(),
            expanded: true,
        };
        actions
            .persist(
                &global_project,
                ProjectPatch {
                    name: Some("Local Override".to_owned()),
                    icon: None,
                    commands: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(updated_calls.lock().unwrap().len(), 1);
        assert_eq!(stub.meta.borrow().len(), 1);
        assert_eq!(stub.meta.borrow()[0].0, "/global-dir");

        // Close delegates worktree close.
        actions.close(&project);
        assert_eq!(*stub.closed.borrow(), vec!["/repo"]);

        // Notify formats known error message vs unknown fallback.
        actions.notify(ProjectActionError::Error("Network down".to_owned()));
        actions.notify(ProjectActionError::Unknown);
        let recorded = toasts.borrow();
        assert_eq!(recorded.len(), 2);
        assert_eq!(recorded[0].variant, ProjectActionToastVariant::Error);
        assert_eq!(recorded[0].description, "Network down");
        assert_eq!(recorded[1].description, recorded[1].title);
    }

    #[test]
    fn wires_directly_to_global_runtime_server_ctx() {
        let conn = local_http_server();
        let global = make_runtime(&conn);
        let ctx = global.ensure_server_ctx(&conn);
        ctx.projects().open("/repo");

        let conn_for_server = conn.clone();
        let actions = create_project_actions(
            Rc::new(move || conn_for_server.clone()),
            ProjectActionsDeps {
                resolve_context: global_project_context_resolver(global),
                language: LanguageContext::default(),
                os: Some(FileManagerOs::Windows),
                reveal_available: Rc::new(|_| false),
                reveal: Rc::new(|_, _| {}),
                update_project: Arc::new(|_, _| Box::pin(async { Err("unused".to_owned()) })),
                show_toast: Rc::new(|_| {}),
            },
        );

        let project = LocalProject {
            project: None,
            worktree: "/repo".to_owned(),
            expanded: true,
        };
        assert_eq!(actions.unseen(&project), 0);
        actions.close(&project);
        assert!(ctx.projects().list().is_empty());
    }
}
