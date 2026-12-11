//! 1:1 port of `packages/app/src/settings/surface.tsx`.
//!
//! Headless settings surface context/controller coordinating route-backed `SettingsView`
//! parsing, navigation with transient reveal state, `SettingsController` delegation,
//! mirrored search store updates, and focus capture/restoration on close (Rule 6: no DOM/JSX).

use crate::runtime::extension::settings_pages::SettingsPages;
use crate::settings::controller::{
    OpenProjectInput, SettingsController, SettingsControllerHost, SettingsSearchController,
    create_settings_controller,
};
pub use crate::settings::route::{
    SettingsExtensionTab, SettingsHostView, SettingsProjectParent, SettingsProjectTab,
    SettingsRootOrExtensionTab, SettingsRootTab, SettingsServerTab, SettingsSubtab,
    SettingsTransientView, SettingsView,
};
use crate::settings::route::{parse_settings_view, settings_view_url};
use crate::settings::servers::inventory::SettingsServer;
use crate::settings::state::UnsubscribeFn;
use crate::shell::commands::command::CommandController;
use crate::shell::state::layout::LayoutRoute;
use crate::ui::context::helper::{SimpleContext, create_simple_context};
use anyhow::Result;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

pub const SETTINGS_SURFACE_CONTEXT_NAME: &str = "SettingsSurface";

pub type RouteAccessorFn = Arc<dyn Fn() -> LayoutRoute + Send + Sync>;
pub type LocationSearchAccessorFn = Arc<dyn Fn() -> String + Send + Sync>;
pub type LocationStateAccessorFn = Arc<dyn Fn() -> Option<SettingsLocationState> + Send + Sync>;
pub type NavigateFn = Arc<dyn Fn(String, SettingsNavigateOptions) + Send + Sync>;
pub type SettingsServersAccessorFn = Arc<dyn Fn() -> Vec<SettingsServer> + Send + Sync>;

/// Router location state carried under `location.state.settings` in `surface.tsx`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsLocationState {
    pub route: LayoutRoute,
    pub view: Option<SettingsTransientView>,
}

/// Options passed to `navigate(url, { replace, state: { settings } })`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsNavigateOptions {
    pub replace: bool,
    pub state: SettingsLocationState,
}

/// Headless focusable target replacing `HTMLElement` (`isConnected` + `focus({ preventScroll })`).
pub trait SettingsFocusTarget: Send + Sync {
    fn is_connected(&self) -> bool;
    fn focus(&self, prevent_scroll: bool);
}

/// Headless active-element reader replacing `document.activeElement`.
pub trait SettingsFocusHost: Send + Sync {
    fn active_element(&self) -> Option<Arc<dyn SettingsFocusTarget>>;
}

/// Snapshot of settings search state owned by the settings surface controller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsSearchState {
    pub query: String,
    pub origin: Option<SettingsView>,
    pub selected: String,
    pub highlighted: String,
    pub scroll_top: i64,
    pub activation: u64,
    pub expanded: bool,
}

impl Default for SettingsSearchState {
    fn default() -> Self {
        Self {
            query: String::new(),
            origin: None,
            selected: String::new(),
            highlighted: String::new(),
            scroll_top: 0,
            activation: 0,
            expanded: true,
        }
    }
}

/// Point-in-time snapshot of [`SettingsSurface`] state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsSurfaceState {
    pub active: bool,
    pub route: LayoutRoute,
    pub view: SettingsView,
    pub search: SettingsSearchState,
}

impl Default for SettingsSurfaceState {
    fn default() -> Self {
        Self {
            active: false,
            route: LayoutRoute::Home,
            view: SettingsView::Root {
                tab: SettingsRootTab::General.into(),
                subtab: None,
                target: None,
                search_activation: None,
            },
            search: SettingsSearchState::default(),
        }
    }
}

/// Dependencies injected into [`create_settings_surface`] / [`SettingsSurfaceProvider`].
#[derive(Clone)]
pub struct SettingsSurfaceInput {
    pub route: RouteAccessorFn,
    pub location_search: LocationSearchAccessorFn,
    pub location_state: LocationStateAccessorFn,
    pub navigate: NavigateFn,
    pub command: Arc<Mutex<CommandController>>,
    pub servers: SettingsServersAccessorFn,
    pub extensions: SettingsPages,
    pub focus_host: Option<Arc<dyn SettingsFocusHost>>,
}

fn view_transient(view: &SettingsView) -> SettingsTransientView {
    match view {
        SettingsView::Root {
            target,
            search_activation,
            ..
        }
        | SettingsView::Server {
            target,
            search_activation,
            ..
        }
        | SettingsView::Project {
            target,
            search_activation,
            ..
        } => SettingsTransientView {
            target: target.clone(),
            search_activation: *search_activation,
        },
    }
}

struct SettingsSurfaceRuntime {
    route: RouteAccessorFn,
    location_search: LocationSearchAccessorFn,
    location_state: LocationStateAccessorFn,
    navigate: NavigateFn,
    command: Arc<Mutex<CommandController>>,
    servers: SettingsServersAccessorFn,
    extensions: SettingsPages,
    focus_host: Option<Arc<dyn SettingsFocusHost>>,
    focus: Mutex<Option<Arc<dyn SettingsFocusTarget>>>,
}

impl SettingsSurfaceRuntime {
    fn active(&self) -> bool {
        (self.route)() == LayoutRoute::Settings
    }

    fn source_route(&self) -> LayoutRoute {
        (self.location_state)()
            .map(|state| state.route)
            .unwrap_or(LayoutRoute::Home)
    }

    fn multiple(&self) -> bool {
        (self.servers)().len() > 1
    }

    fn extension_tabs(&self) -> HashSet<String> {
        self.extensions.tabs().into_iter().collect()
    }

    fn view(&self) -> SettingsView {
        let tabs = self.extension_tabs();
        let transient = (self.location_state)().and_then(|state| state.view);
        parse_settings_view(
            &(self.location_search)(),
            self.multiple(),
            transient,
            Some(&tabs),
        )
    }

    fn show(&self, view: SettingsView) {
        let route = (self.route)();
        if route != LayoutRoute::Settings
            && let Some(ref host) = self.focus_host
            && let Some(active) = host.active_element()
        {
            *self.focus.lock().unwrap() = Some(active);
        }

        let origin_route = if route == LayoutRoute::Settings {
            self.source_route()
        } else {
            route.clone()
        };

        (self.navigate)(
            settings_view_url(&view),
            SettingsNavigateOptions {
                replace: route == LayoutRoute::Settings,
                state: SettingsLocationState {
                    route: origin_route,
                    view: Some(view_transient(&view)),
                },
            },
        );
    }
}

impl SettingsControllerHost for SettingsSurfaceRuntime {
    fn view(&self) -> SettingsView {
        SettingsSurfaceRuntime::view(self)
    }

    fn active(&self) -> bool {
        SettingsSurfaceRuntime::active(self)
    }

    fn show(&self, view: SettingsView) {
        SettingsSurfaceRuntime::show(self, view);
    }

    fn multiple(&self) -> bool {
        SettingsSurfaceRuntime::multiple(self)
    }

    fn extensions(&self) -> HashSet<String> {
        self.extension_tabs()
    }

    fn go_back(&self) {
        let _ = self
            .command
            .lock()
            .unwrap()
            .trigger("common.goBack", None, None);
    }
}

struct SettingsSurfaceLifecycle {
    last_active: bool,
    unsubscribe: Option<UnsubscribeFn>,
}

/// Headless settings surface mirroring the value returned by `useSettingsSurface()`.
#[derive(Clone)]
pub struct SettingsSurface {
    runtime: Arc<SettingsSurfaceRuntime>,
    controller: SettingsController,
    search_store: Arc<Mutex<SettingsSearchState>>,
    lifecycle: Arc<Mutex<SettingsSurfaceLifecycle>>,
}

impl SettingsSurface {
    pub fn active(&self) -> bool {
        self.runtime.active()
    }

    pub fn route(&self) -> LayoutRoute {
        self.runtime.source_route()
    }

    pub fn view(&self) -> SettingsView {
        self.runtime.view()
    }

    pub fn extensions(&self) -> &SettingsPages {
        &self.runtime.extensions
    }

    pub fn controller(&self) -> &SettingsController {
        &self.controller
    }

    pub fn search(&self) -> &SettingsSearchController {
        self.controller.search()
    }

    /// Mirrored reactive search store snapshot (mirrors `search.state` in `surface.tsx`).
    pub fn search_state(&self) -> SettingsSearchState {
        self.search_store.lock().unwrap().clone()
    }

    pub fn snapshot(&self) -> SettingsSurfaceState {
        SettingsSurfaceState {
            active: self.active(),
            route: self.route(),
            view: self.view(),
            search: self.search_state(),
        }
    }

    pub fn show(&self, view: SettingsView) {
        self.runtime.show(view);
    }

    pub fn open(&self, tab: Option<SettingsRootOrExtensionTab>) {
        self.controller.open(tab);
    }

    pub fn open_server(&self, server: impl Into<String>, tab: Option<SettingsServerTab>) {
        self.controller.open_server(server, tab);
    }

    pub fn replace_server(&self, server: impl Into<String>, tab: Option<SettingsServerTab>) {
        self.controller.replace_server(server, tab);
    }

    pub fn open_project(&self, input: OpenProjectInput) {
        self.controller.open_project(input);
    }

    pub fn select(&self, tab: &str) {
        self.controller.select(tab);
    }

    pub fn subtab(&self, subtab: Option<SettingsSubtab>) {
        self.controller.subtab(subtab);
    }

    pub fn back(&self) {
        self.controller.back();
    }

    pub fn close(&self) {
        self.controller.close();
    }

    /// Reconciles `active()` transitions (mirrors deferred `createEffect(on(open, ...))`):
    /// when leaving settings, clears search state and restores previously captured focus if
    /// still connected (`preventScroll: true`).
    pub fn sync_active(&self) {
        let current = self.active();
        let transitioned_closed = {
            let mut lifecycle = self.lifecycle.lock().unwrap();
            if lifecycle.last_active == current {
                return;
            }
            lifecycle.last_active = current;
            !current
        };

        if transitioned_closed {
            self.controller.search().clear();
            let focus = self.runtime.focus.lock().unwrap().take();
            if let Some(target) = focus
                && target.is_connected()
            {
                target.focus(true);
            }
        }
    }

    /// Unsubscribes the mirrored search store subscription (`onCleanup`).
    pub fn dispose(&self) {
        let unsub = self.lifecycle.lock().unwrap().unsubscribe.take();
        if let Some(stop) = unsub {
            stop();
        }
    }
}

/// Constructs a [`SettingsSurface`] wired to router, command, server, and extension inputs.
pub fn create_settings_surface(input: SettingsSurfaceInput) -> SettingsSurface {
    let runtime = Arc::new(SettingsSurfaceRuntime {
        route: input.route,
        location_search: input.location_search,
        location_state: input.location_state,
        navigate: input.navigate,
        command: input.command,
        servers: input.servers,
        extensions: input.extensions,
        focus_host: input.focus_host,
        focus: Mutex::new(None),
    });

    let controller = create_settings_controller(Arc::clone(&runtime) as Arc<dyn SettingsControllerHost>);
    let search_store = Arc::new(Mutex::new(controller.search().state()));
    let store_ref = Arc::clone(&search_store);
    let search_ctrl = controller.search().clone();
    let unsubscribe = controller.search().source().subscribe(move || {
        *store_ref.lock().unwrap() = search_ctrl.state();
    });

    let initial_active = runtime.active();
    SettingsSurface {
        runtime,
        controller,
        search_store,
        lifecycle: Arc::new(Mutex::new(SettingsSurfaceLifecycle {
            last_active: initial_active,
            unsubscribe: Some(unsubscribe),
        })),
    }
}

/// Headless provider wrapper matching `SettingsSurfaceProvider`.
#[derive(Clone)]
pub struct SettingsSurfaceProvider {
    surface: SettingsSurface,
}

impl SettingsSurfaceProvider {
    pub fn new(input: SettingsSurfaceInput) -> Self {
        Self {
            surface: create_settings_surface_context().provide(input),
        }
    }

    pub fn surface(&self) -> &SettingsSurface {
        &self.surface
    }
}

/// Builds the `SimpleContext` descriptor for `SettingsSurface` (`gate: false`).
pub fn create_settings_surface_context()
-> SimpleContext<SettingsSurface, SettingsSurfaceInput> {
    create_simple_context(
        SETTINGS_SURFACE_CONTEXT_NAME,
        Some(false),
        create_settings_surface,
    )
}

/// Resolves the active settings surface controller, mirroring `useSettingsSurface`.
pub fn use_settings_surface(
    provider: Option<&SettingsSurfaceProvider>,
) -> Result<&SettingsSurface> {
    let ctx = create_settings_surface_context();
    ctx.require(provider.map(SettingsSurfaceProvider::surface))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::registries::SettingsPage;
    use crate::runtime::extension::settings_pages::{SettingsPageItem, create_settings_pages};
    use crate::runtime::platform::platform::PlatformKind;
    use crate::runtime::server::registry::ServerConnectionKey;
    use crate::shell::commands::command::CommandOption;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    struct StubFocusTarget {
        connected: AtomicBool,
        focus_calls: Mutex<Vec<bool>>,
    }

    impl StubFocusTarget {
        fn new(connected: bool) -> Arc<Self> {
            Arc::new(Self {
                connected: AtomicBool::new(connected),
                focus_calls: Mutex::new(Vec::new()),
            })
        }
    }

    impl SettingsFocusTarget for StubFocusTarget {
        fn is_connected(&self) -> bool {
            self.connected.load(Ordering::SeqCst)
        }

        fn focus(&self, prevent_scroll: bool) {
            self.focus_calls.lock().unwrap().push(prevent_scroll);
        }
    }

    struct StubFocusHost {
        active: Mutex<Option<Arc<dyn SettingsFocusTarget>>>,
    }

    impl SettingsFocusHost for StubFocusHost {
        fn active_element(&self) -> Option<Arc<dyn SettingsFocusTarget>> {
            self.active.lock().unwrap().clone()
        }
    }

    fn make_server(key: &str, name: &str) -> SettingsServer {
        SettingsServer {
            key: ServerConnectionKey::make(key),
            name: name.to_owned(),
            connection: None,
            source: None,
        }
    }

    fn make_extension_pages(ids: &[&str]) -> SettingsPages {
        let items: Vec<SettingsPageItem> = ids
            .iter()
            .map(|id| SettingsPageItem {
                key: format!("ext/{id}"),
                extension: "ext".to_owned(),
                value: SettingsPage {
                    id: (*id).to_owned(),
                    page: None,
                    section: None,
                    title: (*id).to_owned(),
                    icon: None,
                    available: None,
                    entries: Vec::new(),
                    render: Arc::new(|_| String::new()),
                },
            })
            .collect();
        create_settings_pages(
            Arc::new(move || items.clone()),
            PlatformKind::Desktop,
            Arc::new(|| false),
        )
    }

    #[test]
    fn navigates_with_replace_semantics_source_route_transient_view_and_extensions() {
        let route = Arc::new(Mutex::new(LayoutRoute::Agents));
        let search = Arc::new(Mutex::new(String::new()));
        let loc_state = Arc::new(Mutex::new(None::<SettingsLocationState>));
        let nav_log = Arc::new(Mutex::new(Vec::<(String, SettingsNavigateOptions)>::new()));
        let servers = Arc::new(Mutex::new(vec![
            make_server("local", "Local"),
            make_server("ssh:prod", "Prod"),
        ]));
        let command = Arc::new(Mutex::new(CommandController::new()));
        let back_count = Arc::new(AtomicUsize::new(0));
        let back_cb = Arc::clone(&back_count);
        command.lock().unwrap().register(
            Some("common".to_owned()),
            Arc::new(move || {
                let back_inner = Arc::clone(&back_cb);
                vec![CommandOption {
                    id: "common.goBack".to_owned(),
                    title: "Go back".to_owned(),
                    on_select: Some(Arc::new(move |_, _| {
                        back_inner.fetch_add(1, Ordering::SeqCst);
                    })),
                    ..CommandOption::default()
                }]
            }),
        );

        let route_read = Arc::clone(&route);
        let search_read = Arc::clone(&search);
        let state_read = Arc::clone(&loc_state);
        let servers_read = Arc::clone(&servers);

        let route_nav = Arc::clone(&route);
        let search_nav = Arc::clone(&search);
        let state_nav = Arc::clone(&loc_state);
        let nav_log_cb = Arc::clone(&nav_log);

        let provider = SettingsSurfaceProvider::new(SettingsSurfaceInput {
            route: Arc::new(move || route_read.lock().unwrap().clone()),
            location_search: Arc::new(move || search_read.lock().unwrap().clone()),
            location_state: Arc::new(move || state_read.lock().unwrap().clone()),
            navigate: Arc::new(move |url, opts| {
                let q = url.split_once('?').map(|(_, q)| format!("?{q}")).unwrap_or_default();
                *route_nav.lock().unwrap() = LayoutRoute::Settings;
                *search_nav.lock().unwrap() = q;
                *state_nav.lock().unwrap() = Some(opts.state.clone());
                nav_log_cb.lock().unwrap().push((url, opts));
            }),
            command: Arc::clone(&command),
            servers: Arc::new(move || servers_read.lock().unwrap().clone()),
            extensions: make_extension_pages(&["ext-custom"]),
            focus_host: None,
        });

        let surface = use_settings_surface(Some(&provider)).expect("surface resolved");
        assert!(!surface.active());
        assert_eq!(surface.route(), LayoutRoute::Home);
        assert!(use_settings_surface(None).is_err());

        // Opening settings from Agents pushes (replace = false) and records Agents as source route.
        surface.open(Some(SettingsRootTab::Models.into()));
        assert!(surface.active());
        assert_eq!(surface.route(), LayoutRoute::Agents);
        assert_eq!(
            surface.view(),
            SettingsView::Root {
                tab: SettingsRootTab::Models.into(),
                subtab: None,
                target: None,
                search_activation: None,
            }
        );

        // Selecting an extension tab while already in settings replaces (replace = true) and keeps source route.
        surface.select("ext-custom");
        assert_eq!(
            surface.view(),
            SettingsView::Root {
                tab: SettingsRootOrExtensionTab::Extension(SettingsExtensionTab(
                    "ext-custom".to_owned()
                )),
                subtab: None,
                target: None,
                search_activation: None,
            }
        );

        // Opening a project with multiple servers sets parent = Server.
        surface.open_project(OpenProjectInput {
            server: "ssh:prod".to_owned(),
            project: "/srv/app".to_owned(),
            tab: Some(SettingsProjectTab::Workspaces),
        });
        assert_eq!(
            surface.view(),
            SettingsView::Project {
                server: "ssh:prod".to_owned(),
                project: "/srv/app".to_owned(),
                tab: SettingsProjectTab::Workspaces,
                parent: SettingsProjectParent::Server,
                subtab: None,
                target: None,
                search_activation: None,
            }
        );

        let calls = nav_log.lock().unwrap();
        assert_eq!(calls.len(), 3);
        assert!(!calls[0].1.replace);
        assert_eq!(calls[0].0, "/settings?tab=models");
        assert_eq!(calls[0].1.state.route, LayoutRoute::Agents);
        assert!(calls[1].1.replace);
        assert_eq!(calls[1].0, "/settings?tab=ext-custom");
        assert_eq!(calls[1].1.state.route, LayoutRoute::Agents);
        assert!(calls[2].1.replace);

        // Close triggers `common.goBack` when active.
        surface.close();
        assert_eq!(back_count.load(Ordering::SeqCst), 1);

        surface.dispose();
    }

    #[test]
    fn clears_search_and_restores_connected_focus_on_closing_settings() {
        let route = Arc::new(Mutex::new(LayoutRoute::Home));
        let search = Arc::new(Mutex::new(String::new()));
        let loc_state = Arc::new(Mutex::new(None::<SettingsLocationState>));

        let target = StubFocusTarget::new(true);
        let focus_host = Arc::new(StubFocusHost {
            active: Mutex::new(Some(target.clone())),
        });

        let route_read = Arc::clone(&route);
        let search_read = Arc::clone(&search);
        let state_read = Arc::clone(&loc_state);
        let route_nav = Arc::clone(&route);
        let search_nav = Arc::clone(&search);
        let state_nav = Arc::clone(&loc_state);

        let surface = create_settings_surface(SettingsSurfaceInput {
            route: Arc::new(move || route_read.lock().unwrap().clone()),
            location_search: Arc::new(move || search_read.lock().unwrap().clone()),
            location_state: Arc::new(move || state_read.lock().unwrap().clone()),
            navigate: Arc::new(move |url, opts| {
                let q = url.split_once('?').map(|(_, q)| format!("?{q}")).unwrap_or_default();
                *route_nav.lock().unwrap() = LayoutRoute::Settings;
                *search_nav.lock().unwrap() = q;
                *state_nav.lock().unwrap() = Some(opts.state);
            }),
            command: Arc::new(Mutex::new(CommandController::new())),
            servers: Arc::new(Vec::new),
            extensions: make_extension_pages(&[]),
            focus_host: Some(focus_host.clone()),
        });

        // Deferred effect does not fire when sync_active sees unchanged initial false state.
        surface.sync_active();
        assert!(target.focus_calls.lock().unwrap().is_empty());

        // Entering settings captures activeElement and syncs active = true.
        surface.open(Some(SettingsRootTab::General.into()));
        surface.sync_active();
        assert!(surface.active());

        // Search updates propagate into mirrored search_state.
        surface.search().input("models");
        assert_eq!(surface.search_state().query, "models");
        surface.search().open(
            SettingsView::Root {
                tab: SettingsRootTab::Models.into(),
                subtab: None,
                target: Some("settings-models".to_owned()),
                search_activation: None,
            },
            "models.item",
        );
        assert_eq!(surface.search_state().activation, 1);
        assert_eq!(
            surface.view(),
            SettingsView::Root {
                tab: SettingsRootTab::Models.into(),
                subtab: None,
                target: Some("settings-models".to_owned()),
                search_activation: Some(1),
            }
        );

        // Leaving settings clears search and restores focus with preventScroll = true.
        *route.lock().unwrap() = LayoutRoute::Home;
        surface.sync_active();
        assert_eq!(surface.search_state().query, "");
        assert_eq!(surface.search_state().selected, "");
        assert_eq!(*target.focus_calls.lock().unwrap(), vec![true]);

        // Focus target is cleared after restore; disconnected target is not focused on subsequent close.
        let disconnected = StubFocusTarget::new(false);
        *focus_host.active.lock().unwrap() = Some(disconnected.clone());
        surface.open(None);
        surface.sync_active();
        *route.lock().unwrap() = LayoutRoute::Home;
        surface.sync_active();
        assert!(disconnected.focus_calls.lock().unwrap().is_empty());

        // After dispose, search_store stops receiving updates.
        surface.dispose();
        surface.search().input("after-dispose");
        assert_eq!(surface.search_state().query, "");
    }
}
