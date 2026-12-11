//! 1:1 port of `packages/app/src/settings/search.ts`.
//!
//! Shared application services only; filtering, keyboard and result state belong to UI consumers.

use crate::runtime::i18n::language::LanguageContext;
use crate::runtime::platform::platform::PlatformKind;
use crate::runtime::react::language::{SharedLanguage, shared_language};
use crate::runtime::react::source::{ReactiveSharedSource, shared_source};
use crate::runtime::server::client::ServerConnectionStatus;
use crate::runtime::server::registry::ServerConnectionAny;
use crate::settings::controller::SettingsSearchController;
use crate::settings::search_index::{
    SettingsSearchExtension, SettingsSearchIndexInput, SettingsSearchServer,
    project_info_from_settings_project, settings_search_index,
};
use crate::settings::search_results::SettingsSearchResult;
use crate::settings::servers::inventory::{SettingsProject, SettingsServer};
use crate::settings::surface::SettingsView;
use crate::shell::commands::command::{CommandController, CommandOption};
use std::sync::{Arc, Mutex};

pub const SETTINGS_SEARCH_COMMAND_GROUP: &str = "settings.search";
pub const SETTINGS_SEARCH_FOCUS_COMMAND_ID: &str = "settings.search.focus";

/// Headless input focus/select surface matching `{ current: HTMLInputElement | undefined }`.
pub trait SettingsSearchInputTarget: Send + Sync {
    fn focus(&self, prevent_scroll: bool);
    fn select(&self);
}

/// Mutable ref handle bound by the search input view (`input` returned by `createSettingsSearchServices`).
#[derive(Clone, Default)]
pub struct SettingsSearchInputRef {
    current: Arc<Mutex<Option<Arc<dyn SettingsSearchInputTarget>>>>,
}

impl SettingsSearchInputRef {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&self, target: Arc<dyn SettingsSearchInputTarget>) {
        *self.current.lock().unwrap() = Some(target);
    }

    pub fn clear(&self) {
        *self.current.lock().unwrap() = None;
    }

    pub fn focus_and_select(&self) {
        let target = self.current.lock().unwrap().clone();
        if let Some(input) = target {
            input.focus(true);
            input.select();
        }
    }
}

/// Live server context projection resolved from `global.ensureServerCtx(server.connection)`.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingsSearchResolvedServer {
    pub status: ServerConnectionStatus,
    pub projects: Vec<SettingsProject>,
}

impl Default for SettingsSearchResolvedServer {
    fn default() -> Self {
        Self {
            status: ServerConnectionStatus::Disconnected,
            projects: Vec::new(),
        }
    }
}

impl SettingsSearchResolvedServer {
    pub fn connected(projects: Vec<SettingsProject>) -> Self {
        Self {
            status: ServerConnectionStatus::Connected,
            projects,
        }
    }
}

/// Snapshot produced by [`SettingsSearchServices::snapshot`].
#[derive(Clone)]
pub struct SettingsSearchSnapshot {
    pub language: SharedLanguage,
    pub view: SettingsView,
    pub multiple: bool,
    pub catalog: Vec<SettingsSearchResult>,
}

pub type BoolAccessorFn = Arc<dyn Fn() -> bool + Send + Sync>;
pub type ServersAccessorFn = Arc<dyn Fn() -> Vec<SettingsServer> + Send + Sync>;
pub type ResolveServerFn =
    Arc<dyn Fn(&ServerConnectionAny) -> Option<SettingsSearchResolvedServer> + Send + Sync>;
pub type ViewAccessorFn = Arc<dyn Fn() -> SettingsView + Send + Sync>;
pub type ExtensionsAccessorFn = Arc<dyn Fn() -> Vec<SettingsSearchExtension> + Send + Sync>;

/// Dependencies injected into [`create_settings_search_services`].
pub struct SettingsSearchServicesInput {
    pub language: LanguageContext,
    pub command: Arc<Mutex<CommandController>>,
    pub platform: PlatformKind,
    pub mobile: BoolAccessorFn,
    pub servers: ServersAccessorFn,
    pub resolve_server: ResolveServerFn,
    pub view: ViewAccessorFn,
    pub extensions: ExtensionsAccessorFn,
    pub search: SettingsSearchController,
}

/// Return value of [`create_settings_search_services`].
pub struct SettingsSearchServices {
    pub snapshot: ReactiveSharedSource<SettingsSearchSnapshot>,
    pub search: SettingsSearchController,
    pub input: SettingsSearchInputRef,
    pub command_registration: Option<u64>,
}

/// Shared application services for settings search (`createSettingsSearchServices`).
pub fn create_settings_search_services(
    input: SettingsSearchServicesInput,
) -> SettingsSearchServices {
    let SettingsSearchServicesInput {
        language,
        command,
        platform,
        mobile,
        servers,
        resolve_server,
        view,
        extensions,
        search,
    } = input;

    let input_ref = SettingsSearchInputRef::new();

    let snap_language = language.clone();
    let snap_view = Arc::clone(&view);
    let snap_servers = Arc::clone(&servers);
    let snap_resolve = Arc::clone(&resolve_server);
    let snap_mobile = Arc::clone(&mobile);
    let snap_extensions = Arc::clone(&extensions);

    let snapshot = shared_source(move || {
        let current_view = (snap_view)();
        let current_servers = (snap_servers)();
        let multiple = current_servers.len() > 1;

        let catalog = if matches!(current_view, SettingsView::Root { .. }) {
            let indexed_servers: Vec<SettingsSearchServer> = current_servers
                .iter()
                .map(|server| {
                    let context = server
                        .connection
                        .as_ref()
                        .and_then(|conn| (snap_resolve)(conn));
                    let connected = context
                        .as_ref()
                        .is_some_and(|ctx| ctx.status == ServerConnectionStatus::Connected);
                    let projects = context
                        .map(|ctx| {
                            ctx.projects
                                .iter()
                                .map(project_info_from_settings_project)
                                .collect()
                        })
                        .unwrap_or_default();
                    SettingsSearchServer {
                        key: server.key.as_str().to_owned(),
                        name: server.name.clone(),
                        connected,
                        projects,
                    }
                })
                .collect();
            let current_extensions = (snap_extensions)();
            settings_search_index(SettingsSearchIndexInput {
                servers: &indexed_servers,
                desktop: platform == PlatformKind::Desktop,
                browser: platform == PlatformKind::Web,
                mobile: (snap_mobile)(),
                translate: |key| snap_language.t(key, None),
                extensions: &current_extensions,
            })
        } else {
            Vec::new()
        };

        SettingsSearchSnapshot {
            language: shared_language(&snap_language),
            view: current_view,
            multiple,
            catalog,
        }
    });

    let command_registration = if matches!((view)(), SettingsView::Root { .. }) {
        let cmd_language = language.clone();
        let cmd_input = input_ref.clone();
        let reg = command.lock().unwrap().register(
            Some(SETTINGS_SEARCH_COMMAND_GROUP.to_owned()),
            Arc::new(move || {
                let focus_input = cmd_input.clone();
                vec![CommandOption {
                    id: SETTINGS_SEARCH_FOCUS_COMMAND_ID.to_owned(),
                    title: cmd_language.t("settings.search.placeholder", None),
                    keybind: Some("mod+f".to_owned()),
                    hidden: Some(true),
                    on_select: Some(Arc::new(move |_, _| {
                        focus_input.focus_and_select();
                    })),
                    ..CommandOption::default()
                }]
            }),
        );
        Some(reg)
    } else {
        None
    };

    SettingsSearchServices {
        snapshot,
        search,
        input: input_ref,
        command_registration,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase};
    use crate::runtime::server::registry::{ServerConnection, ServerConnectionKey};
    use crate::runtime::server::types::Project;
    use crate::settings::controller::{SettingsControllerHost, create_settings_controller};
    use crate::settings::surface::{SettingsRootTab, SettingsServerTab};
    use crate::shell::commands::command::CommandSource;
    use serde_json::json;
    use std::collections::{BTreeMap, HashSet};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    struct StubHost {
        view: Mutex<SettingsView>,
    }

    impl SettingsControllerHost for StubHost {
        fn view(&self) -> SettingsView {
            self.view.lock().unwrap().clone()
        }
        fn active(&self) -> bool {
            true
        }
        fn show(&self, view: SettingsView) {
            *self.view.lock().unwrap() = view;
        }
        fn multiple(&self) -> bool {
            false
        }
        fn extensions(&self) -> HashSet<String> {
            HashSet::new()
        }
        fn go_back(&self) {}
    }

    #[derive(Default)]
    struct StubInput {
        focus_calls: Mutex<Vec<bool>>,
        select_calls: AtomicUsize,
    }

    impl SettingsSearchInputTarget for StubInput {
        fn focus(&self, prevent_scroll: bool) {
            self.focus_calls.lock().unwrap().push(prevent_scroll);
        }

        fn select(&self) {
            self.select_calls.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn http_conn(url: &str) -> ServerConnectionAny {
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

    #[test]
    fn builds_root_catalog_and_registers_hidden_focus_command() {
        let language = LanguageContext::default();
        language.insert_messages([
            ("settings.search.placeholder", "Search settings"),
            ("settings.models.title", "Models"),
        ]);

        let view = Arc::new(Mutex::new(SettingsView::Root {
            tab: SettingsRootTab::General.into(),
            subtab: None,
            target: None,
            search_activation: None,
        }));
        let host = Arc::new(StubHost {
            view: Mutex::new(view.lock().unwrap().clone()),
        });
        let controller = create_settings_controller(host);
        let command = Arc::new(Mutex::new(CommandController::new()));
        let mobile = Arc::new(AtomicBool::new(false));

        let conn_local = http_conn("http://localhost:4096");
        let conn_remote = http_conn("https://build.example.test");
        let servers_list = vec![
            SettingsServer {
                key: ServerConnection::key(&conn_local),
                name: "Local server".to_owned(),
                connection: Some(conn_local.clone()),
                source: None,
            },
            SettingsServer {
                key: ServerConnectionKey::make("ssh:build"),
                name: "Build server".to_owned(),
                connection: Some(conn_remote),
                source: None,
            },
        ];

        let view_cb = Arc::clone(&view);
        let mobile_cb = Arc::clone(&mobile);
        let services = create_settings_search_services(SettingsSearchServicesInput {
            language,
            command: Arc::clone(&command),
            platform: PlatformKind::Desktop,
            mobile: Arc::new(move || mobile_cb.load(Ordering::SeqCst)),
            servers: Arc::new(move || servers_list.clone()),
            resolve_server: Arc::new(move |conn| {
                if *conn == conn_local {
                    let mut extra = BTreeMap::new();
                    extra.insert("icon".to_owned(), json!({ "color": "orange" }));
                    Some(SettingsSearchResolvedServer::connected(vec![
                        SettingsProject {
                            project: Project {
                                id: "proj_1".to_owned(),
                                worktree: "/work/redcode".to_owned(),
                                name: Some("RedCode".to_owned()),
                                extra,
                                ..Project::default()
                            },
                            expanded: false,
                        },
                    ]))
                } else {
                    Some(SettingsSearchResolvedServer {
                        status: ServerConnectionStatus::Disconnected,
                        projects: Vec::new(),
                    })
                }
            }),
            view: Arc::new(move || view_cb.lock().unwrap().clone()),
            extensions: Arc::new(Vec::new),
            search: controller.search().clone(),
        });

        let snap = services.snapshot.get_snapshot();
        assert!(snap.multiple);
        assert!(snap.catalog.iter().any(|item| item.title == "RedCode"));
        // Desktop-only setting is included; browser-only install setting is excluded.
        assert!(snap.catalog.iter().any(|item| {
            matches!(&item.view, SettingsView::Root { target: Some(t), .. } if t == "settings-pinch-zoom")
        }));
        assert!(!snap.catalog.iter().any(|item| {
            matches!(&item.view, SettingsView::Root { target: Some(t), .. } if t == "settings-install-app")
        }));

        // Command is registered for root views and focuses/selects the bound input.
        assert!(services.command_registration.is_some());
        let stub_input = Arc::new(StubInput::default());
        services.input.set(stub_input.clone());

        let registered = command.lock().unwrap().options();
        let focus_cmd = registered
            .iter()
            .find(|opt| opt.id == SETTINGS_SEARCH_FOCUS_COMMAND_ID)
            .expect("focus command registered");
        assert_eq!(focus_cmd.keybind.as_deref(), Some("mod+f"));
        assert_eq!(focus_cmd.hidden, Some(true));
        assert_eq!(focus_cmd.title, "Search settings");

        assert!(command.lock().unwrap().trigger(
            SETTINGS_SEARCH_FOCUS_COMMAND_ID,
            Some(CommandSource::Keybind),
            None
        ));
        assert_eq!(*stub_input.focus_calls.lock().unwrap(), vec![true]);
        assert_eq!(stub_input.select_calls.load(Ordering::SeqCst), 1);

        // Switching to a non-root view empties the search catalog on refresh.
        *view.lock().unwrap() = SettingsView::Server {
            server: "local".to_owned(),
            tab: SettingsServerTab::Models,
            subtab: None,
            target: None,
            search_activation: None,
        };
        services.snapshot.refresh();
        assert!(services.snapshot.get_snapshot().catalog.is_empty());
    }

    #[test]
    fn skips_command_registration_and_catalog_when_created_on_non_root_view() {
        let language = LanguageContext::default();
        let non_root = SettingsView::Server {
            server: "remote".to_owned(),
            tab: SettingsServerTab::General,
            subtab: None,
            target: None,
            search_activation: None,
        };
        let host = Arc::new(StubHost {
            view: Mutex::new(non_root.clone()),
        });
        let controller = create_settings_controller(host);
        let command = Arc::new(Mutex::new(CommandController::new()));

        let services = create_settings_search_services(SettingsSearchServicesInput {
            language,
            command: Arc::clone(&command),
            platform: PlatformKind::Web,
            mobile: Arc::new(|| false),
            servers: Arc::new(Vec::new),
            resolve_server: Arc::new(|_| None),
            view: Arc::new(move || non_root.clone()),
            extensions: Arc::new(Vec::new),
            search: controller.search().clone(),
        });

        assert!(services.command_registration.is_none());
        assert!(command.lock().unwrap().options().is_empty());
        assert!(services.snapshot.get_snapshot().catalog.is_empty());
    }
}
