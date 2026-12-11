//! 1:1 port of `packages/app/src/shell/navigation/view.ts`.

use crate::gui_extensions::sdk::registries::ProjectMenuItem;
use crate::home::projects::file_manager::{FileManagerOs, file_manager_app};
use crate::runtime::platform::platform::{DesktopOS, PlatformContext, PlatformKind};
use crate::runtime::react::language::{SharedLanguage, shared_language};
use crate::runtime::server::registry::{
    ServerConnection, ServerConnectionAny, ServerConnectionKey, server_name,
};
use crate::runtime::server::types::VcsInfo;
use crate::schema::location;
use crate::shell::commands::command::CommandController;
use crate::shell::navigation::controller::{NavigationController, NavigationProjectItem};
use crate::shell::navigation::model::{NavigationTree, SessionStatus};
use std::collections::BTreeMap;

/// Command ids snapshotted into [`NavigationView::keybinds`].
pub const NAVIGATION_VIEW_KEYBIND_IDS: [&str; 5] = [
    "home.toggle",
    "tab.new",
    "command.palette",
    "agents.open",
    "settings.open",
];

/// Section ids snapshotted into [`NavigationView::sections`].
pub const NAVIGATION_VIEW_SECTION_IDS: [&str; 6] = [
    "pinned",
    "projects",
    "recents",
    "attention",
    "working",
    "other",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NavigationRouteView {
    pub home: bool,
    pub agents: bool,
    pub settings: bool,
    pub servers: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NavigationCurrentView {
    pub session: Option<String>,
    pub project: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NavigationProjectView {
    pub unseen: usize,
    pub showing_all: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NavigationSessionView {
    pub status: Option<SessionStatus>,
    pub since: Option<u64>,
    pub unread: bool,
    pub pinned: bool,
    pub hidden: bool,
    pub vcs: Option<VcsInfo>,
}

/// Optional host lookups for fields bridged from sibling server/project services
/// (`navigation.context()?.data.location.vcs.info` and `navigation.project.actions.canReveal`).
pub type NavigationVcsLookup<'a> = &'a dyn Fn(&location::Ref) -> Option<VcsInfo>;
pub type NavigationCanRevealFn<'a> = &'a dyn Fn(&ServerConnectionAny) -> bool;

#[derive(Default)]
pub struct NavigationViewOptions<'a> {
    pub vcs_info: Option<NavigationVcsLookup<'a>>,
    pub can_reveal: Option<NavigationCanRevealFn<'a>>,
}

/// Immutable navigation snapshot captured at the reactive service boundary (`NavigationView`).
#[derive(Clone)]
pub struct NavigationView {
    pub language: SharedLanguage,
    pub mobile: bool,
    pub opened: bool,
    pub width: f64,
    pub gap: f64,
    pub count: usize,
    pub server: Option<ServerConnectionAny>,
    pub server_key: Option<ServerConnectionKey>,
    pub server_name: String,
    pub route: NavigationRouteView,
    pub keybinds: BTreeMap<String, Vec<String>>,
    pub current: NavigationCurrentView,
    pub query: String,
    pub sections: BTreeMap<String, bool>,
    pub tree: NavigationTree<NavigationProjectItem>,
    pub projects: BTreeMap<String, NavigationProjectView>,
    pub sessions: BTreeMap<String, NavigationSessionView>,
    pub contributions: Vec<ProjectMenuItem>,
    pub can_reveal: bool,
    pub reveal_label: String,
}

fn platform_file_manager_os(platform: &PlatformContext) -> FileManagerOs {
    match platform.platform() {
        PlatformKind::Desktop => match platform.os() {
            Some(DesktopOS::Macos) => FileManagerOs::Macos,
            Some(DesktopOS::Windows) => FileManagerOs::Windows,
            Some(DesktopOS::Linux) => FileManagerOs::Linux,
            None => FileManagerOs::Unknown,
        },
        PlatformKind::Web => FileManagerOs::Unknown,
    }
}

/// Capture reactive services at their owning boundary; views only read this snapshot (`navigationView`).
pub fn navigation_view(
    navigation: &NavigationController,
    command: &CommandController,
    contributions: &[ProjectMenuItem],
    platform: &PlatformContext,
    gap: f64,
) -> NavigationView {
    navigation_view_with(
        navigation,
        command,
        contributions,
        platform,
        gap,
        NavigationViewOptions::default(),
    )
}

/// Captures [`NavigationView`] with optional VCS and reveal-capability overrides.
pub fn navigation_view_with(
    navigation: &NavigationController,
    command: &CommandController,
    contributions: &[ProjectMenuItem],
    platform: &PlatformContext,
    gap: f64,
    options: NavigationViewOptions<'_>,
) -> NavigationView {
    let tree = navigation.tree();
    let server = navigation.server();
    let name = server_name(server.as_ref(), false);

    let keybinds = NAVIGATION_VIEW_KEYBIND_IDS
        .iter()
        .map(|&id| (id.to_owned(), command.keybind_parts(id)))
        .collect();

    let sections = NAVIGATION_VIEW_SECTION_IDS
        .iter()
        .map(|&id| (id.to_owned(), navigation.section_open(id)))
        .collect();

    let projects = tree
        .projects
        .iter()
        .map(|item| {
            (
                item.key.clone(),
                NavigationProjectView {
                    unseen: navigation.project_unseen(&item.project),
                    showing_all: navigation.project_showing_all(&item.key),
                },
            )
        })
        .collect();

    let has_context = navigation.context().is_some();
    let statuses = navigation.statuses();
    let mut sessions = BTreeMap::new();
    let all_sessions = tree
        .pinned
        .iter()
        .chain(tree.projects.iter().flat_map(|item| item.sessions.iter()))
        .chain(tree.recents.iter())
        .chain(tree.activity.iter().flat_map(|item| item.items.iter()));

    for entry in all_sessions {
        let id = entry.session.id.as_str();
        let vcs = if has_context {
            options
                .vcs_info
                .and_then(|lookup| lookup(&entry.session.location))
        } else {
            None
        };
        sessions.insert(
            id.to_owned(),
            NavigationSessionView {
                status: statuses.get(id).copied(),
                since: navigation.session_since(id),
                unread: navigation.session_unread(id),
                pinned: navigation.session_pinned(id),
                hidden: navigation.session_hidden(id),
                vcs,
            },
        );
    }

    let can_reveal = server.as_ref().is_some_and(|conn| match options.can_reveal {
        Some(predicate) => predicate(conn),
        None => {
            platform.is_desktop()
                && platform.reveal_path.is_some()
                && ServerConnection::local(Some(conn))
        }
    });

    let reveal_label = navigation
        .language()
        .t(file_manager_app(platform_file_manager_os(platform)).action_label, None);

    NavigationView {
        language: shared_language(navigation.language()),
        mobile: navigation.mobile(),
        opened: navigation.panel_opened(),
        width: navigation.panel_width(),
        gap,
        count: navigation.background().len(),
        server_key: server.as_ref().map(ServerConnection::key),
        server,
        server_name: name,
        route: NavigationRouteView {
            home: navigation.is_route_home(),
            agents: navigation.is_route_agents(),
            settings: navigation.is_route_settings(),
            servers: navigation.is_route_servers(),
        },
        keybinds,
        current: NavigationCurrentView {
            session: navigation.current_session(),
            project: navigation.current_project(),
        },
        query: navigation.filter_value(),
        sections,
        tree,
        projects,
        sessions,
        contributions: contributions.to_vec(),
        can_reveal,
        reveal_label,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::i18n::language::LanguageContext;
    use crate::runtime::platform::platform::PickerPaths;
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase};
    use crate::runtime::server::registry::{
        ServerSidecar, ServersRegistryOptions, create_servers_registry,
    };
    use crate::runtime::server::runtime::{EnrichedProject, GlobalRuntime, GlobalRuntimeConfig};
    use crate::runtime::server::types::Project;
    use crate::schema::{money, project, schema, session, token_usage};
    use crate::settings::model::{SettingsModel, SettingsProviderProps};
    use crate::settings::route::{SettingsRootTab, SettingsView};
    use crate::settings::surface::SettingsSurfaceState;
    use crate::shell::commands::command::CommandOption;
    use crate::shell::navigation::controller::{
        NavigationControllerInput, NavigationHost, NavigationServerCtx,
        create_navigation_controller,
    };
    use crate::shell::state::layout::{LayoutController, LayoutRoute, initial_layout};
    use crate::shell::tabs::tabs::TabsController;
    use std::sync::atomic::AtomicBool;
    use std::sync::{Arc, Mutex};

    struct TestHost {
        ctx: NavigationServerCtx,
        sessions: Vec<session::Info>,
        active: Vec<String>,
        unseen: usize,
    }

    impl NavigationHost for TestHost {
        fn server_ctx(&self, _server: &ServerConnectionKey) -> Option<NavigationServerCtx> {
            Some(self.ctx.clone())
        }

        fn sessions(&self, _server: &ServerConnectionKey) -> Vec<session::Info> {
            self.sessions.clone()
        }

        fn session_get(
            &self,
            _server: &ServerConnectionKey,
            session_id: &str,
        ) -> Option<session::Info> {
            self.sessions
                .iter()
                .find(|s| s.id.as_str() == session_id)
                .cloned()
        }

        fn active_sessions(&self, _server: &ServerConnectionKey) -> Vec<String> {
            self.active.clone()
        }

        fn unseen_project_count(
            &self,
            _server: &ServerConnectionAny,
            _project: &EnrichedProject,
        ) -> usize {
            self.unseen
        }

        fn now_ms(&self) -> u64 {
            12_345
        }
    }

    fn sample_session(id: &str, dir: &str, updated: i64) -> session::Info {
        session::Info {
            id: session::ID::parse(id).unwrap(),
            parent_id: None,
            fork: None,
            project_id: project::ID::new("prj_1"),
            agent: None,
            model: None,
            cost: money::USD::ZERO,
            tokens: token_usage::Info::default(),
            outcome: None,
            time: session::Time {
                created: schema::DateTimeUtcFromMillis(updated),
                updated: schema::DateTimeUtcFromMillis(updated),
                idle: None,
                viewed: None,
                archived: None,
            },
            title: Some(format!("Session {id}")),
            share: None,
            location: location::Ref {
                directory: schema::AbsolutePath::new(dir),
                workspace_id: None,
            },
            subpath: None,
            metadata: None,
            permissions: None,
            revert: None,
        }
    }

    fn build_controller(
        server: ServerConnectionAny,
        route: LayoutRoute,
        settings_view: SettingsView,
    ) -> (NavigationController, Arc<Mutex<CommandController>>) {
        let language = LanguageContext::default();
        language.insert_messages([
            ("common.close", "Close"),
            ("session.header.reveal.finder", "Reveal in Finder"),
            ("session.header.reveal.fileExplorer", "Reveal in File Explorer"),
            (
                "session.header.reveal.containingFolder",
                "Reveal in Containing Folder",
            ),
        ]);

        let servers = Arc::new(create_servers_registry(ServersRegistryOptions {
            canonical_local_server: None,
            servers: vec![server.clone()],
            initial_state: Default::default(),
            hydrated: true,
        }));
        let global = GlobalRuntime::new(GlobalRuntimeConfig {
            owner_id: Some(1),
            servers: Arc::clone(&servers),
            language: language.clone(),
            timeline_detail: None,
            platform_kind: PlatformKind::Desktop,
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

        let server_ctx = global.ensure_server_ctx(&server);
        server_ctx.sync().set(|store| {
            store.project.push(Project {
                id: "prj_1".to_owned(),
                worktree: "/repo/app".to_owned(),
                name: Some("App".to_owned()),
                ..Project::default()
            });
        });
        server_ctx.projects().open("/repo/app");

        let nav_ctx = NavigationServerCtx::from(&server_ctx);
        let sess = sample_session("ses_1", "/repo/app", 1_000);
        let host = Arc::new(TestHost {
            ctx: nav_ctx,
            sessions: vec![sess],
            active: vec!["ses_1".to_owned()],
            unseen: 3,
        });

        let layout = Arc::new(Mutex::new(LayoutController::new(initial_layout(Some(
            ServerConnection::key(&server),
        )))));
        let tabs = Arc::new(Mutex::new(TabsController::new()));
        let command = Arc::new(Mutex::new(CommandController::new()));
        command.lock().unwrap().register(
            None,
            Arc::new(|| {
                vec![
                    CommandOption {
                        id: "home.toggle".to_owned(),
                        title: "Home".to_owned(),
                        keybind: Some("mod+h".to_owned()),
                        ..Default::default()
                    },
                    CommandOption {
                        id: "tab.new".to_owned(),
                        title: "New tab".to_owned(),
                        keybind: Some("mod+t".to_owned()),
                        ..Default::default()
                    },
                    CommandOption {
                        id: "settings.open".to_owned(),
                        title: "Settings".to_owned(),
                        keybind: Some("mod+comma".to_owned()),
                        ..Default::default()
                    },
                ]
            }),
        );

        let settings = SettingsModel::new(SettingsProviderProps::default());
        let surface = SettingsSurfaceState {
            view: settings_view,
            ..Default::default()
        };

        let nav = create_navigation_controller(NavigationControllerInput {
            layout,
            servers,
            tabs,
            command: Arc::clone(&command),
            language,
            settings,
            settings_surface: Arc::new(Mutex::new(surface)),
            route: Arc::new(Mutex::new(route)),
            mobile: Arc::new(AtomicBool::new(false)),
            host,
        });

        (nav, command)
    }

    #[test]
    fn snapshots_navigation_state_routes_keybinds_projects_sessions_and_reveal() {
        let local_server = ServerConnectionAny::Sidecar(ServerSidecar {
            variant: "base".to_owned(),
            http: ServerHttpBase {
                url: "http://127.0.0.1:4096".to_owned(),
                password: None,
            },
            display_name: Some("Local".to_owned()),
            label: None,
        });

        let (nav, command) = build_controller(
            local_server.clone(),
            LayoutRoute::Session {
                server: ServerConnection::key(&local_server),
                session_id: "ses_1".to_owned(),
            },
            SettingsView::Root {
                tab: SettingsRootTab::General.into(),
                subtab: None,
                target: None,
                search_activation: None,
            },
        );
        nav.filter_set("app");
        nav.session_toggle_pin("ses_1");
        let project_key = nav.key("/repo/app");
        nav.project_show_all(project_key.clone(), true);

        let mut desktop = PlatformContext::desktop(
            "win-1",
            Some(DesktopOS::Macos),
            Arc::new(|_| Box::pin(async { PickerPaths::None })),
        );
        desktop.reveal_path = Some(Arc::new(|_| Box::pin(async { true })));

        let contributions = vec![ProjectMenuItem {
            id: "ext.open".to_owned(),
            title: "Open in IDE".to_owned(),
            order: Some(1),
            run: Arc::new(|_, _| {}),
        }];

        let vcs_lookup = |loc: &location::Ref| {
            (loc.directory.as_str() == "/repo/app").then(|| VcsInfo {
                branch: Some("main".to_owned()),
                default_branch: Some("main".to_owned()),
            })
        };

        let view = navigation_view_with(
            &nav,
            &command.lock().unwrap(),
            &contributions,
            &desktop,
            12.0,
            NavigationViewOptions {
                vcs_info: Some(&vcs_lookup),
                can_reveal: None,
            },
        );

        assert_eq!(view.language.close, "Close");
        assert!(!view.mobile);
        assert_eq!(view.gap, 12.0);
        assert_eq!(view.count, 1);
        assert_eq!(view.server_name, "Local");
        assert_eq!(
            view.server_key.as_ref().map(|k| k.as_str()),
            Some("sidecar")
        );
        assert_eq!(view.query, "app");
        assert_eq!(view.current.session.as_deref(), Some("ses_1"));
        assert_eq!(view.current.project.as_deref(), Some(project_key.as_str()));

        assert_eq!(view.keybinds.len(), 5);
        assert!(!view.keybinds["command.palette"].is_empty());
        assert!(!view.keybinds["agents.open"].is_empty());
        assert_eq!(view.sections.len(), 6);

        let proj_view = view.projects.get(&project_key).expect("project entry");
        assert_eq!(proj_view.unseen, 3);
        assert!(proj_view.showing_all);

        let sess_view = view.sessions.get("ses_1").expect("session entry");
        assert_eq!(sess_view.status, Some(SessionStatus::Working));
        assert_eq!(sess_view.since, Some(12_345));
        assert!(sess_view.pinned);
        assert!(!sess_view.hidden);
        assert_eq!(
            sess_view.vcs.as_ref().and_then(|v| v.branch.as_deref()),
            Some("main")
        );

        assert_eq!(view.contributions.len(), 1);
        assert!(view.can_reveal);
        assert_eq!(view.reveal_label, "Reveal in Finder");

        nav.dispose();
    }

    #[test]
    fn maps_web_and_remote_server_reveal_and_servers_route_correctly() {
        let remote = ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_owned(),
            http: ServerHttpBase {
                url: "https://remote.example".to_owned(),
                password: None,
            },
            display_name: None,
            label: None,
        });

        let (nav, command) = build_controller(
            remote,
            LayoutRoute::Settings,
            SettingsView::Root {
                tab: SettingsRootTab::Servers.into(),
                subtab: None,
                target: None,
                search_activation: None,
            },
        );

        let web_view = navigation_view(&nav, &command.lock().unwrap(), &[], &PlatformContext::web(), 0.0);
        assert_eq!(web_view.server_name, "remote.example");
        assert!(web_view.route.settings);
        assert!(web_view.route.servers);
        assert!(!web_view.route.home);
        assert!(!web_view.route.agents);
        assert!(!web_view.can_reveal);
        assert_eq!(web_view.reveal_label, "Reveal in Containing Folder");

        let mut windows_desktop = PlatformContext::desktop(
            "win-2",
            Some(DesktopOS::Windows),
            Arc::new(|_| Box::pin(async { PickerPaths::None })),
        );
        windows_desktop.reveal_path = Some(Arc::new(|_| Box::pin(async { true })));
        let win_view = navigation_view(&nav, &command.lock().unwrap(), &[], &windows_desktop, 8.0);
        assert!(!win_view.can_reveal);
        assert_eq!(win_view.reveal_label, "Reveal in File Explorer");

        nav.dispose();
    }
}
