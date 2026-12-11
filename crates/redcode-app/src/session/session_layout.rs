//! 1:1 port of `packages/app/src/session/session-layout.ts`.

use crate::runtime::server::persistence::ServerKey;
use crate::runtime::server::registry::{ServerConnection, ServerConnectionAny};
use crate::runtime::server::scope::{ServerScope, SessionRouteKey, SessionStateKey};
use crate::shell::state::layout::{
    DEFAULT_DOCK_HEIGHT, DEFAULT_SESSION_WIDTH, LayoutController, TabRegions,
};
use crate::shell::state::scroll::SessionScroll;
use crate::shell::state::session_tabs::SessionTabs;
use crate::shell::tabs::tabs::{
    Tab, TabRegion, TabRegionSize, TabsController, find_session_tab, tab_key,
};
use crate::util::encode::base64_encode;
use anyhow::Result;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

/// Route parameters read by `useSessionKey` / `useSessionLayout`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionRouteParams {
    pub id: Option<String>,
}

/// Scoped workspace and session state keys derived from the active route and directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionKeyContext {
    pub params: SessionRouteParams,
    pub session_key: SessionStateKey,
    pub workspace_key: SessionStateKey,
}

impl SessionKeyContext {
    pub fn session_key_str(&self) -> &str {
        self.session_key.as_str()
    }

    pub fn workspace_key_str(&self) -> &str {
        self.workspace_key.as_str()
    }
}

/// Computes the scoped `workspaceKey` and `sessionKey` for a route, mirroring `useSessionKey`.
pub fn use_session_key(
    params: SessionRouteParams,
    directory: &str,
    scope: &ServerScope,
) -> Result<SessionKeyContext> {
    let encoded_dir = base64_encode(directory);
    let workspace_route = SessionRouteKey::from_route(Some(&encoded_dir), None)?;
    let workspace_key = SessionStateKey::from(scope, &workspace_route)?;
    let session_route = SessionRouteKey::from_route(Some(&encoded_dir), params.id.as_deref())?;
    let session_key = SessionStateKey::from(scope, &session_route)?;

    Ok(SessionKeyContext {
        params,
        session_key,
        workspace_key,
    })
}

/// Region bindings connecting a session view's dock/side/width controls to its shell tab.
#[derive(Clone)]
pub struct SessionTabRegions {
    tabs: Arc<Mutex<TabsController>>,
    server_key: ServerKey,
    session_id: Option<String>,
}

impl SessionTabRegions {
    fn resolve_tab(
        controller: &TabsController,
        server_key: &ServerKey,
        session_id: Option<&str>,
    ) -> Option<Tab> {
        let id = session_id.filter(|s| !s.is_empty())?;
        find_session_tab(controller.store(), server_key, id).cloned()
    }

    pub fn current_tab(&self) -> Option<Tab> {
        let guard = self.tabs.lock().unwrap();
        Self::resolve_tab(&guard, &self.server_key, self.session_id.as_deref())
    }
}

impl TabRegions for SessionTabRegions {
    fn dock_opened(&self) -> bool {
        let guard = self.tabs.lock().unwrap();
        let tab = Self::resolve_tab(&guard, &self.server_key, self.session_id.as_deref());
        guard.region(tab.as_ref(), TabRegion::Dock)
    }

    fn set_dock_opened(&mut self, opened: bool) {
        let mut guard = self.tabs.lock().unwrap();
        let tab = Self::resolve_tab(&guard, &self.server_key, self.session_id.as_deref());
        guard.set_region(tab.as_ref(), TabRegion::Dock, opened);
    }

    fn dock_height(&self) -> Option<f64> {
        let guard = self.tabs.lock().unwrap();
        let tab = Self::resolve_tab(&guard, &self.server_key, self.session_id.as_deref());
        guard.region_size(tab.as_ref(), TabRegionSize::DockHeight)
    }

    fn set_dock_height(&mut self, height: f64) {
        let mut guard = self.tabs.lock().unwrap();
        let tab = Self::resolve_tab(&guard, &self.server_key, self.session_id.as_deref());
        guard.set_region_size(tab.as_ref(), TabRegionSize::DockHeight, height);
    }

    fn side_opened(&self) -> bool {
        let guard = self.tabs.lock().unwrap();
        let tab = Self::resolve_tab(&guard, &self.server_key, self.session_id.as_deref());
        guard.region(tab.as_ref(), TabRegion::Side)
    }

    fn set_side_opened(&mut self, opened: bool) {
        let mut guard = self.tabs.lock().unwrap();
        let tab = Self::resolve_tab(&guard, &self.server_key, self.session_id.as_deref());
        guard.set_region(tab.as_ref(), TabRegion::Side, opened);
    }

    fn session_width(&self) -> Option<f64> {
        let guard = self.tabs.lock().unwrap();
        let tab = Self::resolve_tab(&guard, &self.server_key, self.session_id.as_deref());
        guard.region_size(tab.as_ref(), TabRegionSize::SessionWidth)
    }

    fn set_session_width(&mut self, width: f64) {
        let mut guard = self.tabs.lock().unwrap();
        let tab = Self::resolve_tab(&guard, &self.server_key, self.session_id.as_deref());
        guard.set_region_size(tab.as_ref(), TabRegionSize::SessionWidth, width);
    }
}

/// Scoped side-panel tabs handle mirroring `layout.tabs(sessionKey)`.
#[derive(Clone)]
pub struct SessionLayoutTabs {
    layout: Arc<Mutex<LayoutController>>,
    session_key: String,
}

impl SessionLayoutTabs {
    pub fn tabs(&self) -> SessionTabs {
        self.layout.lock().unwrap().panel_state(&self.session_key)
    }

    pub fn active(&self) -> Option<String> {
        self.tabs().active
    }

    pub fn all(&self) -> Vec<String> {
        self.tabs().all
    }

    pub fn preview(&self) -> Option<String> {
        self.layout
            .lock()
            .unwrap()
            .panel_preview_tab(&self.session_key)
    }

    pub fn set_active(&self, tab: Option<String>) {
        self.layout
            .lock()
            .unwrap()
            .set_tabs_active(&self.session_key, tab);
    }

    pub fn set_all(&self, all: Vec<String>) {
        self.layout
            .lock()
            .unwrap()
            .set_tabs_all(&self.session_key, all);
    }

    pub fn remap(&self, rewrite: impl Fn(&str) -> String) {
        self.layout
            .lock()
            .unwrap()
            .remap_tabs(&self.session_key, rewrite);
    }

    pub fn open(&self, tab: &str) {
        let empty = HashSet::new();
        self.layout
            .lock()
            .unwrap()
            .panel_open(&self.session_key, tab, &empty, false);
    }

    pub fn preview_tab(&self, tab: &str) {
        let empty = HashSet::new();
        self.layout
            .lock()
            .unwrap()
            .panel_preview(&self.session_key, tab, &empty);
    }

    pub fn close(&self, tab: &str) {
        self.layout
            .lock()
            .unwrap()
            .panel_close(&self.session_key, tab);
    }

    pub fn move_tab(&self, tab: &str, to: usize) {
        self.layout
            .lock()
            .unwrap()
            .move_tab(&self.session_key, tab, to);
    }
}

/// Scoped dock, side region, session panel width, and scroll handle mirroring `layout.view(sessionKey, regions)`.
#[derive(Clone)]
pub struct SessionLayoutView {
    layout: Arc<Mutex<LayoutController>>,
    session_key: String,
    regions: SessionTabRegions,
}

impl SessionLayoutView {
    pub fn scroll(&self, tab: &str) -> Option<SessionScroll> {
        self.layout.lock().unwrap().scroll(&self.session_key, tab)
    }

    pub fn set_scroll(&self, tab: &str, pos: SessionScroll) {
        self.layout
            .lock()
            .unwrap()
            .set_scroll(&self.session_key, tab, pos);
    }

    pub fn dock_opened(&self) -> bool {
        self.regions.dock_opened()
    }

    pub fn dock_height(&self) -> f64 {
        self.regions.dock_height().unwrap_or(DEFAULT_DOCK_HEIGHT)
    }

    pub fn resize_dock(&mut self, height: f64) {
        self.regions.set_dock_height(height);
    }

    pub fn open_dock(&mut self) {
        self.regions.set_dock_opened(true);
    }

    pub fn close_dock(&mut self) {
        self.regions.set_dock_opened(false);
    }

    pub fn side_opened(&self) -> bool {
        self.regions.side_opened()
    }

    pub fn toggle_side(&mut self) {
        let next = !self.regions.side_opened();
        self.regions.set_side_opened(next);
    }

    pub fn session_width(&self) -> f64 {
        self.regions
            .session_width()
            .unwrap_or(DEFAULT_SESSION_WIDTH)
    }

    pub fn resize_session(&mut self, width: f64) {
        self.regions.set_session_width(width);
    }
}

/// Inputs required to construct a `SessionLayoutContext`.
pub struct SessionLayoutInput {
    pub params: SessionRouteParams,
    pub directory: String,
    pub scope: ServerScope,
    pub server: ServerConnectionAny,
    pub layout: Arc<Mutex<LayoutController>>,
    pub tabs: Arc<Mutex<TabsController>>,
}

/// Complete session layout handle returned by `use_session_layout`.
#[derive(Clone)]
pub struct SessionLayoutContext {
    pub params: SessionRouteParams,
    pub session_key: SessionStateKey,
    pub workspace_key: SessionStateKey,
    server_key: ServerKey,
    layout: Arc<Mutex<LayoutController>>,
    tabs: Arc<Mutex<TabsController>>,
}

impl SessionLayoutContext {
    pub fn from_server_key(
        params: SessionRouteParams,
        directory: &str,
        scope: &ServerScope,
        server_key: ServerKey,
        layout: Arc<Mutex<LayoutController>>,
        tabs: Arc<Mutex<TabsController>>,
    ) -> Result<Self> {
        let keys = use_session_key(params, directory, scope)?;
        Ok(Self {
            params: keys.params,
            session_key: keys.session_key,
            workspace_key: keys.workspace_key,
            server_key,
            layout,
            tabs,
        })
    }

    pub fn current_tab(&self) -> Option<Tab> {
        self.regions().current_tab()
    }

    pub fn tab_key(&self) -> Option<String> {
        self.current_tab().as_ref().map(tab_key)
    }

    pub fn regions(&self) -> SessionTabRegions {
        SessionTabRegions {
            tabs: Arc::clone(&self.tabs),
            server_key: self.server_key.clone(),
            session_id: self.params.id.clone(),
        }
    }

    pub fn tabs(&self) -> SessionLayoutTabs {
        SessionLayoutTabs {
            layout: Arc::clone(&self.layout),
            session_key: self.session_key.as_str().to_owned(),
        }
    }

    pub fn view(&self) -> SessionLayoutView {
        SessionLayoutView {
            layout: Arc::clone(&self.layout),
            session_key: self.session_key.as_str().to_owned(),
            regions: self.regions(),
        }
    }
}

/// Headless equivalent of `useSessionLayout`.
pub fn use_session_layout(input: SessionLayoutInput) -> Result<SessionLayoutContext> {
    let server_key = ServerConnection::key(&input.server);
    SessionLayoutContext::from_server_key(
        input.params,
        &input.directory,
        &input.scope,
        server_key,
        input.layout,
        input.tabs,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase};
    use crate::shell::state::layout::initial_layout;
    use crate::shell::tabs::schema::Session as SessionTab;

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

    #[test]
    fn use_session_key_derives_scoped_workspace_and_session_keys() {
        let scope = ServerScope::local();
        let ctx = use_session_key(
            SessionRouteParams {
                id: Some("ses_123".to_owned()),
            },
            "/repo",
            &scope,
        )
        .unwrap();

        let encoded = base64_encode("/repo");
        assert_eq!(ctx.workspace_key_str(), format!("local\0{encoded}"));
        assert_eq!(ctx.session_key_str(), format!("local\0{encoded}/ses_123"));

        let without_id = use_session_key(SessionRouteParams { id: None }, "/repo", &scope).unwrap();
        assert_eq!(without_id.session_key, without_id.workspace_key);
    }

    #[test]
    fn use_session_layout_binds_tab_key_regions_tabs_and_view_state() {
        let server = http_server("http://localhost:4096");
        let server_key = ServerConnection::key(&server);
        let layout = Arc::new(Mutex::new(LayoutController::new(initial_layout(Some(
            server_key.clone(),
        )))));
        let tabs = Arc::new(Mutex::new(TabsController::new()));

        let root_tab = tabs.lock().unwrap().add_session_tab(SessionTab {
            server: server_key.clone(),
            session_id: "ses_root".to_owned(),
            route_session_id: Some("ses_child".to_owned()),
            route_parent_id: Some("ses_root".to_owned()),
        });

        let session_layout = use_session_layout(SessionLayoutInput {
            params: SessionRouteParams {
                id: Some("ses_child".to_owned()),
            },
            directory: "/repo".to_owned(),
            scope: ServerScope::local(),
            server,
            layout: Arc::clone(&layout),
            tabs: Arc::clone(&tabs),
        })
        .unwrap();

        assert_eq!(session_layout.tab_key(), Some(tab_key(&root_tab)));

        let mut view = session_layout.view();
        assert!(!view.dock_opened());
        assert_eq!(view.dock_height(), DEFAULT_DOCK_HEIGHT);
        assert!(!view.side_opened());
        assert_eq!(view.session_width(), DEFAULT_SESSION_WIDTH);

        view.open_dock();
        view.resize_dock(360.0);
        view.toggle_side();
        view.resize_session(720.0);

        assert!(view.dock_opened());
        assert_eq!(view.dock_height(), 360.0);
        assert!(view.side_opened());
        assert_eq!(view.session_width(), 720.0);

        view.close_dock();
        view.toggle_side();
        assert!(!view.dock_opened());
        assert!(!view.side_opened());

        let panel_tabs = session_layout.tabs();
        panel_tabs.open("file://src/lib.rs");
        assert_eq!(panel_tabs.all(), vec!["file://src/lib.rs".to_owned()]);
        assert_eq!(panel_tabs.active().as_deref(), Some("file://src/lib.rs"));

        view.set_scroll("review", SessionScroll { x: 4.0, y: 42.0 });
        assert_eq!(
            view.scroll("review"),
            Some(SessionScroll { x: 4.0, y: 42.0 })
        );
    }

    #[test]
    fn returns_no_tab_key_when_route_has_no_session_id() {
        let server = http_server("http://localhost:4096");
        let server_key = ServerConnection::key(&server);
        let layout = Arc::new(Mutex::new(LayoutController::new(initial_layout(Some(
            server_key,
        )))));
        let tabs = Arc::new(Mutex::new(TabsController::new()));

        let session_layout = use_session_layout(SessionLayoutInput {
            params: SessionRouteParams { id: None },
            directory: "/repo".to_owned(),
            scope: ServerScope::local(),
            server,
            layout,
            tabs,
        })
        .unwrap();

        assert_eq!(session_layout.tab_key(), None);
        assert_eq!(session_layout.current_tab(), None);
    }
}
