//! 1:1 port of `packages/app/src/settings/controller.ts`.

use crate::settings::route::{
    SettingsExtensionTab, SettingsProjectParent, SettingsProjectTab, SettingsRootOrExtensionTab,
    SettingsRootTab, SettingsServerTab, SettingsSubtab, SettingsView, is_extension_tab,
    is_project_tab, is_root_tab, is_server_tab,
};
use crate::settings::state::{SettingsState, settings_state};
pub use crate::settings::surface::SettingsSearchState;
use std::collections::HashSet;
use std::sync::Arc;

/// Host contract consumed by [`create_settings_controller`].
pub trait SettingsControllerHost: Send + Sync {
    fn view(&self) -> SettingsView;
    fn active(&self) -> bool;
    fn show(&self, view: SettingsView);
    fn multiple(&self) -> bool;
    fn extensions(&self) -> HashSet<String>;
    fn go_back(&self);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenProjectInput {
    pub server: String,
    pub project: String,
    pub tab: Option<SettingsProjectTab>,
}

fn with_target(view: SettingsView, target: Option<String>) -> SettingsView {
    match view {
        SettingsView::Root {
            tab,
            subtab,
            search_activation,
            ..
        } => SettingsView::Root {
            tab,
            subtab,
            target,
            search_activation,
        },
        SettingsView::Server {
            server,
            tab,
            subtab,
            search_activation,
            ..
        } => SettingsView::Server {
            server,
            tab,
            subtab,
            target,
            search_activation,
        },
        SettingsView::Project {
            server,
            project,
            tab,
            parent,
            subtab,
            search_activation,
            ..
        } => SettingsView::Project {
            server,
            project,
            tab,
            parent,
            subtab,
            target,
            search_activation,
        },
    }
}

fn with_search_activation(view: SettingsView, activation: u64) -> SettingsView {
    match view {
        SettingsView::Root {
            tab,
            subtab,
            target,
            ..
        } => SettingsView::Root {
            tab,
            subtab,
            target,
            search_activation: Some(activation),
        },
        SettingsView::Server {
            server,
            tab,
            subtab,
            target,
            ..
        } => SettingsView::Server {
            server,
            tab,
            subtab,
            target,
            search_activation: Some(activation),
        },
        SettingsView::Project {
            server,
            project,
            tab,
            parent,
            subtab,
            target,
            ..
        } => SettingsView::Project {
            server,
            project,
            tab,
            parent,
            subtab,
            target,
            search_activation: Some(activation),
        },
    }
}

fn with_subtab_and_no_target(view: SettingsView, subtab: Option<SettingsSubtab>) -> SettingsView {
    match view {
        SettingsView::Root {
            tab,
            search_activation,
            ..
        } => SettingsView::Root {
            tab,
            subtab,
            target: None,
            search_activation,
        },
        SettingsView::Server {
            server,
            tab,
            search_activation,
            ..
        } => SettingsView::Server {
            server,
            tab,
            subtab,
            target: None,
            search_activation,
        },
        SettingsView::Project {
            server,
            project,
            tab,
            parent,
            search_activation,
            ..
        } => SettingsView::Project {
            server,
            project,
            tab,
            parent,
            subtab,
            target: None,
            search_activation,
        },
    }
}

/// Search sub-controller exposed on [`SettingsController`].
#[derive(Clone)]
pub struct SettingsSearchController {
    source: SettingsState<SettingsSearchState>,
    host: Arc<dyn SettingsControllerHost>,
}

impl SettingsSearchController {
    pub fn source(&self) -> &SettingsState<SettingsSearchState> {
        &self.source
    }

    pub fn state(&self) -> SettingsSearchState {
        self.source.get_snapshot()
    }

    pub fn input(&self, query: impl Into<String>) {
        let query = query.into();
        let trimmed = query.trim();
        let current = self.source.get_snapshot();
        let origin = if trimmed.is_empty() {
            None
        } else if current.query.trim().is_empty() {
            Some(with_target(self.host.view(), None))
        } else {
            current.origin
        };
        let selected = if trimmed.is_empty() {
            String::new()
        } else {
            current.selected
        };

        self.source.update(|state| {
            state.query = query;
            state.origin = origin;
            state.selected = selected;
            state.highlighted.clear();
            state.scroll_top = 0;
            state.expanded = true;
        });
    }

    pub fn expand(&self) {
        self.source.update(|state| {
            state.expanded = true;
        });
    }

    pub fn highlight(&self, highlighted: impl Into<String>) {
        let highlighted = highlighted.into();
        self.source.update(|state| {
            state.highlighted = highlighted;
        });
    }

    pub fn scroll(&self, scroll_top: i64) {
        self.source.update(|state| {
            state.scroll_top = scroll_top;
        });
    }

    pub fn open(&self, destination: SettingsView, id: impl Into<String>) {
        let id = id.into();
        let activation = self.source.get_snapshot().activation + 1;
        self.host
            .show(with_search_activation(destination, activation));
        self.source.update(|state| {
            state.selected = id.clone();
            state.highlighted = id;
            state.expanded = false;
            state.activation = activation;
        });
    }

    pub fn clear(&self) {
        self.source.update(|state| {
            state.query.clear();
            state.selected.clear();
            state.highlighted.clear();
            state.scroll_top = 0;
            state.origin = None;
            state.expanded = true;
        });
    }

    pub fn back(&self) -> bool {
        let state = self.source.get_snapshot();
        if state.query.trim().is_empty() || state.selected.is_empty() {
            return false;
        }
        let Some(origin) = state.origin else {
            return false;
        };
        self.host.show(origin);
        self.source.update(|next| {
            next.selected.clear();
            next.expanded = true;
        });
        true
    }
}

/// Settings navigation and search controller returned by [`create_settings_controller`].
#[derive(Clone)]
pub struct SettingsController {
    search: SettingsSearchController,
    host: Arc<dyn SettingsControllerHost>,
}

impl SettingsController {
    pub fn search(&self) -> &SettingsSearchController {
        &self.search
    }

    pub fn open(&self, tab: Option<SettingsRootOrExtensionTab>) {
        self.host.show(SettingsView::Root {
            tab: tab.unwrap_or_else(|| SettingsRootTab::General.into()),
            subtab: None,
            target: None,
            search_activation: None,
        });
    }

    pub fn open_server(&self, server: impl Into<String>, tab: Option<SettingsServerTab>) {
        self.host.show(SettingsView::Server {
            server: server.into(),
            tab: tab.unwrap_or(SettingsServerTab::General),
            subtab: None,
            target: None,
            search_activation: None,
        });
    }

    pub fn replace_server(&self, server: impl Into<String>, tab: Option<SettingsServerTab>) {
        self.open_server(server, tab);
    }

    pub fn open_project(&self, input: OpenProjectInput) {
        self.host.show(SettingsView::Project {
            server: input.server,
            project: input.project,
            parent: if self.host.multiple() {
                SettingsProjectParent::Server
            } else {
                SettingsProjectParent::Root
            },
            tab: input.tab.unwrap_or(SettingsProjectTab::General),
            subtab: None,
            target: None,
            search_activation: None,
        });
    }

    pub fn select(&self, tab: &str) {
        let current = self.host.view();
        let next = match current {
            SettingsView::Root {
                tab: existing_tab,
                subtab,
                target,
                search_activation,
            } => {
                let next_tab = if is_root_tab(tab) {
                    SettingsRootTab::parse(tab)
                        .map(SettingsRootOrExtensionTab::Root)
                        .unwrap_or(existing_tab)
                } else if is_extension_tab(tab, &self.host.extensions()) {
                    SettingsRootOrExtensionTab::Extension(SettingsExtensionTab(tab.to_owned()))
                } else {
                    existing_tab
                };
                SettingsView::Root {
                    tab: next_tab,
                    subtab,
                    target,
                    search_activation,
                }
            }
            SettingsView::Server {
                server,
                tab: existing_tab,
                subtab,
                target,
                search_activation,
            } => {
                let next_tab = if is_server_tab(tab) {
                    SettingsServerTab::parse(tab).unwrap_or(existing_tab)
                } else {
                    existing_tab
                };
                SettingsView::Server {
                    server,
                    tab: next_tab,
                    subtab,
                    target,
                    search_activation,
                }
            }
            SettingsView::Project {
                server,
                project,
                tab: existing_tab,
                parent,
                subtab,
                target,
                search_activation,
            } => {
                let next_tab = if is_project_tab(tab) {
                    SettingsProjectTab::parse(tab).unwrap_or(existing_tab)
                } else {
                    existing_tab
                };
                SettingsView::Project {
                    server,
                    project,
                    tab: next_tab,
                    parent,
                    subtab,
                    target,
                    search_activation,
                }
            }
        };

        self.host.show(with_subtab_and_no_target(next, None));
    }

    pub fn subtab(&self, subtab: Option<SettingsSubtab>) {
        self.host
            .show(with_subtab_and_no_target(self.host.view(), subtab));
    }

    pub fn back(&self) {
        let current = self.host.view();
        match current {
            SettingsView::Root { .. } => self.host.go_back(),
            SettingsView::Server { .. } => self.host.show(SettingsView::Root {
                tab: SettingsRootTab::General.into(),
                subtab: None,
                target: None,
                search_activation: None,
            }),
            SettingsView::Project {
                parent: SettingsProjectParent::Root,
                ..
            } => self.host.show(SettingsView::Root {
                tab: SettingsRootTab::Projects.into(),
                subtab: None,
                target: None,
                search_activation: None,
            }),
            SettingsView::Project {
                server,
                parent: SettingsProjectParent::Server,
                ..
            } => self.host.show(SettingsView::Server {
                server,
                tab: SettingsServerTab::Projects,
                subtab: None,
                target: None,
                search_activation: None,
            }),
        }
    }

    pub fn close(&self) {
        if self.host.active() {
            self.host.go_back();
        }
    }
}

pub fn create_settings_controller(host: Arc<dyn SettingsControllerHost>) -> SettingsController {
    let search = settings_state(SettingsSearchState {
        query: String::new(),
        origin: None,
        selected: String::new(),
        highlighted: String::new(),
        scroll_top: 0,
        activation: 0,
        expanded: true,
    });

    SettingsController {
        search: SettingsSearchController {
            source: search,
            host: Arc::clone(&host),
        },
        host,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct StubHost {
        view: Mutex<SettingsView>,
        active: Mutex<bool>,
        multiple: Mutex<bool>,
        extensions: Mutex<HashSet<String>>,
        shown: Mutex<Vec<SettingsView>>,
        back_calls: Mutex<usize>,
    }

    impl StubHost {
        fn new(view: SettingsView) -> Arc<Self> {
            Arc::new(Self {
                view: Mutex::new(view),
                active: Mutex::new(true),
                multiple: Mutex::new(false),
                extensions: Mutex::new(HashSet::new()),
                shown: Mutex::new(Vec::new()),
                back_calls: Mutex::new(0),
            })
        }
    }

    impl SettingsControllerHost for StubHost {
        fn view(&self) -> SettingsView {
            self.view.lock().unwrap().clone()
        }

        fn active(&self) -> bool {
            *self.active.lock().unwrap()
        }

        fn show(&self, view: SettingsView) {
            *self.view.lock().unwrap() = view.clone();
            self.shown.lock().unwrap().push(view);
        }

        fn multiple(&self) -> bool {
            *self.multiple.lock().unwrap()
        }

        fn extensions(&self) -> HashSet<String> {
            self.extensions.lock().unwrap().clone()
        }

        fn go_back(&self) {
            *self.back_calls.lock().unwrap() += 1;
        }
    }

    fn root_view(tab: SettingsRootTab) -> SettingsView {
        SettingsView::Root {
            tab: tab.into(),
            subtab: None,
            target: None,
            search_activation: None,
        }
    }

    #[test]
    fn search_tracks_origin_activation_clear_and_back() {
        let host = StubHost::new(SettingsView::Root {
            tab: SettingsRootTab::Appearance.into(),
            subtab: None,
            target: Some("font-size".to_owned()),
            search_activation: None,
        });
        let controller = create_settings_controller(host.clone());

        assert_eq!(controller.search().state(), SettingsSearchState::default());
        assert!(!controller.search().back());

        // First non-blank query captures origin with target cleared.
        controller.search().input("models");
        let after_first = controller.search().state();
        assert_eq!(after_first.query, "models");
        assert_eq!(after_first.origin, Some(root_view(SettingsRootTab::Appearance)));
        assert!(after_first.expanded);

        // Refining the query keeps the original origin and clears highlight/scroll.
        controller.search().highlight("item-1");
        controller.search().scroll(120);
        *host.view.lock().unwrap() = root_view(SettingsRootTab::General);
        controller.search().input("models list");
        let after_second = controller.search().state();
        assert_eq!(after_second.origin, Some(root_view(SettingsRootTab::Appearance)));
        assert_eq!(after_second.highlighted, "");
        assert_eq!(after_second.scroll_top, 0);

        // Opening a search result increments activation and passes it through host.show.
        controller
            .search()
            .open(root_view(SettingsRootTab::Models), "models.list");
        let after_open = controller.search().state();
        assert_eq!(after_open.selected, "models.list");
        assert_eq!(after_open.highlighted, "models.list");
        assert!(!after_open.expanded);
        assert_eq!(after_open.activation, 1);
        assert_eq!(
            host.view(),
            SettingsView::Root {
                tab: SettingsRootTab::Models.into(),
                subtab: None,
                target: None,
                search_activation: Some(1),
            }
        );

        // Back restores origin and re-expands search.
        assert!(controller.search().back());
        assert_eq!(host.view(), root_view(SettingsRootTab::Appearance));
        assert_eq!(controller.search().state().selected, "");
        assert!(controller.search().state().expanded);

        // Calling back again returns false once selected is empty.
        assert!(!controller.search().back());

        // Whitespace-only query clears origin and selected.
        controller.search().open(root_view(SettingsRootTab::Voice), "voice.mic");
        controller.search().expand();
        assert!(controller.search().state().expanded);
        controller.search().input("   ");
        assert_eq!(controller.search().state().origin, None);
        assert_eq!(controller.search().state().selected, "");

        // Clear resets fields while keeping monotonic activation counter.
        controller.search().input("fonts");
        controller.search().clear();
        let cleared = controller.search().state();
        assert_eq!(cleared.query, "");
        assert_eq!(cleared.origin, None);
        assert_eq!(cleared.activation, 2);
        assert!(cleared.expanded);
    }

    #[test]
    fn navigation_handles_root_server_project_extensions_subtab_back_and_close() {
        let host = StubHost::new(root_view(SettingsRootTab::General));
        host.extensions
            .lock()
            .unwrap()
            .insert("ext-browser".to_owned());
        let controller = create_settings_controller(host.clone());

        // Root open defaults to general and supports extension tabs.
        controller.open(None);
        assert_eq!(host.view(), root_view(SettingsRootTab::General));

        controller.select("ext-browser");
        assert_eq!(
            host.view(),
            SettingsView::Root {
                tab: SettingsRootOrExtensionTab::Extension(SettingsExtensionTab(
                    "ext-browser".to_owned(),
                )),
                subtab: None,
                target: None,
                search_activation: None,
            }
        );

        // Invalid tab keeps current tab while still clearing subtab and target.
        *host.view.lock().unwrap() = SettingsView::Root {
            tab: SettingsRootTab::Extensions.into(),
            subtab: Some(SettingsSubtab::Plugins),
            target: Some("row".to_owned()),
            search_activation: Some(4),
        };
        controller.select("unknown-tab");
        assert_eq!(
            host.view(),
            SettingsView::Root {
                tab: SettingsRootTab::Extensions.into(),
                subtab: None,
                target: None,
                search_activation: Some(4),
            }
        );

        // Subtab updates subtab and clears target.
        controller.subtab(Some(SettingsSubtab::Mcps));
        assert_eq!(
            host.view(),
            SettingsView::Root {
                tab: SettingsRootTab::Extensions.into(),
                subtab: Some(SettingsSubtab::Mcps),
                target: None,
                search_activation: Some(4),
            }
        );

        // Root back delegates to host.go_back.
        controller.back();
        assert_eq!(*host.back_calls.lock().unwrap(), 1);

        // Server view selection and back to root general.
        controller.open_server("remote", Some(SettingsServerTab::Models));
        controller.select("extensions");
        assert_eq!(
            host.view(),
            SettingsView::Server {
                server: "remote".to_owned(),
                tab: SettingsServerTab::Extensions,
                subtab: None,
                target: None,
                search_activation: None,
            }
        );
        controller.back();
        assert_eq!(host.view(), root_view(SettingsRootTab::General));

        // Project parent depends on host.multiple().
        controller.open_project(OpenProjectInput {
            server: "local".to_owned(),
            project: "/repo".to_owned(),
            tab: None,
        });
        assert_eq!(
            host.view(),
            SettingsView::Project {
                server: "local".to_owned(),
                project: "/repo".to_owned(),
                tab: SettingsProjectTab::General,
                parent: SettingsProjectParent::Root,
                subtab: None,
                target: None,
                search_activation: None,
            }
        );
        controller.select("workspaces");
        assert_eq!(
            host.view(),
            SettingsView::Project {
                server: "local".to_owned(),
                project: "/repo".to_owned(),
                tab: SettingsProjectTab::Workspaces,
                parent: SettingsProjectParent::Root,
                subtab: None,
                target: None,
                search_activation: None,
            }
        );
        controller.back();
        assert_eq!(host.view(), root_view(SettingsRootTab::Projects));

        // Multiple servers: project back goes to server projects tab.
        *host.multiple.lock().unwrap() = true;
        controller.open_project(OpenProjectInput {
            server: "wsl:Debian".to_owned(),
            project: "/work".to_owned(),
            tab: Some(SettingsProjectTab::Extensions),
        });
        controller.back();
        assert_eq!(
            host.view(),
            SettingsView::Server {
                server: "wsl:Debian".to_owned(),
                tab: SettingsServerTab::Projects,
                subtab: None,
                target: None,
                search_activation: None,
            }
        );

        // replace_server opens server view.
        controller.replace_server("wsl:Ubuntu", None);
        assert_eq!(
            host.view(),
            SettingsView::Server {
                server: "wsl:Ubuntu".to_owned(),
                tab: SettingsServerTab::General,
                subtab: None,
                target: None,
                search_activation: None,
            }
        );

        // close only calls go_back when active.
        *host.active.lock().unwrap() = false;
        controller.close();
        assert_eq!(*host.back_calls.lock().unwrap(), 1);
        *host.active.lock().unwrap() = true;
        controller.close();
        assert_eq!(*host.back_calls.lock().unwrap(), 2);
        assert!(!host.shown.lock().unwrap().is_empty());
    }
}
