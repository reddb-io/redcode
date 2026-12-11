//! 1:1 port of `packages/app/src/home/projects/actions.tsx`.
//!
//! Headless project row actions shared by Home and the sidemenu (Rule 6: no DOM/JSX).

use crate::home::projects::reveal::RevealProjectController;
use crate::runtime::i18n::language::LanguageContext;
use crate::runtime::platform::platform::{
    OpenAttachmentPickerOptions, PlatformContext, PlatformFile,
};
use crate::runtime::server::registry::{ServerConnection, ServerConnectionAny};
use crate::runtime::server::runtime::GlobalRuntime;
use crate::schema::session::Info as SessionInfo;
use crate::schema::session_transfer::Data as SessionTransferData;
use crate::settings::controller::{OpenProjectInput, SettingsController};
use crate::shell::layout::helpers::{
    HomeProjectSelection as HelpersHomeProjectSelection, close_home_project, error_message,
};
use crate::shell::notifications::toast::{AppToastOptions, show_toast};
use crate::shell::state::layout::{
    HomeProjectSelection as LayoutHomeProjectSelection, LayoutController, LocalProject,
};
use crate::shell::tabs::tabs::{NewDraftInput, SessionTab, TabsController};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

pub type ProjectActionFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type ProjectToastFn = Arc<dyn Fn(AppToastOptions) + Send + Sync>;

/// Target directory payload passed to `sdk.api.session.import`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionImportLocation {
    pub directory: String,
}

/// Request payload passed to `sdk.api.session.import`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionImportRequest {
    #[serde(flatten)]
    pub data: SessionTransferData,
    pub location: SessionImportLocation,
}

/// Server & data side-effect adapter consumed by [`ProjectActions`].
pub trait ProjectActionsApi: Send + Sync {
    /// Authenticates an extension server (`SSH` / `WSL`) before opening a new session.
    /// Returning `None` means no interactive extension connection handler is registered.
    fn authenticate_extension(
        &self,
        _conn: &ServerConnectionAny,
    ) -> Option<ProjectActionFuture<bool>> {
        None
    }

    /// Prefetches messages for a session (`ctx.data.session.message.sync(session.id)`).
    fn session_message_sync(
        &self,
        _conn: &ServerConnectionAny,
        _session_id: &str,
    ) -> ProjectActionFuture<Result<(), Value>> {
        Box::pin(async { Ok(()) })
    }

    /// Caches session metadata locally (`ctx.data.session.remember(session)`).
    fn remember_session(&self, _conn: &ServerConnectionAny, _session: &SessionInfo) {}

    /// Imports a decoded session transfer payload into `project.worktree` (`sdk.api.session.import`).
    fn import_session(
        &self,
        _conn: &ServerConnectionAny,
        _request: SessionImportRequest,
    ) -> ProjectActionFuture<Result<SessionInfo, Value>> {
        Box::pin(async { Err(Value::String("Session import unavailable".to_owned())) })
    }

    /// Deletes a project on the server (`sdk.api.project.remove({ projectID })`).
    fn remove_project(
        &self,
        _conn: &ServerConnectionAny,
        _project_id: &str,
    ) -> ProjectActionFuture<Result<(), Value>> {
        Box::pin(async { Ok(()) })
    }
}

#[derive(Default)]
pub struct NoopProjectActionsApi;

impl ProjectActionsApi for NoopProjectActionsApi {}

/// Returns `[project.worktree, ...(project.sandboxes ?? [])]`.
pub fn project_directories(project: &LocalProject) -> Vec<String> {
    let mut dirs = vec![project.worktree.clone()];
    if let Some(ref meta) = project.project {
        dirs.extend(meta.sandboxes.iter().cloned());
    }
    dirs
}

/// Dependencies required to construct [`ProjectActions`] via [`use_project_actions`].
pub struct ProjectActionsInput {
    pub platform: PlatformContext,
    pub language: LanguageContext,
    pub global: GlobalRuntime,
    pub tabs: Arc<Mutex<TabsController>>,
    pub layout: Arc<Mutex<LayoutController>>,
    pub settings: SettingsController,
    pub reveal_project: RevealProjectController,
    pub api: Option<Arc<dyn ProjectActionsApi>>,
    pub show_toast: Option<ProjectToastFn>,
}

/// The project row actions Home and the sidemenu share: one menu, one behavior (`ProjectActions`).
#[derive(Clone)]
pub struct ProjectActions {
    platform: PlatformContext,
    language: LanguageContext,
    global: GlobalRuntime,
    tabs: Arc<Mutex<TabsController>>,
    layout: Arc<Mutex<LayoutController>>,
    settings: SettingsController,
    reveal_project: RevealProjectController,
    api: Arc<dyn ProjectActionsApi>,
    show_toast: ProjectToastFn,
}

impl ProjectActions {
    fn open_new_draft(&self, conn: &ServerConnectionAny, directory: &str) {
        let ctx = self.global.ensure_server_ctx(conn);
        ctx.projects().open(directory);
        ctx.projects().touch(directory);
        let _ = self.tabs.lock().unwrap().new_draft(NewDraftInput {
            server: ServerConnection::key(conn),
            directory: directory.to_owned(),
            ..NewDraftInput::default()
        });
    }

    pub async fn new_session(&self, conn: &ServerConnectionAny, directory: &str) {
        let actions = self.clone();
        let conn_owned = conn.clone();
        let dir_owned = directory.to_owned();
        let run = move || {
            actions.open_new_draft(&conn_owned, &dir_owned);
        };

        // Extension servers (SSH, WSL) connect first and continue once they are ready.
        if let Some(connect_fut) = self.api.authenticate_extension(conn) {
            if ServerConnection::authenticate(conn, Some(|| connect_fut), Some(run)).await {
                return;
            }
            self.open_new_draft(conn, directory);
            return;
        }
        run();
    }

    pub async fn open_session(
        &self,
        conn: &ServerConnectionAny,
        directory: &str,
        session: &SessionInfo,
    ) {
        let ctx = self.global.ensure_server_ctx(conn);
        let _ = self.api.session_message_sync(conn, session.id.as_str()).await;

        {
            let mut tabs = self.tabs.lock().unwrap();
            let tab = tabs.add_session_tab(SessionTab {
                server: ServerConnection::key(conn),
                session_id: session.id.as_str().to_owned(),
                route_session_id: None,
                route_parent_id: None,
            });
            tabs.select(&tab);
        }
        self.api.remember_session(conn, session);
        ctx.projects().open(directory);
        ctx.projects().touch(directory);
    }

    pub fn can_import_session(&self) -> bool {
        self.platform.has_open_attachment_picker_dialog()
    }

    pub async fn import_session(&self, conn: &ServerConnectionAny, project: &LocalProject) {
        if !self.can_import_session() {
            return;
        }

        let api = Arc::clone(&self.api);
        let conn_owned = conn.clone();
        let worktree = project.worktree.clone();
        let imported_slot: Arc<Mutex<Option<SessionInfo>>> = Arc::new(Mutex::new(None));
        let imported_writer = Arc::clone(&imported_slot);
        let opts = OpenAttachmentPickerOptions {
            title: Some(self.language.t("command.session.import", None)),
            accept: Some(vec!["application/json".to_owned()]),
            extensions: Some(vec!["json".to_owned()]),
            ..OpenAttachmentPickerOptions::default()
        };

        let result = self
            .platform
            .open_attachment_picker_dialog(
                opts,
                Arc::new(move |file: PlatformFile| {
                    let api = Arc::clone(&api);
                    let conn_owned = conn_owned.clone();
                    let worktree = worktree.clone();
                    let imported_writer = Arc::clone(&imported_writer);
                    Box::pin(async move {
                        let raw = file.text();
                        let data: SessionTransferData =
                            serde_json::from_str(&raw).map_err(|err| {
                                serde_json::json!({ "message": err.to_string() })
                            })?;
                        let imported = api
                            .import_session(
                                &conn_owned,
                                SessionImportRequest {
                                    data,
                                    location: SessionImportLocation {
                                        directory: worktree,
                                    },
                                },
                            )
                            .await?;
                        *imported_writer.lock().unwrap() = Some(imported);
                        Ok(())
                    })
                }),
            )
            .await;

        let imported = imported_slot.lock().unwrap().take();
        if let Some(imported) = imported {
            self.open_session(conn, &project.worktree, &imported).await;
        }

        if let Err(cause) = result {
            let fallback = self.language.t("common.requestFailed", None);
            (self.show_toast)(AppToastOptions {
                title: Some(fallback.clone()),
                description: Some(error_message(&cause, &fallback)),
                ..AppToastOptions::default()
            });
        }
    }

    pub fn edit(&self, conn: &ServerConnectionAny, project: &LocalProject) {
        self.settings.open_project(OpenProjectInput {
            server: ServerConnection::key(conn).as_str().to_owned(),
            project: project.worktree.clone(),
            tab: None,
        });
    }

    pub fn can_reveal(&self, conn: &ServerConnectionAny) -> bool {
        self.reveal_project.available(conn)
    }

    pub async fn reveal(&self, conn: &ServerConnectionAny, project: &LocalProject) {
        self.reveal_project.reveal(conn, project).await;
    }

    pub fn unseen_count(&self, conn: &ServerConnectionAny, project: &LocalProject) -> usize {
        let ctx = self.global.ensure_server_ctx(conn);
        let notification = ctx.notification();
        project_directories(project)
            .iter()
            .map(|directory| notification.project_unseen_count(directory))
            .sum()
    }

    pub fn clear_notifications(&self, conn: &ServerConnectionAny, project: &LocalProject) {
        let ctx = self.global.ensure_server_ctx(conn);
        let notification = ctx.notification();
        for directory in project_directories(project) {
            if notification.project_unseen_count(&directory) > 0 {
                notification.project_mark_viewed(&directory);
            }
        }
    }

    pub fn close(&self, conn: &ServerConnectionAny, directory: &str) {
        let ctx = self.global.ensure_server_ctx(conn);
        let mut layout = self.layout.lock().unwrap();
        let current = layout.home_selection();
        let selected = current.server.map(|server| HelpersHomeProjectSelection {
            server,
            directory: current.directory,
        });
        let next = close_home_project(
            selected,
            ServerConnection::key(conn),
            |dir| ctx.projects().close(dir),
            directory,
        );
        if let Some(next) = next {
            layout.set_home_selection(LayoutHomeProjectSelection {
                server: Some(next.server),
                directory: next.directory,
            });
        }
    }

    pub async fn remove(
        &self,
        conn: &ServerConnectionAny,
        project: &LocalProject,
    ) -> Result<(), Value> {
        let _ctx = self.global.ensure_server_ctx(conn);
        let Some(project_id) = project
            .project
            .as_ref()
            .map(|p| p.id.as_str())
            .filter(|id| !id.is_empty())
        else {
            return Ok(());
        };
        self.api.remove_project(conn, project_id).await
    }
}

/// The project row actions Home and the sidemenu share: one menu, one behavior (`useProjectActions`).
pub fn use_project_actions(input: ProjectActionsInput) -> ProjectActions {
    ProjectActions {
        platform: input.platform,
        language: input.language,
        global: input.global,
        tabs: input.tabs,
        layout: input.layout,
        settings: input.settings,
        reveal_project: input.reveal_project,
        api: input
            .api
            .unwrap_or_else(|| Arc::new(NoopProjectActionsApi)),
        show_toast: input.show_toast.unwrap_or_else(|| {
            Arc::new(|options| {
                let _ = show_toast(options);
            })
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::projects::reveal::use_reveal_project;
    use crate::runtime::platform::platform::{DesktopOS, PickerPaths};
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase};
    use crate::runtime::server::registry::{
        ServerExtension, ServerSidecar, ServersRegistryOptions, create_servers_registry,
    };
    use crate::runtime::server::runtime::GlobalRuntimeConfig;
    use crate::runtime::server::types::Project;
    use crate::schema::{location, money, project as schema_project, schema, session, token_usage};
    use crate::settings::controller::{SettingsControllerHost, create_settings_controller};
    use crate::settings::route::{SettingsProjectParent, SettingsProjectTab, SettingsRootTab, SettingsView};
    use crate::shell::state::layout::initial_layout;
    use crate::shell::tabs::tabs::Tab;
    use serde_json::json;
    use std::collections::HashSet;

    struct StubSettingsHost {
        views: Mutex<Vec<SettingsView>>,
        multiple: bool,
    }

    impl StubSettingsHost {
        fn new(multiple: bool) -> Self {
            Self {
                views: Mutex::new(Vec::new()),
                multiple,
            }
        }
    }

    impl SettingsControllerHost for StubSettingsHost {
        fn view(&self) -> SettingsView {
            self.views.lock().unwrap().last().cloned().unwrap_or(
                SettingsView::Root {
                    tab: SettingsRootTab::General.into(),
                    subtab: None,
                    target: None,
                    search_activation: None,
                },
            )
        }

        fn active(&self) -> bool {
            !self.views.lock().unwrap().is_empty()
        }

        fn show(&self, view: SettingsView) {
            self.views.lock().unwrap().push(view);
        }

        fn multiple(&self) -> bool {
            self.multiple
        }

        fn extensions(&self) -> HashSet<String> {
            HashSet::new()
        }

        fn go_back(&self) {}
    }

    #[derive(Default)]
    struct RecordingApi {
        auth_result: Mutex<Option<bool>>,
        synced_sessions: Mutex<Vec<String>>,
        remembered_sessions: Mutex<Vec<String>>,
        imported_requests: Mutex<Vec<SessionImportRequest>>,
        removed_projects: Mutex<Vec<String>>,
    }

    impl ProjectActionsApi for RecordingApi {
        fn authenticate_extension(
            &self,
            conn: &ServerConnectionAny,
        ) -> Option<ProjectActionFuture<bool>> {
            if !matches!(conn, ServerConnectionAny::Extension(ext) if ext.authentication_required) {
                return None;
            }
            let result = (*self.auth_result.lock().unwrap())?;
            Some(Box::pin(async move { result }))
        }

        fn session_message_sync(
            &self,
            _conn: &ServerConnectionAny,
            session_id: &str,
        ) -> ProjectActionFuture<Result<(), Value>> {
            self.synced_sessions.lock().unwrap().push(session_id.to_owned());
            Box::pin(async { Err(json!("non-fatal sync error")) })
        }

        fn remember_session(&self, _conn: &ServerConnectionAny, session: &SessionInfo) {
            self.remembered_sessions
                .lock()
                .unwrap()
                .push(session.id.as_str().to_owned());
        }

        fn import_session(
            &self,
            _conn: &ServerConnectionAny,
            request: SessionImportRequest,
        ) -> ProjectActionFuture<Result<SessionInfo, Value>> {
            self.imported_requests.lock().unwrap().push(request.clone());
            let mut imported = request.data.info;
            imported.location.directory = schema::AbsolutePath::new(request.location.directory);
            Box::pin(async move { Ok(imported) })
        }

        fn remove_project(
            &self,
            _conn: &ServerConnectionAny,
            project_id: &str,
        ) -> ProjectActionFuture<Result<(), Value>> {
            self.removed_projects
                .lock()
                .unwrap()
                .push(project_id.to_owned());
            Box::pin(async { Ok(()) })
        }
    }

    fn local_sidecar() -> ServerConnectionAny {
        ServerConnectionAny::Sidecar(ServerSidecar {
            variant: "base".to_owned(),
            http: ServerHttpBase {
                url: "http://127.0.0.1:4096".to_owned(),
                password: None,
            },
            display_name: None,
            label: None,
        })
    }

    fn ssh_extension(auth_required: bool) -> ServerConnectionAny {
        ServerConnectionAny::Extension(ServerExtension {
            key: "ssh:prod".to_owned(),
            extension: "ssh".to_owned(),
            state: "stopped".to_owned(),
            connecting: false,
            authentication_required: auth_required,
            managed: true,
            http: ServerHttpBase {
                url: "http://127.0.0.1:4100".to_owned(),
                password: None,
            },
            display_name: None,
            label: None,
        })
    }

    fn remote_http() -> ServerConnectionAny {
        ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_owned(),
            http: ServerHttpBase {
                url: "https://remote.example".to_owned(),
                password: None,
            },
            display_name: None,
            label: None,
        })
    }

    fn sample_session(id: &str, directory: &str) -> SessionInfo {
        SessionInfo {
            id: session::ID::parse(id).unwrap(),
            parent_id: None,
            fork: None,
            project_id: schema_project::ID::new("prj_1"),
            agent: None,
            model: None,
            cost: money::USD::ZERO,
            tokens: token_usage::Info::default(),
            outcome: None,
            time: session::Time {
                created: schema::DateTimeUtcFromMillis(100),
                updated: schema::DateTimeUtcFromMillis(200),
                idle: None,
                viewed: None,
                archived: None,
            },
            title: Some("Imported session".to_owned()),
            share: None,
            location: location::Ref {
                directory: schema::AbsolutePath::new(directory),
                workspace_id: None,
            },
            subpath: None,
            metadata: None,
            permissions: None,
            revert: None,
        }
    }

    fn sample_project(id: Option<&str>, worktree: &str, sandboxes: &[&str]) -> LocalProject {
        LocalProject {
            project: id.map(|proj_id| Project {
                id: proj_id.to_owned(),
                worktree: worktree.to_owned(),
                sandboxes: sandboxes.iter().map(|s| (*s).to_owned()).collect(),
                ..Project::default()
            }),
            worktree: worktree.to_owned(),
            expanded: true,
        }
    }

    type PickerResult = Result<PlatformFile, Value>;

    struct Harness {
        actions: ProjectActions,
        global: GlobalRuntime,
        tabs: Arc<Mutex<TabsController>>,
        layout: Arc<Mutex<LayoutController>>,
        settings_host: Arc<StubSettingsHost>,
        toasts: Arc<Mutex<Vec<AppToastOptions>>>,
    }

    fn make_harness(platform: PlatformContext, api: Arc<RecordingApi>) -> Harness {
        let sidecar = local_sidecar();
        let ssh = ssh_extension(true);
        let remote = remote_http();
        let servers = Arc::new(create_servers_registry(ServersRegistryOptions {
            canonical_local_server: None,
            servers: vec![sidecar.clone(), ssh, remote],
            initial_state: Default::default(),
            hydrated: true,
        }));
        let language = LanguageContext::default();
        language.insert_messages([
            ("command.session.import", "Import session"),
            ("common.requestFailed", "Request failed"),
        ]);

        let global = GlobalRuntime::new(GlobalRuntimeConfig {
            owner_id: Some(1),
            servers,
            language: language.clone(),
            timeline_detail: None,
            platform_kind: platform.platform(),
            window_id: Some("win-1".to_owned()),
            version: None,
            storage: None,
            fetch: None,
            initial_models: None,
            on_toast: None,
            api_factory: None,
            data_factory: None,
            persist_factory: None,
            now: None,
        })
        .unwrap();

        let tabs = Arc::new(Mutex::new(TabsController::new()));
        let layout = Arc::new(Mutex::new(LayoutController::new(initial_layout(Some(
            ServerConnection::key(&sidecar),
        )))));
        let settings_host = Arc::new(StubSettingsHost::new(false));
        let settings = create_settings_controller(Arc::clone(&settings_host) as Arc<dyn SettingsControllerHost>);
        let reveal_project = use_reveal_project(
            language.clone(),
            platform.platform(),
            Some(Arc::new(|_| Box::pin(async { Ok(true) }))),
            Arc::new(|_| {}),
        );

        let toasts = Arc::new(Mutex::new(Vec::new()));
        let toasts_cb = Arc::clone(&toasts);

        let actions = use_project_actions(ProjectActionsInput {
            platform,
            language,
            global: global.clone(),
            tabs: Arc::clone(&tabs),
            layout: Arc::clone(&layout),
            settings,
            reveal_project,
            api: Some(api),
            show_toast: Some(Arc::new(move |opts| toasts_cb.lock().unwrap().push(opts))),
        });

        Harness {
            actions,
            global,
            tabs,
            layout,
            settings_host,
            toasts,
        }
    }

    #[tokio::test]
    async fn new_session_respects_extension_auth_and_opens_touched_draft() {
        let api = Arc::new(RecordingApi::default());
        let Harness {
            actions,
            global,
            tabs,
            ..
        } = make_harness(PlatformContext::web(), Arc::clone(&api));

        let sidecar = local_sidecar();
        actions.new_session(&sidecar, "/repo/app").await;

        let ctx = global.ensure_server_ctx(&sidecar);
        assert_eq!(ctx.projects().last().as_deref(), Some("/repo/app"));
        assert_eq!(tabs.lock().unwrap().store().len(), 1);
        assert!(matches!(tabs.lock().unwrap().store()[0], Tab::Draft(_)));

        // Extension server requiring auth: failed auth cancels draft creation.
        let ssh = ssh_extension(true);
        *api.auth_result.lock().unwrap() = Some(false);
        actions.new_session(&ssh, "/remote/repo").await;
        assert_eq!(tabs.lock().unwrap().store().len(), 1);

        // Successful auth proceeds to open project and draft tab.
        *api.auth_result.lock().unwrap() = Some(true);
        actions.new_session(&ssh, "/remote/repo").await;
        assert_eq!(tabs.lock().unwrap().store().len(), 2);
        assert_eq!(
            global.ensure_server_ctx(&ssh).projects().last().as_deref(),
            Some("/remote/repo")
        );
    }

    #[tokio::test]
    async fn open_session_syncs_adds_selects_remembers_and_opens_project() {
        let api = Arc::new(RecordingApi::default());
        let Harness {
            actions,
            global,
            tabs,
            ..
        } = make_harness(PlatformContext::web(), Arc::clone(&api));

        let sidecar = local_sidecar();
        let sess = sample_session("ses_open_1", "/repo/app");
        actions.open_session(&sidecar, "/repo/app", &sess).await;

        assert_eq!(*api.synced_sessions.lock().unwrap(), vec!["ses_open_1"]);
        assert_eq!(*api.remembered_sessions.lock().unwrap(), vec!["ses_open_1"]);
        assert_eq!(tabs.lock().unwrap().store().len(), 1);
        assert!(tabs.lock().unwrap().last_navigated().is_some());
        assert_eq!(
            global.ensure_server_ctx(&sidecar).projects().last().as_deref(),
            Some("/repo/app")
        );
    }

    #[tokio::test]
    async fn import_session_decodes_transfer_payload_opens_session_and_toasts_errors() {
        let valid_payload = serde_json::to_string(&SessionTransferData {
            info: sample_session("ses_import_1", "/old/path"),
            messages: Vec::new(),
        })
        .unwrap();

        let picker_file: Arc<Mutex<PickerResult>> = Arc::new(Mutex::new(Ok(
            PlatformFile::from_text("export.json", "application/json", valid_payload),
        )));
        let picker_file_cb = Arc::clone(&picker_file);

        let mut desktop = PlatformContext::desktop(
            "win-1",
            Some(DesktopOS::Macos),
            Arc::new(|_| Box::pin(async { PickerPaths::None })),
        );
        desktop.open_attachment_picker_dialog = Some(Arc::new(move |_opts, on_file| {
            let next = picker_file_cb.lock().unwrap().clone();
            Box::pin(async move {
                let file = next?;
                on_file(file).await
            })
        }));

        let api = Arc::new(RecordingApi::default());
        let Harness {
            actions,
            tabs,
            toasts,
            ..
        } = make_harness(desktop, Arc::clone(&api));

        assert!(actions.can_import_session());
        let sidecar = local_sidecar();
        let project = sample_project(Some("prj_1"), "/repo/target", &[]);

        actions.import_session(&sidecar, &project).await;
        assert_eq!(api.imported_requests.lock().unwrap().len(), 1);
        assert_eq!(
            api.imported_requests.lock().unwrap()[0].location.directory,
            "/repo/target"
        );
        assert_eq!(tabs.lock().unwrap().store().len(), 1);
        assert!(toasts.lock().unwrap().is_empty());

        // Invalid JSON triggers failure toast with errorMessage.
        *picker_file.lock().unwrap() = Ok(PlatformFile::from_text(
            "broken.json",
            "application/json",
            "{not-valid-json",
        ));
        actions.import_session(&sidecar, &project).await;
        let recorded = toasts.lock().unwrap();
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].title.as_deref(), Some("Request failed"));
        assert!(recorded[0].description.as_deref().is_some_and(|d| !d.is_empty()));
    }

    #[tokio::test]
    async fn edit_reveal_close_and_remove_delegate_correctly() {
        let desktop = PlatformContext::desktop(
            "win-1",
            Some(DesktopOS::Linux),
            Arc::new(|_| Box::pin(async { PickerPaths::None })),
        );
        let api = Arc::new(RecordingApi::default());
        let Harness {
            actions,
            global,
            layout,
            settings_host,
            ..
        } = make_harness(desktop, Arc::clone(&api));

        let sidecar = local_sidecar();
        let remote = remote_http();
        let project = sample_project(Some("prj_42"), "/repo/main", &["/repo/sandbox-a"]);
        let idless = sample_project(None, "/repo/no-id", &[]);

        assert!(!actions.can_import_session());
        assert!(actions.can_reveal(&sidecar));
        assert!(!actions.can_reveal(&remote));
        actions.reveal(&sidecar, &project).await;

        // `edit` opens settings project view.
        actions.edit(&sidecar, &project);
        assert_eq!(
            settings_host.view(),
            SettingsView::Project {
                server: ServerConnection::key(&sidecar).as_str().to_owned(),
                project: "/repo/main".to_owned(),
                parent: SettingsProjectParent::Root,
                tab: SettingsProjectTab::General,
                subtab: None,
                target: None,
                search_activation: None,
            }
        );

        // `close` closes project and clears matching home selection.
        global.ensure_server_ctx(&sidecar).projects().open("/repo/main");
        layout
            .lock()
            .unwrap()
            .set_home_selection(LayoutHomeProjectSelection {
                server: Some(ServerConnection::key(&sidecar)),
                directory: Some("/repo/main".to_owned()),
            });
        actions.close(&sidecar, "/repo/main");
        assert!(global.ensure_server_ctx(&sidecar).projects().list().is_empty());
        assert_eq!(
            layout.lock().unwrap().home_selection(),
            LayoutHomeProjectSelection {
                server: Some(ServerConnection::key(&sidecar)),
                directory: None,
            }
        );

        // `unseen_count` & `clear_notifications` aggregate worktree + sandboxes.
        assert_eq!(actions.unseen_count(&sidecar, &project), 0);
        actions.clear_notifications(&sidecar, &project);

        // `remove` skips id-less projects and removes identified ones.
        actions.remove(&sidecar, &idless).await.unwrap();
        assert!(api.removed_projects.lock().unwrap().is_empty());
        actions.remove(&sidecar, &project).await.unwrap();
        assert_eq!(*api.removed_projects.lock().unwrap(), vec!["prj_42"]);
    }
}
