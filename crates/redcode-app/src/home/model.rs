//! 1:1 port of `packages/app/src/home/model.ts`.
//!
//! Headless home screen controller coordinating server selection, project listing/selection,
//! worktree inventory demand, hydrated selection validation, and opening draft/session tabs.

use crate::home::projects::add::add_projects;
use crate::runtime::server::client::ServerConnectionStatus;
use crate::runtime::server::current::GlobalServerSource;
use crate::runtime::server::health::ServerHealth;
use crate::runtime::server::registry::{
    ServerConnection, ServerConnectionAny, ServerConnectionKey, ServersRegistry,
};
use crate::runtime::server::runtime::{EnrichedProject, GlobalRuntime, ServerCtx};
use crate::runtime::server::sync::ServerSync;
use crate::schema::session::Info as SessionInfo;
use crate::shell::layout::helpers::{
    HomeProjectSelection as ToggleHomeProjectSelection, toggle_home_project_selection,
};
use crate::shell::state::layout::{HomeProjectSelection, LayoutController};
use crate::shell::tabs::tabs::{DraftTab, NewDraftInput, SessionTab, Tab, TabsController};
use crate::workspaces::path_key::path_key;
use std::sync::{Arc, Mutex};

pub type SessionMessageSyncFn = Arc<dyn Fn(&ServerConnectionKey, &str) + Send + Sync>;
pub type SessionRememberFn = Arc<dyn Fn(&ServerConnectionKey, &SessionInfo) + Send + Sync>;

/// Optional callbacks bridging desktop session-data operations (`data.session.message.sync` and
/// `data.session.remember`) for [`HomeController::open_project_session`].
#[derive(Clone, Default)]
pub struct HomeSessionEffects {
    pub sync_messages: Option<SessionMessageSyncFn>,
    pub remember_session: Option<SessionRememberFn>,
}

/// Dependencies required to construct a [`HomeController`].
pub struct CreateHomeControllerInput {
    pub layout: Arc<Mutex<LayoutController>>,
    pub global: GlobalRuntime,
    pub servers: Arc<ServersRegistry>,
    pub tabs: Arc<Mutex<TabsController>>,
    pub effects: HomeSessionEffects,
}

/// Headless home controller matching `createHomeController` / `HomeController` in `home/model.ts`.
#[derive(Clone)]
pub struct HomeController {
    layout: Arc<Mutex<LayoutController>>,
    global: GlobalRuntime,
    servers: Arc<ServersRegistry>,
    tabs: Arc<Mutex<TabsController>>,
    effects: HomeSessionEffects,
}

impl HomeController {
    /// Runs the synchronous reactive reconciliation effects from `createHomeController`:
    /// 1. Falls back to the first visible server when the selected server is no longer visible.
    /// 2. After the server registry hydrates, clears a restored `directory` selection if it is
    ///    absent from the server's open project list.
    pub fn reconcile(&self) {
        self.reconcile_selected_server();
        self.reconcile_hydrated_selection();
    }

    fn reconcile_selected_server(&self) {
        let list = self.servers.visible();
        let current_server = self.selection_value().server;
        if let Some(ref selected) = current_server
            && list.iter().any(|conn| ServerConnection::key(conn) == *selected)
        {
            return;
        }
        if let Some(first) = list.first() {
            self.set_selection(HomeProjectSelection {
                server: Some(ServerConnection::key(first)),
                directory: None,
            });
        }
    }

    fn reconcile_hydrated_selection(&self) {
        if !self.servers.hydrated() {
            return;
        }
        let current = self.selection_value();
        let Some(directory) = current.directory.as_deref().filter(|d| !d.is_empty()) else {
            return;
        };
        let Some(ref server_key) = current.server else {
            return;
        };
        let Some(conn) = self
            .servers
            .visible()
            .into_iter()
            .find(|conn| ServerConnection::key(conn) == *server_key)
        else {
            return;
        };

        let target = path_key(directory);
        let exists = self
            .global
            .ensure_server_ctx(&conn)
            .projects()
            .list()
            .iter()
            .any(|project| path_key(&project.worktree) == target);

        if !exists {
            self.set_selection(HomeProjectSelection {
                server: current.server,
                directory: None,
            });
        }
    }

    /// Runs the worktree demand effect: when the focused server is connected and a project with an
    /// ID is selected, loads and refreshes that project's worktree inventory.
    pub async fn sync_selected_project_worktrees(&self) -> bool {
        let Some(ctx) = self.focused_server_ctx() else {
            return false;
        };
        let Some(project_id) = self
            .selected_project()
            .and_then(|project| project.id)
            .filter(|id| !id.is_empty())
        else {
            return false;
        };
        if ctx.sdk().connection().status != ServerConnectionStatus::Connected {
            return false;
        }

        let _ = ctx.sync().worktrees().list(&project_id).await;
        ctx.sync().worktrees().refresh(&project_id).await;
        true
    }

    // --- selection.* ---

    pub fn selection_value(&self) -> HomeProjectSelection {
        self.layout.lock().unwrap().home_selection()
    }

    pub fn set_selection(&self, next: HomeProjectSelection) {
        self.layout.lock().unwrap().set_home_selection(next);
    }

    pub fn focus_server(&self, conn: &ServerConnectionAny) {
        self.set_selection(HomeProjectSelection {
            server: Some(ServerConnection::key(conn)),
            directory: None,
        });
    }

    // --- server.* ---

    pub fn server_list(&self) -> Vec<ServerConnectionAny> {
        self.servers.visible()
    }

    pub fn server_health(&self, conn: &ServerConnectionAny) -> Option<ServerHealth> {
        let key = ServerConnection::key(conn);
        GlobalServerSource::health(&self.global, &key)
    }

    pub fn server_context(&self, conn: &ServerConnectionAny) -> ServerCtx {
        self.global.ensure_server_ctx(conn)
    }

    pub fn focused_server(&self) -> Option<ServerConnectionAny> {
        let visible = self.servers.visible();
        let selected = self.selection_value().server;
        selected
            .and_then(|key| {
                visible
                    .iter()
                    .find(|conn| ServerConnection::key(conn) == key)
                    .cloned()
            })
            .or_else(|| visible.into_iter().next())
    }

    pub fn focused_server_ctx(&self) -> Option<ServerCtx> {
        let conn = self.focused_server()?;
        self.global.server_ctx(&ServerConnection::key(&conn))
    }

    pub fn focused_sync(&self) -> Option<ServerSync> {
        self.focused_server_ctx().map(|ctx| ctx.sync().clone())
    }

    // --- project.* ---

    pub fn projects(&self) -> Vec<EnrichedProject> {
        self.focused_server_ctx()
            .map(|ctx| ctx.projects().list())
            .unwrap_or_default()
    }

    pub fn recently_closed(&self) -> Vec<EnrichedProject> {
        self.focused_server_ctx()
            .map(|ctx| ctx.projects().recently_closed())
            .unwrap_or_default()
    }

    pub fn homedir(&self) -> String {
        self.focused_sync()
            .map(|sync| sync.data().path.home)
            .unwrap_or_default()
    }

    pub fn selected_project(&self) -> Option<EnrichedProject> {
        let directory = self.selection_value().directory?;
        self.projects()
            .into_iter()
            .find(|project| project.worktree == directory)
    }

    pub fn new_session_project(&self) -> Option<EnrichedProject> {
        if let Some(selected) = self.selected_project() {
            return Some(selected);
        }
        let projects = self.projects();
        let last = self
            .focused_server_ctx()
            .and_then(|ctx| ctx.projects().last());
        if let Some(last_dir) = last
            && let Some(found) = projects
                .iter()
                .find(|project| project.worktree == last_dir)
                .cloned()
        {
            return Some(found);
        }
        projects.into_iter().next()
    }

    pub fn projects_for_server(&self, conn: &ServerConnectionAny) -> Vec<EnrichedProject> {
        self.global.ensure_server_ctx(conn).projects().list()
    }

    pub fn select_project(&self, conn: &ServerConnectionAny, directory: &str) {
        let key = ServerConnection::key(conn);
        if GlobalServerSource::health(&self.global, &key).is_some_and(|h| !h.healthy) {
            return;
        }
        if !self
            .global
            .ensure_server_ctx(conn)
            .projects()
            .list()
            .iter()
            .any(|project| project.worktree == directory)
        {
            return;
        }

        let current = self.selection_value();
        let current_toggle = current.server.map(|server| ToggleHomeProjectSelection {
            server,
            directory: current.directory,
        });
        let toggled = toggle_home_project_selection(current_toggle.as_ref(), key, directory);
        self.set_selection(HomeProjectSelection {
            server: Some(toggled.server),
            directory: toggled.directory,
        });
    }

    pub fn add_projects(&self, conn: &ServerConnectionAny, directories: &[String]) {
        let ctx = self.global.ensure_server_ctx(conn);
        let Some(directory) = add_projects(&ctx, directories) else {
            return;
        };
        self.set_selection(HomeProjectSelection {
            server: Some(ServerConnection::key(conn)),
            directory: Some(directory),
        });
    }

    pub fn open_new_session(&self) -> Option<DraftTab> {
        let conn = self.focused_server()?;
        let project = self.new_session_project()?;
        Some(self.open_project_new_session(&conn, &project.worktree))
    }

    pub fn open_project_new_session(
        &self,
        conn: &ServerConnectionAny,
        directory: &str,
    ) -> DraftTab {
        let ctx = self.global.ensure_server_ctx(conn);
        ctx.projects().open(directory);
        ctx.projects().touch(directory);
        self.tabs.lock().unwrap().new_draft(NewDraftInput {
            server: ServerConnection::key(conn),
            directory: directory.to_owned(),
            ..NewDraftInput::default()
        })
    }

    pub fn open_project_session(
        &self,
        conn: &ServerConnectionAny,
        directory: &str,
        session: &SessionInfo,
    ) -> Tab {
        let key = ServerConnection::key(conn);
        let ctx = self.global.ensure_server_ctx(conn);
        if let Some(ref sync_messages) = self.effects.sync_messages {
            sync_messages(&key, session.id.as_str());
        }
        let tab = {
            let mut tabs = self.tabs.lock().unwrap();
            let tab = tabs.add_session_tab(SessionTab {
                server: key.clone(),
                session_id: session.id.as_str().to_owned(),
                route_session_id: None,
                route_parent_id: None,
            });
            tabs.select(&tab);
            tab
        };
        if let Some(ref remember) = self.effects.remember_session {
            remember(&key, session);
        }
        ctx.projects().open(directory);
        ctx.projects().touch(directory);
        tab
    }
}

pub fn create_home_controller(input: CreateHomeControllerInput) -> HomeController {
    let controller = HomeController {
        layout: input.layout,
        global: input.global,
        servers: input.servers,
        tabs: input.tabs,
        effects: input.effects,
    };
    controller.reconcile();
    controller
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
    use crate::runtime::server::registry::{ServersRegistryOptions, create_servers_registry};
    use crate::runtime::server::runtime::GlobalRuntimeConfig;
    use crate::runtime::server::sync::{
        BoxFuture, IntegrationInfo, McpServerListItem, OAuthConnectAttempt, ServerSyncApi,
    };
    use crate::runtime::server::types::{LspStatus, Project, WorktreeDirectory};
    use crate::schema::location;
    use crate::schema::money::USD;
    use crate::schema::project;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session::Time;
    use crate::schema::session_id::SessionID;
    use crate::schema::token_usage;
    use crate::shell::state::layout::initial_layout;
    use crate::util::retry::RetryError;
    use serde_json::Value;

    #[derive(Default)]
    struct RecordingApi {
        worktree_calls: Mutex<Vec<String>>,
    }

    impl ServerSyncApi for RecordingApi {
        fn location_get(
            &self,
            directory: Option<&str>,
        ) -> BoxFuture<Result<BootstrapLocationOutput, RetryError>> {
            let dir = directory.unwrap_or_default().to_owned();
            Box::pin(async move {
                Ok(BootstrapLocationOutput {
                    directory: dir.clone(),
                    project: BootstrapLocationProject {
                        id: "prj_1".to_owned(),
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
            project_id: &str,
        ) -> BoxFuture<Result<Vec<WorktreeDirectory>, String>> {
            self.worktree_calls
                .lock()
                .unwrap()
                .push(format!("list:{project_id}"));
            Box::pin(async { Ok(Vec::new()) })
        }

        fn worktree_refresh(&self, project_id: &str) -> BoxFuture<Result<(), String>> {
            self.worktree_calls
                .lock()
                .unwrap()
                .push(format!("refresh:{project_id}"));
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

    fn http_server(url: &str) -> ServerConnectionAny {
        ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_owned(),
            http: ServerHttpBase {
                url: url.to_owned(),
                password: None,
            },
            display_name: None,
            label: None,
        })
    }

    fn make_session(id: &str, dir: &str) -> SessionInfo {
        SessionInfo {
            id: serde_json::from_value::<SessionID>(Value::String(id.to_owned())).unwrap(),
            parent_id: None,
            fork: None,
            project_id: project::ID::new("prj_1"),
            agent: None,
            model: None,
            cost: USD::ZERO,
            tokens: token_usage::Info::default(),
            outcome: None,
            time: Time {
                created: DateTimeUtcFromMillis(1),
                updated: DateTimeUtcFromMillis(2),
                idle: None,
                viewed: None,
                archived: None,
            },
            title: Some("Demo".to_owned()),
            share: None,
            location: location::Ref {
                directory: AbsolutePath::new(dir),
                workspace_id: None,
            },
            subpath: None,
            metadata: None,
            permissions: None,
            revert: None,
        }
    }

    #[allow(clippy::type_complexity)]
    fn setup(
        servers_list: Vec<ServerConnectionAny>,
        hydrated: bool,
        initial_selection: HomeProjectSelection,
    ) -> (
        HomeController,
        Arc<RecordingApi>,
        GlobalRuntime,
        Arc<Mutex<TabsController>>,
        Arc<Mutex<Vec<String>>>,
    ) {
        let api = Arc::new(RecordingApi::default());
        let api_for_factory = Arc::clone(&api);
        let servers = Arc::new(create_servers_registry(ServersRegistryOptions {
            canonical_local_server: None,
            servers: servers_list,
            initial_state: Default::default(),
            hydrated,
        }));
        let global = GlobalRuntime::new(GlobalRuntimeConfig {
            owner_id: Some(1),
            servers: Arc::clone(&servers),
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
                Arc::clone(&api_for_factory) as Arc<dyn ServerSyncApi>
            })),
            data_factory: None,
            persist_factory: None,
            now: None,
        })
        .unwrap();

        let mut layout_state = initial_layout(initial_selection.server.clone());
        layout_state.home.selection = initial_selection;
        let layout = Arc::new(Mutex::new(LayoutController::new(layout_state)));
        let tabs = Arc::new(Mutex::new(TabsController::new()));
        let effect_log = Arc::new(Mutex::new(Vec::<String>::new()));
        let sync_log = Arc::clone(&effect_log);
        let remember_log = Arc::clone(&effect_log);

        let controller = create_home_controller(CreateHomeControllerInput {
            layout,
            global: global.clone(),
            servers,
            tabs: Arc::clone(&tabs),
            effects: HomeSessionEffects {
                sync_messages: Some(Arc::new(move |_, id| {
                    sync_log.lock().unwrap().push(format!("sync:{id}"));
                })),
                remember_session: Some(Arc::new(move |_, s| {
                    remember_log
                        .lock()
                        .unwrap()
                        .push(format!("remember:{}", s.id.as_str()));
                })),
            },
        });

        (controller, api, global, tabs, effect_log)
    }

    #[tokio::test]
    async fn reconciles_missing_server_and_clears_stale_directory_after_hydration() {
        let srv_a = http_server("http://127.0.0.1:4096");
        let srv_b = http_server("http://127.0.0.1:4097");
        let key_a = ServerConnection::key(&srv_a);

        // Before hydration, a restored directory is kept intact.
        let (unhydrated, _, _, _, _) = setup(
            vec![srv_a.clone(), srv_b.clone()],
            false,
            HomeProjectSelection {
                server: Some(key_a.clone()),
                directory: Some("/restored".to_owned()),
            },
        );
        assert_eq!(
            unhydrated.selection_value().directory.as_deref(),
            Some("/restored")
        );

        // After hydration, an unknown directory is cleared while keeping server.
        let (hydrated, _, _, _, _) = setup(
            vec![srv_a.clone(), srv_b.clone()],
            true,
            HomeProjectSelection {
                server: Some(key_a.clone()),
                directory: Some("/missing".to_owned()),
            },
        );
        assert_eq!(hydrated.selection_value().server, Some(key_a.clone()));
        assert_eq!(hydrated.selection_value().directory, None);

        // Unknown server falls back to first visible server.
        let (fallback, _, _, _, _) = setup(
            vec![srv_a, srv_b],
            true,
            HomeProjectSelection {
                server: Some(ServerConnectionKey::make("http://gone.example")),
                directory: Some("/old".to_owned()),
            },
        );
        assert_eq!(fallback.selection_value().server, Some(key_a));
        assert_eq!(fallback.selection_value().directory, None);
    }

    #[tokio::test]
    async fn selects_projects_respects_unhealthy_servers_and_syncs_worktrees() {
        let srv = http_server("http://127.0.0.1:4096");
        let key = ServerConnection::key(&srv);
        let (home, api, global, _, _) = setup(
            vec![srv.clone()],
            true,
            HomeProjectSelection {
                server: Some(key.clone()),
                directory: None,
            },
        );

        let ctx = home.server_context(&srv);
        ctx.sync().set(|store| {
            store.project.push(Project {
                id: "prj_alpha".to_owned(),
                worktree: "/repo/alpha".to_owned(),
                ..Project::default()
            });
            store.path.home = "/home/dev".to_owned();
        });
        ctx.projects().open("/repo/alpha");
        ctx.projects().open("/repo/beta");

        // Unhealthy server blocks selection.
        global.set_health(
            key.clone(),
            ServerHealth {
                healthy: false,
                ..Default::default()
            },
        );
        home.select_project(&srv, "/repo/alpha");
        assert_eq!(home.selection_value().directory, None);

        // Healthy server toggles selection on and off.
        global.set_health(
            key.clone(),
            ServerHealth {
                healthy: true,
                ..Default::default()
            },
        );
        home.select_project(&srv, "/repo/alpha");
        assert_eq!(
            home.selection_value().directory.as_deref(),
            Some("/repo/alpha")
        );
        assert_eq!(
            home.selected_project().map(|p| p.worktree),
            Some("/repo/alpha".to_owned())
        );

        // Worktree demand only fires when SDK is connected.
        assert!(!home.sync_selected_project_worktrees().await);
        ctx.sdk()
            .set_connection_state(ServerConnectionStatus::Connected, 0, None);
        assert!(home.sync_selected_project_worktrees().await);
        assert_eq!(
            *api.worktree_calls.lock().unwrap(),
            vec!["list:prj_alpha", "refresh:prj_alpha"]
        );

        // Clicking same project toggles selection off.
        home.select_project(&srv, "/repo/alpha");
        assert_eq!(home.selection_value().directory, None);
    }

    #[tokio::test]
    async fn adds_projects_and_opens_new_and_existing_sessions() {
        let srv = http_server("http://127.0.0.1:4096");
        let key = ServerConnection::key(&srv);
        let (home, _, _, tabs, effect_log) = setup(
            vec![srv.clone()],
            true,
            HomeProjectSelection {
                server: Some(key.clone()),
                directory: None,
            },
        );

        home.add_projects(&srv, &["/repo/first".to_owned(), "/repo/second".to_owned()]);
        assert_eq!(
            home.selection_value().directory.as_deref(),
            Some("/repo/first")
        );
        assert_eq!(
            home.new_session_project().map(|p| p.worktree),
            Some("/repo/first".to_owned())
        );

        let draft = home.open_new_session().expect("should open draft");
        assert_eq!(draft.directory, "/repo/first");
        assert_eq!(tabs.lock().unwrap().store().len(), 1);

        let session = make_session("ses_abc", "/repo/second");
        let tab = home.open_project_session(&srv, "/repo/second", &session);
        assert!(matches!(tab, Tab::Session(ref s) if s.session_id == "ses_abc"));
        assert_eq!(
            *effect_log.lock().unwrap(),
            vec!["sync:ses_abc", "remember:ses_abc"]
        );
        assert_eq!(
            home.server_context(&srv).projects().last().as_deref(),
            Some("/repo/second")
        );
    }
}
