//! 1:1 port of `packages/app/src/shell/state/layout.tsx`
//! (including session key helpers from `packages/app/src/shell/state/helpers.ts`).

use crate::runtime::persistence::schema::{array, optional, record};
use crate::runtime::server::persistence::ServerKey;
use crate::runtime::server::scope::SessionStateKey;
use crate::runtime::server::types::Project;
use crate::shell::navigation::model::{
    NAVIGATION_DEFAULT_WIDTH, NavigationGrouping, PinnedSession, clamp_navigation_width,
    toggle_pinned,
};
use crate::shell::routes::session::require_server_key;
use crate::shell::state::scroll::{
    ScrollMap, ScrollPersistence, ScrollPersistenceOptions, SessionScroll,
    create_scroll_persistence,
};
use crate::shell::state::session_tabs::{
    SessionTabState, SessionTabs, close_session_tab, open_session_tab, preview_session_tab,
};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use url::form_urlencoded;

pub const DEFAULT_SIDEBAR_WIDTH: f64 = 344.0;

pub const DEFAULT_FILE_TREE_WIDTH: f64 = 200.0;

pub const DEFAULT_SESSION_WIDTH: f64 = 600.0;

pub const DEFAULT_DOCK_HEIGHT: f64 = 280.0;

pub const MAX_SESSION_KEYS: usize = 50;

pub const PENDING_MESSAGE_TTL_MS: u64 = 2 * 60 * 1000;

/// Partial project metadata plus local UI expansion state (`LocalProject`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LocalProject {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<Project>,
    pub worktree: String,
    pub expanded: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomeProjectSelection {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server: Option<ServerKey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
}

/// Per-tab dock and side region controls (`TabRegions`).
pub trait TabRegions {
    fn dock_opened(&self) -> bool;
    fn set_dock_opened(&mut self, opened: bool);
    fn dock_height(&self) -> Option<f64>;
    fn set_dock_height(&mut self, height: f64);
    fn side_opened(&self) -> bool;
    fn set_side_opened(&mut self, opened: bool);
    fn session_width(&self) -> Option<f64>;
    fn set_session_width(&mut self, width: f64);
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum LayoutRoute {
    Home,
    Agents,
    Settings,
    Connect,
    Draft {
        #[serde(rename = "draftID")]
        draft_id: String,
    },
    Session {
        #[serde(rename = "sessionId")]
        session_id: String,
        server: ServerKey,
    },
}

pub fn current_route(pathname: &str, search: &str) -> Result<LayoutRoute> {
    let parts: Vec<&str> = pathname.split('/').filter(|s| !s.is_empty()).collect();

    if parts.is_empty() {
        return Ok(LayoutRoute::Home);
    }
    match parts[0] {
        "agents" => return Ok(LayoutRoute::Agents),
        "settings" => return Ok(LayoutRoute::Settings),
        "connect" => return Ok(LayoutRoute::Connect),
        "new-session" => {
            let query = search.strip_prefix('?').unwrap_or(search);
            let draft_id = form_urlencoded::parse(query.as_bytes())
                .find(|(k, _)| k == "draftId")
                .map(|(_, v)| v.into_owned())
                .filter(|v| !v.is_empty());
            return match draft_id {
                Some(draft_id) => Ok(LayoutRoute::Draft { draft_id }),
                None => Ok(LayoutRoute::Home),
            };
        }
        "server"
            if parts.get(2) == Some(&"session")
                && parts.get(3).is_some_and(|id| !id.is_empty()) =>
        {
            return Ok(LayoutRoute::Session {
                session_id: parts[3].to_owned(),
                server: require_server_key(parts.get(1).copied())?,
            });
        }
        _ => {}
    }

    bail!("Unrecognised route!")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewMode {
    Git,
    Branch,
    Turn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffStyle {
    Unified,
    Split,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileTreeTab {
    Changes,
    All,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionViewEntry {
    pub scroll: ScrollMap,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_open: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_mode: Option<ReviewMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending_message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending_message_at: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SidebarLayout {
    pub opened: bool,
    pub width: f64,
    pub workspaces: BTreeMap<String, bool>,
    pub workspaces_default: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TerminalLayout {
    pub height: f64,
    pub opened: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewLayout {
    pub panel_opened: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff_style: Option<DiffStyle>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FileTreeLayout {
    pub opened: bool,
    pub width: f64,
    pub tab: FileTreeTab,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionLayout {
    pub width: f64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MobileSidebarLayout {
    pub opened: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NavigationLayout {
    pub opened: bool,
    pub width: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomeLayout {
    pub selection: HomeProjectSelection,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutState {
    pub sidebar: SidebarLayout,
    pub terminal: TerminalLayout,
    pub review: ReviewLayout,
    pub file_tree: FileTreeLayout,
    pub session: SessionLayout,
    pub mobile_sidebar: MobileSidebarLayout,
    pub navigation: NavigationLayout,
    pub session_tabs: BTreeMap<String, SessionTabs>,
    pub session_view: BTreeMap<String, SessionViewEntry>,
    pub home: HomeLayout,
}

pub fn initial_layout(server: Option<ServerKey>) -> LayoutState {
    LayoutState {
        sidebar: SidebarLayout {
            opened: false,
            width: DEFAULT_SIDEBAR_WIDTH,
            workspaces: BTreeMap::new(),
            workspaces_default: false,
        },
        terminal: TerminalLayout {
            height: DEFAULT_DOCK_HEIGHT,
            opened: false,
        },
        review: ReviewLayout {
            panel_opened: false,
            diff_style: None,
        },
        file_tree: FileTreeLayout {
            opened: false,
            width: DEFAULT_FILE_TREE_WIDTH,
            tab: FileTreeTab::Changes,
        },
        session: SessionLayout {
            width: DEFAULT_SESSION_WIDTH,
        },
        mobile_sidebar: MobileSidebarLayout { opened: false },
        navigation: NavigationLayout {
            opened: true,
            width: NAVIGATION_DEFAULT_WIDTH,
        },
        session_tabs: BTreeMap::new(),
        session_view: BTreeMap::new(),
        home: HomeLayout {
            selection: HomeProjectSelection {
                server,
                directory: None,
            },
        },
    }
}

fn finite_f64(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| n.is_finite())
}

fn decode_file_tree_tab(value: &Value) -> Option<FileTreeTab> {
    match value.as_str()? {
        "changes" => Some(FileTreeTab::Changes),
        "all" => Some(FileTreeTab::All),
        _ => None,
    }
}

fn decode_diff_style(value: &Value) -> Option<DiffStyle> {
    match value.as_str()? {
        "unified" => Some(DiffStyle::Unified),
        "split" => Some(DiffStyle::Split),
        _ => None,
    }
}

fn decode_review_mode(value: &Value) -> Option<ReviewMode> {
    match value.as_str()? {
        "git" => Some(ReviewMode::Git),
        "branch" => Some(ReviewMode::Branch),
        "turn" => Some(ReviewMode::Turn),
        _ => None,
    }
}

fn decode_session_scroll(value: &Value) -> Option<SessionScroll> {
    let obj = value.as_object()?;
    let x = obj.get("x").and_then(finite_f64)?;
    let y = obj.get("y").and_then(finite_f64)?;
    Some(SessionScroll { x, y })
}

fn decode_session_tabs_entry(value: &Value) -> Option<SessionTabs> {
    let obj = value.as_object()?;
    let all = array(obj.get("all"), |v| v.as_str().map(str::to_owned));
    let active = optional(obj.get("active"), |v| v.as_str().map(str::to_owned));
    Some(SessionTabs { all, active })
}

fn decode_session_view_entry(value: &Value) -> Option<SessionViewEntry> {
    let obj = value.as_object()?;
    let scroll = record(obj.get("scroll"), decode_session_scroll);

    let review_open = obj
        .get("reviewOpen")
        .map(|v| array(Some(v), |item| item.as_str().map(str::to_owned)));
    let review_mode = match obj.get("reviewMode") {
        None => None,
        Some(v) => Some(decode_review_mode(v)?),
    };
    let review_file = match obj.get("reviewFile") {
        None => None,
        Some(v) => Some(v.as_str()?.to_owned()),
    };
    let pending_message = match obj.get("pendingMessage") {
        None => None,
        Some(v) => Some(v.as_str()?.to_owned()),
    };
    let pending_message_at = match obj.get("pendingMessageAt") {
        None => None,
        Some(v) => Some(finite_f64(v)?),
    };

    Some(SessionViewEntry {
        scroll,
        review_open,
        review_mode,
        review_file,
        pending_message,
        pending_message_at,
    })
}

fn decode_strict_bool_record(value: &Value) -> Option<BTreeMap<String, bool>> {
    let obj = value.as_object()?;
    let mut out = BTreeMap::new();
    for (k, v) in obj {
        out.insert(k.clone(), v.as_bool()?);
    }
    Some(out)
}

fn dedupe_preserving_order(items: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    items
        .into_iter()
        .filter(|item| seen.insert(item.clone()))
        .collect()
}

/// Strict `layoutSchema` decoder (matches `Schema.decodeUnknownSync(layoutSchema)`).
pub fn decode_layout_schema(raw: &Value) -> Result<LayoutState> {
    let state: LayoutState = serde_json::from_value(raw.clone())?;
    if !state.sidebar.width.is_finite()
        || !state.terminal.height.is_finite()
        || !state.file_tree.width.is_finite()
        || !state.session.width.is_finite()
        || !state.navigation.width.is_finite()
    {
        bail!("Layout numeric dimensions must be finite");
    }
    for view in state.session_view.values() {
        if view.pending_message_at.is_some_and(|n| !n.is_finite()) {
            bail!("pendingMessageAt must be finite");
        }
        for pos in view.scroll.values() {
            if !pos.x.is_finite() || !pos.y.is_finite() {
                bail!("scroll coordinates must be finite");
            }
        }
    }
    Ok(state)
}

pub fn encode_layout(state: &LayoutState) -> Value {
    serde_json::to_value(state).unwrap_or(Value::Object(Map::new()))
}

/// Decodes persisted layout JSON with legacy migration and field-level recovery
/// (1:1 port of `Persistence.withInitial(layoutPersistence, initial)`).
pub fn decode_layout_with_initial(raw: &Value, initial: LayoutState) -> LayoutState {
    let Some(obj) = raw.as_object() else {
        return initial;
    };

    // 1. Pre-decode legacy migration pass (preserving excess properties on nested structs).
    let raw_sidebar = obj.get("sidebar").and_then(Value::as_object);
    let raw_review = obj.get("review").and_then(Value::as_object);
    let raw_file_tree = obj.get("fileTree").and_then(Value::as_object);

    // Raw fileTree decoded fields BEFORE fileTree migration (observed by review migration).
    let raw_file_tree_opened = raw_file_tree
        .and_then(|ft| ft.get("opened"))
        .and_then(Value::as_bool);
    let raw_file_tree_width = raw_file_tree
        .and_then(|ft| ft.get("width"))
        .and_then(finite_f64);
    let raw_file_tree_tab = raw_file_tree
        .and_then(|ft| ft.get("tab"))
        .and_then(decode_file_tree_tab);

    // Sidebar migration & recovery.
    let sidebar = match raw_sidebar {
        None => initial.sidebar,
        Some(sb) => {
            let opened = sb
                .get("opened")
                .and_then(Value::as_bool)
                .unwrap_or(initial.sidebar.opened);
            let width = sb
                .get("width")
                .and_then(finite_f64)
                .unwrap_or(initial.sidebar.width);
            let raw_ws = sb.get("workspaces");
            let (workspaces, migrated_ws_default) = match raw_ws {
                Some(Value::Bool(b)) => (BTreeMap::new(), Some(*b)),
                Some(v) => match decode_strict_bool_record(v) {
                    Some(map) => (map, None),
                    None => (initial.sidebar.workspaces, None),
                },
                None => (initial.sidebar.workspaces, None),
            };
            let workspaces_default = migrated_ws_default
                .or_else(|| sb.get("workspacesDefault").and_then(Value::as_bool))
                .unwrap_or(initial.sidebar.workspaces_default);
            SidebarLayout {
                opened,
                width,
                workspaces,
                workspaces_default,
            }
        }
    };

    // Terminal recovery.
    let terminal = match obj.get("terminal").and_then(Value::as_object) {
        None => initial.terminal,
        Some(term) => TerminalLayout {
            height: term
                .get("height")
                .and_then(finite_f64)
                .unwrap_or(initial.terminal.height),
            opened: term
                .get("opened")
                .and_then(Value::as_bool)
                .unwrap_or(initial.terminal.opened),
        },
    };

    // Review migration & recovery: only an existing review section inherits the old file-tree panel flag.
    let review = match raw_review {
        None => initial.review,
        Some(rev) => {
            let raw_panel_opened = rev.get("panelOpened").and_then(Value::as_bool);
            let migrated_panel_opened = raw_panel_opened.or(raw_file_tree_opened);
            let panel_opened = migrated_panel_opened.unwrap_or(initial.review.panel_opened);
            let diff_style = match rev.get("diffStyle") {
                Some(v) => decode_diff_style(v).or(initial.review.diff_style),
                None => initial.review.diff_style,
            };
            ReviewLayout {
                panel_opened,
                diff_style,
            }
        }
    };

    // FileTree migration & recovery.
    let file_tree = match raw_file_tree {
        None => initial.file_tree,
        Some(_) => {
            if raw_file_tree_tab.is_none() {
                let width = match raw_file_tree_width {
                    Some(260.0) => DEFAULT_FILE_TREE_WIDTH,
                    Some(w) => w,
                    None => initial.file_tree.width,
                };
                FileTreeLayout {
                    opened: true,
                    width,
                    tab: FileTreeTab::Changes,
                }
            } else {
                FileTreeLayout {
                    opened: raw_file_tree_opened.unwrap_or(initial.file_tree.opened),
                    width: raw_file_tree_width.unwrap_or(initial.file_tree.width),
                    tab: raw_file_tree_tab.unwrap_or(initial.file_tree.tab),
                }
            }
        }
    };

    // Session recovery.
    let session = match obj.get("session").and_then(Value::as_object) {
        None => initial.session,
        Some(sess) => SessionLayout {
            width: sess
                .get("width")
                .and_then(finite_f64)
                .unwrap_or(initial.session.width),
        },
    };

    // MobileSidebar recovery.
    let mobile_sidebar = match obj.get("mobileSidebar").and_then(Value::as_object) {
        None => initial.mobile_sidebar,
        Some(ms) => MobileSidebarLayout {
            opened: ms
                .get("opened")
                .and_then(Value::as_bool)
                .unwrap_or(initial.mobile_sidebar.opened),
        },
    };

    // Navigation recovery.
    let navigation = match obj.get("navigation").and_then(Value::as_object) {
        None => initial.navigation,
        Some(nav) => NavigationLayout {
            opened: nav
                .get("opened")
                .and_then(Value::as_bool)
                .unwrap_or(initial.navigation.opened),
            width: nav
                .get("width")
                .and_then(finite_f64)
                .unwrap_or(initial.navigation.width),
        },
    };

    // SessionTabs migration (filtered to SessionStateKey and deduplicated).
    let mut session_tabs = initial.session_tabs;
    if let Some(tabs_obj) = obj.get("sessionTabs").and_then(Value::as_object) {
        for (key, val) in tabs_obj {
            if !SessionStateKey::is(key) {
                continue;
            }
            let entry = decode_session_tabs_entry(val).unwrap_or_default();
            session_tabs.insert(
                key.clone(),
                SessionTabs {
                    all: dedupe_preserving_order(entry.all),
                    active: entry.active,
                },
            );
        }
    }

    // SessionView migration (filtered to SessionStateKey with per-entry fallback).
    let mut session_view = initial.session_view;
    if let Some(view_obj) = obj.get("sessionView").and_then(Value::as_object) {
        for (key, val) in view_obj {
            if !SessionStateKey::is(key) {
                continue;
            }
            let entry = decode_session_view_entry(val).unwrap_or_default();
            session_view.insert(key.clone(), entry);
        }
    }

    // Home selection recovery.
    let home = match obj
        .get("home")
        .and_then(Value::as_object)
        .and_then(|h| h.get("selection"))
        .and_then(Value::as_object)
    {
        None => initial.home,
        Some(sel) => HomeLayout {
            selection: HomeProjectSelection {
                server: sel
                    .get("server")
                    .and_then(Value::as_str)
                    .map(ServerKey::make)
                    .or(initial.home.selection.server),
                directory: sel
                    .get("directory")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .or(initial.home.selection.directory),
            },
        },
    };

    LayoutState {
        sidebar,
        terminal,
        review,
        file_tree,
        session,
        mobile_sidebar,
        navigation,
        session_tabs,
        session_view,
        home,
    }
}

/// Touches a session key before seeding scroll state (`ensureSessionKey`).
pub fn ensure_session_key<T, S>(key: &str, mut touch: T, mut seed: S) -> String
where
    T: FnMut(&str),
    S: FnMut(&str),
{
    touch(key);
    seed(key);
    key.to_owned()
}

/// Wraps a dynamic session key accessor so each read invokes `ensure` (`createSessionKeyReader`).
pub fn create_session_key_reader<K, E>(
    mut session_key: K,
    mut ensure: E,
) -> impl FnMut() -> String
where
    K: FnMut() -> String,
    E: FnMut(&str),
{
    move || {
        let value = session_key();
        ensure(&value);
        value
    }
}

pub struct PruneSessionKeysInput<'a> {
    pub keep: Option<&'a str>,
    pub max: usize,
    pub used: &'a HashMap<String, u64>,
    pub view: &'a [String],
    pub tabs: &'a [String],
}

/// Computes least-recently-used session keys to drop beyond `max`, always retaining `keep` (`pruneSessionKeys`).
pub fn prune_session_keys(input: PruneSessionKeysInput<'_>) -> Vec<String> {
    let Some(keep) = input.keep.filter(|k| !k.is_empty()) else {
        return Vec::new();
    };

    let mut seen = HashSet::new();
    let mut keys = Vec::new();
    for key in input.view.iter().chain(input.tabs.iter()) {
        if seen.insert(key.clone()) {
            keys.push(key.clone());
        }
    }

    if keys.len() <= input.max {
        return Vec::new();
    }

    let score = |key: &str| -> u64 {
        if key == keep {
            u64::MAX
        } else {
            input.used.get(key).copied().unwrap_or(0)
        }
    };

    keys.sort_by_key(|key| std::cmp::Reverse(score(key)));
    keys.into_iter().skip(input.max).collect()
}

#[derive(Clone, Debug, Default)]
struct SessionKeyUsage {
    active: Option<String>,
    pruned: bool,
    used: HashMap<String, u64>,
}

/// Headless layout state controller (1:1 port of `LayoutProvider` / `useLayout`).
pub struct LayoutController {
    store: Arc<Mutex<LayoutState>>,
    pinned: Vec<PinnedSession>,
    navigation_grouping: NavigationGrouping,
    navigation_expanded: BTreeMap<String, bool>,
    navigation_collapsed_sections: BTreeMap<String, bool>,
    session_tab_preview: BTreeMap<String, String>,
    home_search_focus: bool,
    scoped: Vec<String>,
    usage: SessionKeyUsage,
    scroll: ScrollPersistence,
}

impl LayoutController {
    pub fn new(initial: LayoutState) -> Self {
        let store = Arc::new(Mutex::new(initial));
        let snap_store = Arc::clone(&store);
        let flush_store = Arc::clone(&store);
        let scroll = create_scroll_persistence(ScrollPersistenceOptions {
            debounce_ms: Some(250),
            get_snapshot: Box::new(move |session_key| {
                snap_store
                    .lock()
                    .unwrap()
                    .session_view
                    .get(session_key)
                    .map(|v| v.scroll.clone())
            }),
            on_flush: Box::new(move |session_key, next| {
                let mut guard = flush_store.lock().unwrap();
                match guard.session_view.get_mut(session_key) {
                    None => {
                        guard.session_view.insert(
                            session_key.to_owned(),
                            SessionViewEntry {
                                scroll: next,
                                ..SessionViewEntry::default()
                            },
                        );
                    }
                    Some(entry) => {
                        for (k, v) in next {
                            entry.scroll.insert(k, v);
                        }
                    }
                }
            }),
        });

        Self {
            store,
            pinned: Vec::new(),
            navigation_grouping: NavigationGrouping::Attention,
            navigation_expanded: BTreeMap::new(),
            navigation_collapsed_sections: BTreeMap::new(),
            session_tab_preview: BTreeMap::new(),
            home_search_focus: false,
            scoped: Vec::new(),
            usage: SessionKeyUsage::default(),
            scroll,
        }
    }

    pub fn snapshot(&self) -> LayoutState {
        self.store.lock().unwrap().clone()
    }

    // --- Home ---

    pub fn home_selection(&self) -> HomeProjectSelection {
        self.store.lock().unwrap().home.selection.clone()
    }

    pub fn set_home_selection(&mut self, selection: HomeProjectSelection) {
        self.store.lock().unwrap().home.selection = selection;
    }

    pub fn request_home_search_focus(&mut self) {
        self.home_search_focus = true;
    }

    pub fn take_home_search_focus(&mut self) -> bool {
        let requested = self.home_search_focus;
        self.home_search_focus = false;
        requested
    }

    // --- Session state tracking & pruning ---

    pub fn track_session_state(&mut self, name: impl Into<String>) {
        let name = name.into();
        if !self.scoped.contains(&name) {
            self.scoped.push(name);
        }
    }

    pub fn scoped_store_names(&self) -> Vec<String> {
        let mut names = vec!["prompt".to_owned(), "file-view".to_owned()];
        names.extend(self.scoped.iter().cloned());
        names
    }

    pub fn prune(&mut self, keep: Option<&str>) -> Vec<String> {
        let (view_keys, tab_keys) = {
            let guard = self.store.lock().unwrap();
            (
                guard.session_view.keys().cloned().collect::<Vec<_>>(),
                guard.session_tabs.keys().cloned().collect::<Vec<_>>(),
            )
        };

        let drop = prune_session_keys(PruneSessionKeysInput {
            keep,
            max: MAX_SESSION_KEYS,
            used: &self.usage.used,
            view: &view_keys,
            tabs: &tab_keys,
        });

        if drop.is_empty() {
            return drop;
        }

        {
            let mut guard = self.store.lock().unwrap();
            for key in &drop {
                guard.session_view.remove(key);
                guard.session_tabs.remove(key);
            }
        }

        self.scroll.drop_keys(&drop);
        for key in &drop {
            self.session_tab_preview.remove(key);
            self.usage.used.remove(key);
        }

        drop
    }

    pub fn touch(&mut self, session_key: &str, now_ms: u64) -> Vec<String> {
        self.usage.active = Some(session_key.to_owned());
        self.usage.used.insert(session_key.to_owned(), now_ms);
        if self.usage.pruned {
            return Vec::new();
        }
        self.usage.pruned = true;
        self.prune(Some(session_key))
    }

    // --- File tree ---

    pub fn file_tree_opened(&self) -> bool {
        self.store.lock().unwrap().file_tree.opened
    }

    pub fn file_tree_width(&self) -> f64 {
        self.store.lock().unwrap().file_tree.width
    }

    pub fn open_file_tree(&mut self) {
        self.store.lock().unwrap().file_tree.opened = true;
    }

    pub fn close_file_tree(&mut self) {
        self.store.lock().unwrap().file_tree.opened = false;
    }

    pub fn toggle_file_tree(&mut self) {
        let mut guard = self.store.lock().unwrap();
        guard.file_tree.opened = !guard.file_tree.opened;
    }

    pub fn resize_file_tree(&mut self, width: f64) {
        self.store.lock().unwrap().file_tree.width = width;
    }

    // --- Session width ---

    pub fn session_width(&self) -> f64 {
        self.store.lock().unwrap().session.width
    }

    pub fn resize_session(&mut self, width: f64) {
        self.store.lock().unwrap().session.width = width;
    }

    // --- Navigation ---

    pub fn navigation_opened(&self) -> bool {
        self.store.lock().unwrap().navigation.opened
    }

    pub fn navigation_width(&self) -> f64 {
        clamp_navigation_width(self.store.lock().unwrap().navigation.width)
    }

    pub fn set_navigation_opened(&mut self, opened: bool) {
        self.store.lock().unwrap().navigation.opened = opened;
    }

    pub fn resize_navigation(&mut self, width: f64) {
        self.store.lock().unwrap().navigation.width = clamp_navigation_width(width);
    }

    pub fn pinned_list(&self) -> &[PinnedSession] {
        &self.pinned
    }

    pub fn is_pinned(&self, server: &str, session: &str) -> bool {
        self.pinned
            .iter()
            .any(|item| item.server == server && item.session == session)
    }

    pub fn toggle_pinned(&mut self, entry: PinnedSession) {
        self.pinned = toggle_pinned(&self.pinned, entry);
    }

    pub fn navigation_expanded(&self, key: &str) -> bool {
        self.navigation_expanded.get(key).copied().unwrap_or(true)
    }

    pub fn set_navigation_expanded(&mut self, key: impl Into<String>, expanded: bool) {
        self.navigation_expanded.insert(key.into(), expanded);
    }

    pub fn navigation_section_open(&self, id: &str) -> bool {
        !self
            .navigation_collapsed_sections
            .get(id)
            .copied()
            .unwrap_or(false)
    }

    pub fn navigation_grouping(&self) -> NavigationGrouping {
        self.navigation_grouping
    }

    pub fn set_navigation_grouping(&mut self, grouping: NavigationGrouping) {
        self.navigation_grouping = grouping;
    }

    pub fn toggle_navigation_section(&mut self, id: impl Into<String>) {
        let key = id.into();
        let next = !self
            .navigation_collapsed_sections
            .get(&key)
            .copied()
            .unwrap_or(false);
        self.navigation_collapsed_sections.insert(key, next);
    }

    // --- Mobile sidebar ---

    pub fn mobile_sidebar_opened(&self) -> bool {
        self.store.lock().unwrap().mobile_sidebar.opened
    }

    pub fn hide_mobile_sidebar(&mut self) {
        self.store.lock().unwrap().mobile_sidebar.opened = false;
    }

    pub fn show_mobile_sidebar(&mut self) {
        self.store.lock().unwrap().mobile_sidebar.opened = true;
    }

    pub fn toggle_mobile_sidebar(&mut self) {
        let mut guard = self.store.lock().unwrap();
        guard.mobile_sidebar.opened = !guard.mobile_sidebar.opened;
    }

    // --- Pending message ---

    pub fn set_pending_message(&mut self, session_key: &str, message_id: &str, now_ms: u64) {
        self.touch(session_key, now_ms);
        let inserted_new = {
            let mut guard = self.store.lock().unwrap();
            match guard.session_view.get_mut(session_key) {
                None => {
                    guard.session_view.insert(
                        session_key.to_owned(),
                        SessionViewEntry {
                            scroll: BTreeMap::new(),
                            pending_message: Some(message_id.to_owned()),
                            pending_message_at: Some(now_ms as f64),
                            ..SessionViewEntry::default()
                        },
                    );
                    true
                }
                Some(entry) => {
                    entry.pending_message = Some(message_id.to_owned());
                    entry.pending_message_at = Some(now_ms as f64);
                    false
                }
            }
        };
        if inserted_new {
            let keep = self
                .usage
                .active
                .clone()
                .unwrap_or_else(|| session_key.to_owned());
            self.prune(Some(&keep));
        }
    }

    pub fn consume_pending_message(&mut self, session_key: &str, now_ms: u64) -> Option<String> {
        let (message, at) = {
            let mut guard = self.store.lock().unwrap();
            let entry = guard.session_view.get_mut(session_key)?;
            let message = entry.pending_message.take();
            let at = entry.pending_message_at.take();
            (message, at)
        };

        let message = message?;
        let at = at?;
        if (now_ms as f64) - at > PENDING_MESSAGE_TTL_MS as f64 {
            return None;
        }
        Some(message)
    }

    // --- Side panel tabs ---

    pub fn panel_state(&self, session: &str) -> SessionTabs {
        self.store
            .lock()
            .unwrap()
            .session_tabs
            .get(session)
            .cloned()
            .unwrap_or_default()
    }

    pub fn panel_preview_tab(&self, session: &str) -> Option<String> {
        self.session_tab_preview.get(session).cloned()
    }

    fn apply_tab_state(&mut self, session: &str, next: SessionTabState) {
        self.store
            .lock()
            .unwrap()
            .session_tabs
            .insert(session.to_owned(), next.tabs);
        match next.preview {
            Some(p) => {
                self.session_tab_preview.insert(session.to_owned(), p);
            }
            None => {
                self.session_tab_preview.remove(session);
            }
        }
    }

    pub fn panel_open(
        &mut self,
        session: &str,
        tab: &str,
        launchers: &HashSet<&str>,
        first: bool,
    ) {
        let current = SessionTabState {
            tabs: self.panel_state(session),
            preview: self.session_tab_preview.get(session).cloned(),
        };
        let next = open_session_tab(&current, tab, launchers, first);
        self.apply_tab_state(session, next);
    }

    pub fn panel_preview(&mut self, session: &str, tab: &str, launchers: &HashSet<&str>) {
        let current = SessionTabState {
            tabs: self.panel_state(session),
            preview: self.session_tab_preview.get(session).cloned(),
        };
        let next = preview_session_tab(&current, tab, launchers);
        self.apply_tab_state(session, next);
    }

    pub fn panel_append(&mut self, session: &str, tab: &str) {
        let mut guard = self.store.lock().unwrap();
        match guard.session_tabs.get_mut(session) {
            None => {
                guard.session_tabs.insert(
                    session.to_owned(),
                    SessionTabs {
                        all: vec![tab.to_owned()],
                        active: None,
                    },
                );
            }
            Some(entry) => {
                if !entry.all.iter().any(|item| item == tab) {
                    entry.all.push(tab.to_owned());
                }
            }
        }
    }

    pub fn panel_focus(&mut self, session: &str, tab: &str) {
        let mut guard = self.store.lock().unwrap();
        match guard.session_tabs.get_mut(session) {
            None => {
                guard.session_tabs.insert(
                    session.to_owned(),
                    SessionTabs {
                        all: Vec::new(),
                        active: Some(tab.to_owned()),
                    },
                );
            }
            Some(entry) => {
                entry.active = Some(tab.to_owned());
            }
        }
    }

    pub fn panel_close(&mut self, session: &str, tab: &str) {
        let Some(current_tabs) = self.store.lock().unwrap().session_tabs.get(session).cloned()
        else {
            return;
        };
        let next = close_session_tab(
            &SessionTabState {
                tabs: current_tabs,
                preview: self.session_tab_preview.get(session).cloned(),
            },
            tab,
        );
        self.apply_tab_state(session, next);
    }

    pub fn panel_copy(&mut self, from: &str, to: &str, now_ms: u64) {
        self.usage.used.insert(to.to_owned(), now_ms);
        self.scroll.flush(from);
        let (copied_tabs, copied_scroll) = {
            let guard = self.store.lock().unwrap();
            let tabs = guard
                .session_tabs
                .get(from)
                .cloned()
                .unwrap_or_default();
            let scroll = guard
                .session_view
                .get(from)
                .map(|v| v.scroll.clone())
                .unwrap_or_default();
            (tabs, scroll)
        };
        let preview = self.session_tab_preview.get(from).cloned();
        self.scroll.drop_keys(&[to.to_owned()]);
        {
            let mut guard = self.store.lock().unwrap();
            guard.session_tabs.insert(to.to_owned(), copied_tabs);
            guard.session_view.insert(
                to.to_owned(),
                SessionViewEntry {
                    scroll: copied_scroll,
                    ..SessionViewEntry::default()
                },
            );
        }
        match preview {
            Some(p) => {
                self.session_tab_preview.insert(to.to_owned(), p);
            }
            None => {
                self.session_tab_preview.remove(to);
            }
        }
        let keep = self.usage.active.clone().unwrap_or_else(|| to.to_owned());
        self.prune(Some(&keep));
    }

    pub fn set_tabs_active(&mut self, session: &str, tab: Option<String>) {
        let mut guard = self.store.lock().unwrap();
        match guard.session_tabs.get_mut(session) {
            None => {
                guard.session_tabs.insert(
                    session.to_owned(),
                    SessionTabs {
                        all: Vec::new(),
                        active: tab,
                    },
                );
            }
            Some(entry) => {
                entry.active = tab;
            }
        }
    }

    pub fn set_tabs_all(&mut self, session: &str, all: Vec<String>) {
        let preview_missing = self
            .session_tab_preview
            .get(session)
            .is_some_and(|p| !all.contains(p));
        {
            let mut guard = self.store.lock().unwrap();
            match guard.session_tabs.get_mut(session) {
                None => {
                    guard
                        .session_tabs
                        .insert(session.to_owned(), SessionTabs { all, active: None });
                }
                Some(entry) => {
                    entry.all = all;
                }
            }
        }
        if preview_missing {
            self.session_tab_preview.remove(session);
        }
    }

    /// Rewrites every stored key, the selected tab and the preview together; keys that collapse into one dedupe.
    pub fn remap_tabs<F>(&mut self, session: &str, rewrite: F)
    where
        F: Fn(&str) -> String,
    {
        let Some(current) = self.store.lock().unwrap().session_tabs.get(session).cloned() else {
            return;
        };
        let all = dedupe_preserving_order(current.all.iter().map(|t| rewrite(t)).collect());
        let active = current.active.as_deref().map(&rewrite);
        let preview = self.session_tab_preview.get(session).cloned();
        // A preview that collapses into a kept tab becomes that kept tab: kept wins.
        let kept: HashSet<String> = current
            .all
            .iter()
            .filter(|tab| Some(tab.as_str()) != preview.as_deref())
            .map(|tab| rewrite(tab))
            .collect();
        let renamed = preview.as_deref().map(&rewrite);
        let next_preview = match renamed {
            Some(r) if kept.contains(&r) => None,
            other => other,
        };
        if all == current.all && active == current.active && next_preview == preview {
            return;
        }
        self.apply_tab_state(
            session,
            SessionTabState {
                tabs: SessionTabs { all, active },
                preview: next_preview,
            },
        );
    }

    pub fn move_tab(&mut self, session: &str, tab: &str, to: usize) {
        let mut guard = self.store.lock().unwrap();
        let Some(current) = guard.session_tabs.get_mut(session) else {
            return;
        };
        let Some(index) = current.all.iter().position(|f| f == tab) else {
            return;
        };
        let item = current.all.remove(index);
        let target = to.min(current.all.len());
        current.all.insert(target, item);
    }

    // --- Scroll ---

    pub fn scroll(&self, session: &str, tab: &str) -> Option<SessionScroll> {
        self.scroll.scroll(session, tab)
    }

    pub fn set_scroll(&self, session: &str, tab: &str, pos: SessionScroll) {
        self.scroll.set_scroll(session, tab, pos);
    }

    pub fn flush_scroll(&self) {
        self.scroll.flush_all();
    }

    pub fn dispose(&self) {
        self.scroll.dispose();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn settings_connect_and_agents_have_their_own_layout_routes() {
        assert_eq!(current_route("/settings", "").unwrap(), LayoutRoute::Settings);
        assert_eq!(current_route("/connect", "").unwrap(), LayoutRoute::Connect);
        assert_eq!(current_route("/agents", "").unwrap(), LayoutRoute::Agents);
    }

    fn decode_default(raw: &Value) -> LayoutState {
        decode_layout_with_initial(raw, initial_layout(Some(ServerKey::make("local"))))
    }

    #[test]
    fn uses_supplied_initial_preferences_after_legacy_migration() {
        let mut initial = initial_layout(Some(ServerKey::make("remote")));
        initial.sidebar.width = 420.0;
        initial.file_tree.width = 300.0;
        initial.review.panel_opened = true;

        assert_eq!(decode_layout_with_initial(&json!({}), initial.clone()), initial);
        assert_eq!(
            decode_layout_with_initial(&json!({ "sidebar": { "width": "bad" } }), initial.clone())
                .sidebar
                .width,
            420.0
        );
        assert_eq!(
            decode_layout_with_initial(&json!({ "fileTree": { "width": 260 } }), initial.clone())
                .file_tree
                .width,
            200.0
        );
        assert_eq!(
            decode_layout_with_initial(&json!({ "fileTree": {} }), initial.clone())
                .file_tree
                .width,
            300.0
        );
        assert!(
            !decode_layout_with_initial(
                &json!({ "review": {}, "fileTree": { "opened": false } }),
                initial
            )
            .review
            .panel_opened
        );
        assert!(decode_layout_schema(&json!({})).is_err());
    }

    #[test]
    fn restores_shipped_defaults_for_missing_and_invalid_fields() {
        let defaults = decode_default(&json!({}));
        assert_eq!(
            defaults,
            LayoutState {
                sidebar: SidebarLayout {
                    opened: false,
                    width: 344.0,
                    workspaces: BTreeMap::new(),
                    workspaces_default: false,
                },
                terminal: TerminalLayout {
                    height: 280.0,
                    opened: false,
                },
                review: ReviewLayout {
                    panel_opened: false,
                    diff_style: None,
                },
                file_tree: FileTreeLayout {
                    opened: false,
                    width: 200.0,
                    tab: FileTreeTab::Changes,
                },
                session: SessionLayout { width: 600.0 },
                mobile_sidebar: MobileSidebarLayout { opened: false },
                navigation: NavigationLayout {
                    opened: true,
                    width: 272.0,
                },
                session_tabs: BTreeMap::new(),
                session_view: BTreeMap::new(),
                home: HomeLayout {
                    selection: HomeProjectSelection {
                        server: Some(ServerKey::make("local")),
                        directory: None,
                    },
                },
            }
        );

        assert_eq!(
            decode_default(&json!({ "navigation": { "opened": false, "width": 300 } })).navigation,
            NavigationLayout {
                opened: false,
                width: 300.0,
            }
        );

        assert_eq!(
            decode_default(&json!({
                "sidebar": { "width": "bad" },
                "terminal": null,
                "session": { "width": null },
                "review": { "panelOpened": "bad" }
            })),
            defaults
        );
    }

    #[test]
    fn migrates_old_sidebar_and_panel_settings_and_writes_current_fields() {
        let value = decode_default(&json!({
            "sidebar": { "workspaces": true },
            "review": {},
            "fileTree": { "opened": true, "width": 260 }
        }));
        assert_eq!(
            value.sidebar,
            SidebarLayout {
                opened: false,
                width: 344.0,
                workspaces: BTreeMap::new(),
                workspaces_default: true,
            }
        );
        assert_eq!(
            value.review,
            ReviewLayout {
                panel_opened: true,
                diff_style: None,
            }
        );
        assert_eq!(
            value.file_tree,
            FileTreeLayout {
                opened: true,
                width: 200.0,
                tab: FileTreeTab::Changes,
            }
        );
        let encoded = encode_layout(&value);
        assert_eq!(decode_layout_schema(&encoded).unwrap(), value);
        assert_eq!(decode_default(&encoded), value);

        assert!(
            !decode_default(&json!({ "fileTree": { "opened": true } }))
                .review
                .panel_opened
        );

        let current = decode_default(&json!({
            "review": { "panelOpened": false },
            "fileTree": { "opened": true, "width": 260, "tab": "all" }
        }));
        assert_eq!(
            current.review,
            ReviewLayout {
                panel_opened: false,
                diff_style: None,
            }
        );
        assert_eq!(
            current.file_tree,
            FileTreeLayout {
                opened: true,
                width: 260.0,
                tab: FileTreeTab::All,
            }
        );
    }

    #[test]
    fn distinguishes_an_invalid_panel_field_from_an_invalid_review_section() {
        let file_tree = json!({ "opened": true, "tab": "all" });
        assert!(
            decode_default(&json!({
                "review": { "panelOpened": "bad" },
                "fileTree": file_tree
            }))
            .review
            .panel_opened
        );
        assert!(
            !decode_default(&json!({
                "review": null,
                "fileTree": file_tree
            }))
            .review
            .panel_opened
        );
    }

    #[test]
    fn preserves_whole_record_and_whole_entry_recovery_for_strict_fields() {
        let key = "local\0L3Byb2plY3Q/session";
        let scroll = json!({ "good": { "x": 1, "y": 2 }, "bad": { "x": "bad", "y": 3 } });
        let decoded = decode_default(&json!({
            "sidebar": { "workspaces": { "good": true, "bad": "bad" } },
            "sessionView": { key: { "scroll": scroll, "pendingMessage": "message" } }
        }));
        assert_eq!(decoded.sidebar.workspaces, BTreeMap::new());
        assert_eq!(
            decoded.session_view.get(key),
            Some(&SessionViewEntry {
                scroll: BTreeMap::new(),
                pending_message: Some("message".to_owned()),
                ..SessionViewEntry::default()
            })
        );

        let bad_entry = decode_default(&json!({
            "sessionView": { key: { "scroll": { "good": { "x": 1, "y": 2 } }, "pendingMessage": 5 } }
        }));
        assert_eq!(
            bad_entry.session_view,
            BTreeMap::from([(key.to_owned(), SessionViewEntry::default())])
        );
    }

    #[test]
    fn keeps_scoped_state_and_salvages_valid_tab_entries() {
        let key = "local\0L3Byb2plY3Q/session";
        let value = decode_default(&json!({
            "sessionTabs": {
                "old": { "all": ["old"] },
                key: { "all": ["a", null, "a", "b", "btw"], "active": "btw" }
            },
            "sessionView": {
                "old": { "scroll": {} },
                key: { "scroll": {} }
            }
        }));

        // Transient tabs leave once the side region stops listing them, not during migration.
        assert_eq!(
            value.session_tabs,
            BTreeMap::from([(
                key.to_owned(),
                SessionTabs {
                    all: vec!["a".to_owned(), "b".to_owned(), "btw".to_owned()],
                    active: Some("btw".to_owned()),
                }
            )])
        );
        assert_eq!(
            value.session_view,
            BTreeMap::from([(key.to_owned(), SessionViewEntry::default())])
        );
    }

    #[test]
    fn session_keys_touch_before_seeding_scroll_state_and_follow_a_changing_accessor() {
        let calls: RefCell<Vec<String>> = RefCell::new(Vec::new());
        assert_eq!(
            ensure_session_key(
                "dir/a",
                |key| calls.borrow_mut().push(format!("touch:{key}")),
                |key| calls.borrow_mut().push(format!("seed:{key}")),
            ),
            "dir/a"
        );
        assert_eq!(*calls.borrow(), vec!["touch:dir/a", "seed:dir/a"]);

        let seen: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
        let key = Rc::new(RefCell::new("dir/one".to_owned()));
        let key_reader = Rc::clone(&key);
        let seen_writer = Rc::clone(&seen);
        let mut read = create_session_key_reader(
            move || key_reader.borrow().clone(),
            move |value| seen_writer.borrow_mut().push(value.to_owned()),
        );
        assert!(seen.borrow().is_empty());
        assert_eq!(read(), "dir/one");
        *key.borrow_mut() = "dir/two".to_owned();
        assert_eq!(read(), "dir/two");
        assert_eq!(*seen.borrow(), vec!["dir/one", "dir/two"]);
    }

    #[test]
    fn prune_session_keys_keeps_active_drops_lowest_used_and_never_prunes_without_active() {
        let used = HashMap::from([
            ("k1".to_owned(), 1),
            ("k2".to_owned(), 2),
            ("k3".to_owned(), 3),
            ("k4".to_owned(), 4),
        ]);
        let view = vec!["k1".to_owned(), "k2".to_owned(), "k4".to_owned()];
        let tabs = vec!["k1".to_owned(), "k3".to_owned(), "k4".to_owned()];

        assert_eq!(
            prune_session_keys(PruneSessionKeysInput {
                keep: Some("k4"),
                max: 3,
                used: &used,
                view: &view,
                tabs: &tabs,
            }),
            vec!["k1"]
        );
        assert_eq!(
            prune_session_keys(PruneSessionKeysInput {
                keep: None,
                max: 1,
                used: &used,
                view: &view,
                tabs: &tabs,
            }),
            Vec::<String>::new()
        );
    }
}
