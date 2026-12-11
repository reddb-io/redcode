//! 1:1 port of `packages/app/src/session/screen-layout.ts`.
//!
//! Pure headless session screen layout calculations (Rule 6: no DOM `HTMLDivElement` or
//! `ResizeObserver` bindings — container size updates are fed via [`SessionScreenLayout::on_row_resize`]).

use crate::session::helpers::{Sizing, create_sizing};
use crate::session::model::SessionModel;
use crate::session::session_panel_width::{clamp_session_panel_width, session_panel_width_max};
use crate::settings::model::{SettingsModel, TerminalPlacement};
use crate::shell::state::layout::{DEFAULT_SESSION_WIDTH, LayoutController};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

pub type SessionModelAccessor = Rc<dyn Fn() -> SessionModel>;
pub type BoolAccessor = Rc<dyn Fn() -> bool>;

/// Measured dimensions of the session row container (mirrors `rowSize` store).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RowSize {
    pub width: Option<f64>,
    pub height: Option<f64>,
}

/// Side-panel layout visibility descriptor (`side.layout`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SidePanelLayout {
    pub visible: bool,
}

/// Inputs for [`create_session_screen_layout`].
///
/// `wide` asks for the wider session minimum; `sidebar` is whether any extension fills
/// the side panel sidebar; `expanded` is the workbench's full-width mode, where the side
/// column takes the whole session area.
pub struct SessionScreenLayoutInput {
    pub session: SessionModelAccessor,
    pub layout: Arc<Mutex<LayoutController>>,
    pub settings: SettingsModel,
    pub wide: BoolAccessor,
    pub sidebar: BoolAccessor,
    pub expanded: BoolAccessor,
}

/// Headless reactive layout coordinator matching `SessionScreenLayout`.
#[derive(Clone)]
pub struct SessionScreenLayout {
    session: SessionModelAccessor,
    layout: Arc<Mutex<LayoutController>>,
    settings: SettingsModel,
    wide: BoolAccessor,
    sidebar: BoolAccessor,
    expanded_input: BoolAccessor,
    row_size: Rc<RefCell<RowSize>>,
    last_side_content_width: Rc<RefCell<String>>,
    pub size: Sizing,
}

impl SessionScreenLayout {
    pub fn new(input: SessionScreenLayoutInput) -> Self {
        Self {
            session: input.session,
            layout: input.layout,
            settings: input.settings,
            wide: input.wide,
            sidebar: input.sidebar,
            expanded_input: input.expanded,
            row_size: Rc::new(RefCell::new(RowSize::default())),
            last_side_content_width: Rc::new(RefCell::new("100%".to_owned())),
            size: create_sizing(),
        }
    }

    /// Updates measured row container dimensions (headless equivalent of `ResizeObserver` on `panel.ref`).
    pub fn on_row_resize(&self, width: f64, height: f64) {
        *self.row_size.borrow_mut() = RowSize {
            width: Some(width),
            height: Some(height),
        };
    }

    /// Directly sets or clears the measured row container dimensions.
    pub fn set_row_size(&self, size: RowSize) {
        *self.row_size.borrow_mut() = size;
    }

    pub fn row_size(&self) -> RowSize {
        *self.row_size.borrow()
    }

    fn current_session(&self) -> SessionModel {
        (self.session)()
    }

    pub fn centered(&self) -> bool {
        self.current_session().is_desktop
    }

    pub fn tabs_open(&self) -> bool {
        let session = self.current_session();
        let side_opened = session
            .layout
            .view
            .as_ref()
            .is_some_and(|view| view.side_opened());
        let has_id = session
            .identity
            .params
            .id
            .as_deref()
            .is_some_and(|id| !id.is_empty());
        session.is_desktop && side_opened && has_id
    }

    pub fn dock_open(&self) -> bool {
        self.current_session()
            .layout
            .view
            .as_ref()
            .is_some_and(|view| view.dock_opened())
    }

    pub fn dock_side(&self) -> bool {
        self.current_session().is_desktop
            && self.settings.general().terminal_placement() == TerminalPlacement::Side
    }

    pub fn dock_bottom(&self) -> bool {
        self.current_session().is_desktop
            && self.settings.general().terminal_placement() == TerminalPlacement::Bottom
    }

    pub fn dock_side_open(&self) -> bool {
        self.dock_open() && self.dock_side()
    }

    pub fn file_tree_open(&self) -> bool {
        self.current_session().is_desktop
            && (self.sidebar)()
            && self.settings.visibility().file_tree()
            && self.layout.lock().unwrap().file_tree_opened()
    }

    fn resizable_base(&self) -> bool {
        self.tabs_open() || self.dock_side_open()
    }

    /// Full width needs a column to fill the area; with nothing open the conversation stays.
    pub fn expanded(&self) -> bool {
        (self.expanded_input)() && self.resizable_base()
    }

    fn beside_open(&self) -> bool {
        self.resizable_base() || self.file_tree_open()
    }

    pub fn available(&self) -> Option<f64> {
        self.row_size.borrow().width.map(|width| width - 8.0)
    }

    fn split_side(&self) -> bool {
        self.tabs_open() && (self.wide)()
    }

    pub fn panel_resizable(&self) -> bool {
        self.resizable_base() && !self.expanded()
    }

    pub fn panel_resized_width(&self) -> f64 {
        let width = self
            .current_session()
            .layout
            .view
            .as_ref()
            .map_or(DEFAULT_SESSION_WIDTH, |view| view.session_width());
        clamp_session_panel_width(width, self.available(), self.split_side())
    }

    pub fn panel_width(&self) -> String {
        if !self.beside_open() {
            return "100%".to_owned();
        }
        if self.expanded() {
            return "0px".to_owned();
        }
        if self.resizable_base() {
            return format!("{}px", self.panel_resized_width());
        }
        let file_tree_width = self.layout.lock().unwrap().file_tree_width();
        format!("calc(100% - {file_tree_width}px)")
    }

    pub fn panel_max(&self) -> f64 {
        match self.available() {
            None => 1000.0,
            Some(width) => session_panel_width_max(width, self.split_side()),
        }
    }

    pub fn side_layout(&self) -> SidePanelLayout {
        SidePanelLayout {
            visible: self.tabs_open() || self.dock_side_open() || self.file_tree_open(),
        }
    }

    /// The workbench column: side tabs, or the dock while it sits beside the timeline.
    pub fn side_column_open(&self) -> bool {
        self.tabs_open() || self.dock_side_open()
    }

    pub fn side_content_width(&self) -> String {
        let width = self.available();
        let next = if self.expanded()
            && let Some(avail) = width
        {
            // The conversation gives up its width and the gap beside it.
            Some(format!("{}px", avail + 8.0))
        } else if self.resizable_base()
            && let Some(avail) = width
        {
            Some(format!(
                "{}px",
                (avail - self.panel_resized_width()).max(0.0)
            ))
        } else if self.file_tree_open() {
            let file_tree_width = self.layout.lock().unwrap().file_tree_width();
            Some(format!("{file_tree_width}px"))
        } else {
            None
        };

        let mut prev = self.last_side_content_width.borrow_mut();
        if let Some(value) = next {
            *prev = value;
        }
        prev.clone()
    }

    pub fn files(&self) -> SessionScreenFiles<'_> {
        SessionScreenFiles { layout: self }
    }

    pub fn panel(&self) -> SessionScreenPanel<'_> {
        SessionScreenPanel { layout: self }
    }

    pub fn side(&self) -> SessionScreenSide<'_> {
        SessionScreenSide { layout: self }
    }

    pub fn dock(&self) -> SessionScreenDock<'_> {
        SessionScreenDock { layout: self }
    }
}

pub struct SessionScreenFiles<'a> {
    layout: &'a SessionScreenLayout,
}

impl SessionScreenFiles<'_> {
    pub fn open(&self) -> bool {
        self.layout.file_tree_open()
    }
}

pub struct SessionScreenPanel<'a> {
    layout: &'a SessionScreenLayout,
}

impl SessionScreenPanel<'_> {
    pub fn max(&self) -> f64 {
        self.layout.panel_max()
    }

    pub fn resizable(&self) -> bool {
        self.layout.panel_resizable()
    }

    pub fn resized_width(&self) -> f64 {
        self.layout.panel_resized_width()
    }

    pub fn width(&self) -> String {
        self.layout.panel_width()
    }
}

pub struct SessionScreenSide<'a> {
    layout: &'a SessionScreenLayout,
}

impl SessionScreenSide<'_> {
    pub fn content_width(&self) -> String {
        self.layout.side_content_width()
    }

    pub fn layout(&self) -> SidePanelLayout {
        self.layout.side_layout()
    }

    pub fn column_open(&self) -> bool {
        self.layout.side_column_open()
    }

    pub fn tabs_open(&self) -> bool {
        self.layout.tabs_open()
    }
}

pub struct SessionScreenDock<'a> {
    layout: &'a SessionScreenLayout,
}

impl SessionScreenDock<'_> {
    pub fn bottom(&self) -> bool {
        self.layout.dock_bottom()
    }

    pub fn open(&self) -> bool {
        self.layout.dock_open()
    }

    pub fn side(&self) -> bool {
        self.layout.dock_side()
    }
}

pub fn create_session_screen_layout(input: SessionScreenLayoutInput) -> SessionScreenLayout {
    SessionScreenLayout::new(input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase};
    use crate::runtime::server::registry::{ServerConnection, ServerConnectionAny};
    use crate::runtime::server::scope::ServerScope;
    use crate::session::model::{
        SessionDataModel, SessionHistoryModel, SessionIdentityModel, SessionLayoutModel,
        SessionWorkspaceModel,
    };
    use crate::session::session_layout::{
        SessionLayoutInput, SessionLayoutView, SessionRouteParams, use_session_layout,
    };
    use crate::session::session_ownership::create_session_ownership;
    use crate::settings::model::SettingsProviderProps;
    use crate::shell::state::layout::initial_layout;
    use crate::shell::tabs::schema::Session as SessionTab;
    use crate::shell::tabs::tabs::TabsController;

    fn build_fixture(
        session_id: Option<&str>,
        is_desktop: bool,
    ) -> (
        Rc<RefCell<SessionModel>>,
        SessionLayoutView,
        Arc<Mutex<LayoutController>>,
        SettingsModel,
    ) {
        let server = ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_owned(),
            http: ServerHttpBase {
                url: "http://localhost:4096".to_owned(),
                password: None,
            },
            display_name: None,
            label: None,
        });
        let server_key = ServerConnection::key(&server);
        let layout = Arc::new(Mutex::new(LayoutController::new(initial_layout(Some(
            server_key.clone(),
        )))));
        let tabs = Arc::new(Mutex::new(TabsController::new()));
        if let Some(id) = session_id {
            tabs.lock().unwrap().add_session_tab(SessionTab {
                server: server_key,
                session_id: id.to_owned(),
                route_session_id: None,
                route_parent_id: None,
            });
        }

        let session_layout = use_session_layout(SessionLayoutInput {
            params: SessionRouteParams {
                id: session_id.map(str::to_owned),
            },
            directory: "/repo".to_owned(),
            scope: ServerScope::local(),
            server,
            layout: Arc::clone(&layout),
            tabs,
        })
        .unwrap();

        let view = session_layout.view();
        let key_str = session_layout.session_key.as_str().to_owned();
        let model = SessionModel {
            project: None,
            is_desktop,
            workspace: SessionWorkspaceModel {
                directory: "/repo".to_owned(),
                current: false,
            },
            identity: SessionIdentityModel {
                params: session_layout.params.clone(),
                session_id: session_id.map(str::to_owned),
                session_key: session_layout.session_key.clone(),
                workspace_key: session_layout.workspace_key.clone(),
            },
            data: SessionDataModel::default(),
            history: SessionHistoryModel::default(),
            layout: SessionLayoutModel {
                tabs: Some(session_layout.tabs()),
                view: Some(view.clone()),
                tab_key: session_layout.tab_key(),
                session_key: session_layout.session_key.clone(),
            },
            ownership: create_session_ownership(move || key_str.clone()),
        };

        let settings = SettingsModel::new(SettingsProviderProps::default());
        (Rc::new(RefCell::new(model)), view, layout, settings)
    }

    #[test]
    fn computes_panel_widths_side_column_file_tree_and_expanded_modes() {
        let (model, mut view, layout, settings) = build_fixture(Some("ses_1"), true);
        let wide = Rc::new(RefCell::new(false));
        let sidebar = Rc::new(RefCell::new(true));
        let expanded = Rc::new(RefCell::new(false));

        let screen = create_session_screen_layout(SessionScreenLayoutInput {
            session: {
                let model = Rc::clone(&model);
                Rc::new(move || model.borrow().clone())
            },
            layout: Arc::clone(&layout),
            settings: settings.clone(),
            wide: {
                let wide = Rc::clone(&wide);
                Rc::new(move || *wide.borrow())
            },
            sidebar: {
                let sidebar = Rc::clone(&sidebar);
                Rc::new(move || *sidebar.borrow())
            },
            expanded: {
                let expanded = Rc::clone(&expanded);
                Rc::new(move || *expanded.borrow())
            },
        });

        // Nothing open initially; file tree defaults closed unless opened.
        layout.lock().unwrap().close_file_tree();
        assert!(screen.centered());
        assert!(!screen.files().open());
        assert!(!screen.side().layout().visible);
        assert_eq!(screen.panel().width(), "100%");
        assert_eq!(screen.panel().max(), 1000.0);
        assert_eq!(screen.side().content_width(), "100%");

        // Expanded does nothing when no side/dock column is open.
        *expanded.borrow_mut() = true;
        assert!(!screen.expanded());
        assert_eq!(screen.panel().width(), "100%");
        *expanded.borrow_mut() = false;

        // Open file tree only -> calc(100% - width) and sideContentWidth = file tree width.
        settings.general().set_show_file_tree(true);
        layout.lock().unwrap().resize_file_tree(240.0);
        layout.lock().unwrap().open_file_tree();
        assert!(screen.files().open());
        assert!(screen.side().layout().visible);
        assert!(!screen.side().column_open());
        assert!(!screen.panel().resizable());
        assert_eq!(screen.panel().width(), "calc(100% - 240px)");
        assert_eq!(screen.side().content_width(), "240px");

        // Measure row container (1708px -> available = 1700px) and open side tabs.
        screen.on_row_resize(1708.0, 900.0);
        view.toggle_side();
        view.resize_session(1600.0);
        assert!(screen.side().tabs_open());
        assert!(screen.side().column_open());
        assert!(screen.panel().resizable());
        assert_eq!(screen.panel().max(), 1220.0);
        assert_eq!(screen.panel().resized_width(), 1220.0);
        assert_eq!(screen.panel().width(), "1220px");
        assert_eq!(screen.side().content_width(), "480px");

        // Wide split mode raises review pane min to 800 -> panel max drops to 900.
        *wide.borrow_mut() = true;
        assert_eq!(screen.panel().max(), 900.0);
        assert_eq!(screen.panel().resized_width(), 900.0);
        assert_eq!(screen.panel().width(), "900px");
        assert_eq!(screen.side().content_width(), "800px");

        // Expanded mode takes the whole row width (available + 8 = 1708px) and sets panel to 0px.
        *expanded.borrow_mut() = true;
        assert!(screen.expanded());
        assert!(!screen.panel().resizable());
        assert_eq!(screen.panel().width(), "0px");
        assert_eq!(screen.side().content_width(), "1708px");

        // Closing side and file tree preserves the previous side_content_width (memo behavior).
        *expanded.borrow_mut() = false;
        view.toggle_side();
        layout.lock().unwrap().close_file_tree();
        assert_eq!(screen.panel().width(), "100%");
        assert_eq!(screen.side().content_width(), "1708px");
    }

    #[test]
    fn handles_dock_placement_mobile_and_missing_session_id() {
        let (model, mut view, layout, settings) = build_fixture(Some("ses_1"), true);
        layout.lock().unwrap().close_file_tree();

        let screen = create_session_screen_layout(SessionScreenLayoutInput {
            session: {
                let model = Rc::clone(&model);
                Rc::new(move || model.borrow().clone())
            },
            layout,
            settings: settings.clone(),
            wide: Rc::new(|| false),
            sidebar: Rc::new(|| true),
            expanded: Rc::new(|| false),
        });

        settings
            .general()
            .set_terminal_placement(TerminalPlacement::Side);
        view.open_dock();
        assert!(screen.dock().open());
        assert!(screen.dock().side());
        assert!(!screen.dock().bottom());
        assert!(screen.side().column_open());
        assert!(screen.panel().resizable());

        settings
            .general()
            .set_terminal_placement(TerminalPlacement::Bottom);
        assert!(!screen.dock().side());
        assert!(screen.dock().bottom());
        assert!(!screen.side().column_open());

        // Switching to mobile turns off desktop-only side/dock/centered flags.
        model.borrow_mut().is_desktop = false;
        assert!(!screen.centered());
        assert!(!screen.dock().bottom());
        assert!(!screen.dock().side());
        assert!(!screen.side().tabs_open());

        // Desktop without session ID keeps tabs closed even if side region is open.
        model.borrow_mut().is_desktop = true;
        model.borrow_mut().identity.params.id = None;
        view.toggle_side();
        assert!(!screen.side().tabs_open());
    }
}
