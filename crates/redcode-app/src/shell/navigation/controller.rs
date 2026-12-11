//! 1:1 port of `packages/app/src/shell/navigation/controller.tsx`.
//!
//! Headless shared state controller for the navigation rail and sidemenu (Rule 6: no DOM/JSX):
//! session statuses, active-execution timestamps, navigation tree, VCS pre-sync, background work
//! badge, keyboard commands (`sidebar.toggle`, `session.previous/next`, `session.awaiting.next`,
//! `project.previous/next`, `agents.open`), pin/hide/archive/remove operations, and `Navigation`
//! context provider.

use crate::home::sessions::records::HomeProjectLike;
use crate::runtime::i18n::language::LanguageContext;
use crate::runtime::server::health::ServerHealth;
use crate::runtime::server::registry::{
    ServerConnection, ServerConnectionAny, ServerConnectionKey, ServersRegistry,
};
use crate::runtime::server::runtime::{EnrichedProject, ServerCtx, ServerCtxProjects};
use crate::schema::form::Info as FormInfo;
use crate::schema::location;
use crate::schema::permission::Request as PermissionRequest;
use crate::schema::session::Info as SessionInfo;
use crate::session::requests::session_request_tree::is_session_form;
use crate::settings::model::SettingsModel;
use crate::settings::route::{SettingsRootOrExtensionTab, SettingsRootTab, SettingsView};
use crate::settings::surface::SettingsSurfaceState;
use crate::shell::commands::command::{CommandController, CommandOption};
use crate::shell::layout::helpers::{HomeProjectDialogResult, home_project_directories};
use crate::shell::navigation::model::{
    ActivityGroupId, NavigationGrouping, NavigationInput, NavigationProjectLike, NavigationTree,
    PinnedSession, SessionStatus, SessionStatusSignals, build_navigation_tree,
    navigation_project_key, navigation_session_order, next_session_awaiting_user, session_status,
    step_navigation,
};
use crate::shell::notifications::notification::ServerNotificationState;
use crate::shell::state::layout::{HomeProjectSelection, LayoutController, LayoutRoute};
use crate::shell::tabs::tabs::{SessionTab, TabsController};
use crate::ui::context::helper::{SimpleContext, create_simple_context};
use anyhow::Result;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::ops::Deref;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub const NAVIGATION_CONTEXT_NAME: &str = "Navigation";
pub const HELP_ISSUE_URL: &str = "https://github.com/reddb-io/redcode/issues/new";

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type DirectorySelectCallback = Box<dyn FnOnce(HomeProjectDialogResult) + Send>;

fn system_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Stable cache key for a session `location::Ref` (`locationKey` in `@opencode/client/solid`).
pub fn location_key(loc: &location::Ref) -> String {
    match &loc.workspace_id {
        Some(ws) if !ws.as_str().is_empty() => {
            format!("{}\0{}", loc.directory.as_str(), ws.as_str())
        }
        _ => loc.directory.as_str().to_owned(),
    }
}

/// `Send + Sync` projection of [`ServerCtx`] holding the project and notification handles
/// consumed by [`NavigationController`].
#[derive(Clone)]
pub struct NavigationServerCtx {
    pub projects: ServerCtxProjects,
    pub notification: Arc<ServerNotificationState>,
}

impl From<&ServerCtx> for NavigationServerCtx {
    fn from(ctx: &ServerCtx) -> Self {
        Self {
            projects: ctx.projects().clone(),
            notification: Arc::clone(ctx.notification()),
        }
    }
}

/// Wrapper adapting [`EnrichedProject`] to [`HomeProjectLike`] and [`NavigationProjectLike`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavigationProjectItem(pub EnrichedProject);

impl Deref for NavigationProjectItem {
    type Target = EnrichedProject;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl HomeProjectLike for NavigationProjectItem {
    fn id(&self) -> Option<&str> {
        self.0.id.as_deref()
    }

    fn worktree(&self) -> &str {
        &self.0.worktree
    }

    fn sandboxes(&self) -> &[String] {
        &self.0.sandboxes
    }
}

impl NavigationProjectLike for NavigationProjectItem {
    fn name(&self) -> Option<&str> {
        self.0.name.as_deref()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BackgroundSession {
    pub server: ServerConnectionAny,
    pub session: SessionInfo,
}

#[derive(Clone, Debug, Default)]
pub struct OpenSessionOptions {
    pub background: bool,
    pub server: Option<ServerConnectionAny>,
}

/// Host services consumed by [`NavigationController`] (server contexts, health, session index,
/// server data queries, project actions, directory picker, router navigation, settings surface,
/// and external links).
pub trait NavigationHost: Send + Sync {
    fn server_health(&self, _server: &ServerConnectionKey) -> Option<ServerHealth> {
        None
    }

    fn server_ctx(&self, _server: &ServerConnectionKey) -> Option<NavigationServerCtx> {
        None
    }

    fn ensure_server_ctx(&self, server: &ServerConnectionAny) -> Option<NavigationServerCtx> {
        self.server_ctx(&ServerConnection::key(server))
    }

    fn add_projects(&self, server: &ServerConnectionAny, directories: &[String]) {
        let Some(first) = directories.first().filter(|d| !d.is_empty()) else {
            return;
        };
        if let Some(ctx) = self.ensure_server_ctx(server) {
            for dir in directories {
                ctx.projects.open(dir);
            }
            ctx.projects.touch(first);
        }
    }

    fn sessions(&self, _server: &ServerConnectionKey) -> Vec<SessionInfo> {
        Vec::new()
    }

    fn loading(&self, _server: &ServerConnectionKey) -> bool {
        false
    }

    fn session_root(&self, _server: &ServerConnectionKey, session_id: &str) -> String {
        session_id.to_owned()
    }

    fn session_get(&self, _server: &ServerConnectionKey, _session_id: &str) -> Option<SessionInfo> {
        None
    }

    fn active_sessions(&self, _server: &ServerConnectionKey) -> Vec<String> {
        Vec::new()
    }

    fn permission_sessions(&self, _server: &ServerConnectionKey) -> Vec<String> {
        Vec::new()
    }

    fn permission_list(
        &self,
        _server: &ServerConnectionKey,
        _session_id: &str,
    ) -> Vec<PermissionRequest> {
        Vec::new()
    }

    fn form_sessions(&self, _server: &ServerConnectionKey) -> Vec<String> {
        Vec::new()
    }

    fn form_list(&self, _server: &ServerConnectionKey, _session_id: &str) -> Vec<FormInfo> {
        Vec::new()
    }

    fn pending_has_non_synthetic(
        &self,
        _server: &ServerConnectionKey,
        _session_id: &str,
    ) -> bool {
        false
    }

    fn has_vcs_info(&self, _server: &ServerConnectionKey, _location_key: &str) -> bool {
        false
    }

    fn sync_vcs(&self, _server: &ServerConnectionKey, _location: &location::Ref) {}

    fn sync_session_messages(&self, _server: &ServerConnectionKey, _session_id: &str) {}

    fn remember_session(&self, _server: &ServerConnectionKey, _session: &SessionInfo) {}

    fn rename_session(
        &self,
        _server: &ServerConnectionAny,
        _session: &SessionInfo,
        _title: &str,
    ) -> BoxFuture<bool> {
        Box::pin(async { false })
    }

    fn archive_session(
        &self,
        _server: &ServerConnectionKey,
        _session_id: &str,
        _archived: bool,
    ) -> BoxFuture<()> {
        Box::pin(async {})
    }

    fn remove_session(&self, _server: &ServerConnectionKey, _session_id: &str) -> BoxFuture<()> {
        Box::pin(async {})
    }

    fn new_session(&self, _server: &ServerConnectionAny, _worktree: &str) {}

    fn unseen_project_count(
        &self,
        _server: &ServerConnectionAny,
        _project: &EnrichedProject,
    ) -> usize {
        0
    }

    fn pick_directories(
        &self,
        _server: &ServerConnectionAny,
        _title: &str,
        _multiple: bool,
        _on_select: DirectorySelectCallback,
    ) {
    }

    fn navigate(&self, _path: &str) {}

    fn open_settings(&self, _tab: Option<&str>) {}

    fn show_command_palette(&self) {}

    fn open_external(&self, _url: &str) {}

    fn now_ms(&self) -> u64 {
        system_now_ms()
    }
}

/// Input dependencies for [`create_navigation_controller`].
pub struct NavigationControllerInput {
    pub layout: Arc<Mutex<LayoutController>>,
    pub servers: Arc<ServersRegistry>,
    pub tabs: Arc<Mutex<TabsController>>,
    pub command: Arc<Mutex<CommandController>>,
    pub language: LanguageContext,
    pub settings: SettingsModel,
    pub settings_surface: Arc<Mutex<SettingsSurfaceState>>,
    pub route: Arc<Mutex<LayoutRoute>>,
    pub mobile: Arc<AtomicBool>,
    pub host: Arc<dyn NavigationHost>,
}

#[derive(Default)]
struct NavigationLocalState {
    query: String,
    show_all: HashMap<String, bool>,
    since: HashMap<String, u64>,
    hidden: HashSet<String>,
}

struct NavigationControllerInner {
    layout: Arc<Mutex<LayoutController>>,
    servers: Arc<ServersRegistry>,
    tabs: Arc<Mutex<TabsController>>,
    command: Arc<Mutex<CommandController>>,
    language: LanguageContext,
    settings: SettingsModel,
    settings_surface: Arc<Mutex<SettingsSurfaceState>>,
    route: Arc<Mutex<LayoutRoute>>,
    mobile: Arc<AtomicBool>,
    host: Arc<dyn NavigationHost>,
    state: Mutex<NavigationLocalState>,
    registration_ids: Mutex<Vec<u64>>,
}

/// Headless navigation controller matching `createNavigationController` / `NavigationController`.
#[derive(Clone)]
pub struct NavigationController {
    inner: Arc<NavigationControllerInner>,
}

impl NavigationController {
    pub fn language(&self) -> &LanguageContext {
        &self.inner.language
    }

    pub fn mobile(&self) -> bool {
        self.inner.mobile.load(Ordering::SeqCst)
    }

    pub fn set_mobile(&self, mobile: bool) {
        self.inner.mobile.store(mobile, Ordering::SeqCst);
    }

    pub fn server(&self) -> Option<ServerConnectionAny> {
        let visible = self.inner.servers.visible();
        let selected = self.inner.layout.lock().unwrap().home_selection().server;
        selected
            .and_then(|key| {
                visible
                    .iter()
                    .find(|item| ServerConnection::key(item) == key)
                    .cloned()
            })
            .or_else(|| visible.into_iter().next())
    }

    pub fn server_key(&self) -> Option<ServerConnectionKey> {
        self.server().map(|conn| ServerConnection::key(&conn))
    }

    pub fn context(&self) -> Option<NavigationServerCtx> {
        let key = self.server_key()?;
        self.inner.host.server_ctx(&key)
    }

    pub fn loading(&self) -> bool {
        let Some(key) = self.server_key() else {
            return false;
        };
        self.inner.host.loading(&key)
    }

    pub fn sessions(&self) -> Vec<SessionInfo> {
        let Some(key) = self.server_key() else {
            return Vec::new();
        };
        self.inner.host.sessions(&key)
    }

    pub fn session_unread(&self, session_id: &str) -> bool {
        self.context()
            .is_some_and(|ctx| ctx.notification.session_unseen_count(session_id) > 0)
    }

    /// Computes one urgent status per root session; subagent requests roll up to their root.
    pub fn statuses(&self) -> HashMap<String, SessionStatus> {
        let Some(key) = self.server_key() else {
            return HashMap::new();
        };
        let Some(ctx) = self.inner.host.server_ctx(&key) else {
            return HashMap::new();
        };

        let roots = |ids: Vec<String>| -> HashSet<String> {
            ids.into_iter()
                .map(|id| self.inner.host.session_root(&key, &id))
                .collect()
        };

        let auto_approve = self.inner.settings.permissions().auto_approve();
        let approval_ids: Vec<String> = self
            .inner
            .host
            .permission_sessions(&key)
            .into_iter()
            .filter(|id| {
                self.inner
                    .host
                    .permission_list(&key, id)
                    .iter()
                    .any(|req| {
                        !auto_approve
                            || req
                                .metadata
                                .as_ref()
                                .and_then(|m| m.get("protected"))
                                .is_some()
                    })
            })
            .collect();
        let approval = roots(approval_ids);

        let input_ids: Vec<String> = self
            .inner
            .host
            .form_sessions(&key)
            .into_iter()
            .filter(|id| {
                self.inner
                    .host
                    .form_list(&key, id)
                    .iter()
                    .any(is_session_form)
            })
            .collect();
        let input = roots(input_ids);

        let working = roots(self.inner.host.active_sessions(&key));

        let mut map = HashMap::new();
        for session in self.inner.host.sessions(&key) {
            let id = session.id.as_str();
            let failed = ctx
                .notification
                .session_all(id)
                .last()
                .is_some_and(|n| n.is_error());
            let done = ctx.notification.session_unseen_count(id) > 0;
            let status = session_status(SessionStatusSignals {
                approval: approval.contains(id),
                input: input.contains(id),
                working: working.contains(id),
                queued: self.inner.host.pending_has_non_synthetic(&key, id),
                failed,
                done,
            });
            if let Some(status) = status {
                map.insert(id.to_owned(), status);
            }
        }
        map
    }

    pub fn session_status(&self, session_id: &str) -> Option<SessionStatus> {
        self.statuses().get(session_id).copied()
    }

    /// Updates `since` timestamps for currently active sessions, preserving first-seen timestamps
    /// and dropping sessions that are no longer running.
    pub fn sync_active_since(&self) {
        let active = self
            .server_key()
            .map(|key| self.inner.host.active_sessions(&key))
            .unwrap_or_default();
        let now = self.inner.host.now_ms();
        let mut state = self.inner.state.lock().unwrap();
        let next: HashMap<String, u64> = active
            .into_iter()
            .map(|id| {
                let first_seen = state.since.get(&id).copied().unwrap_or(now);
                (id, first_seen)
            })
            .collect();
        state.since = next;
    }

    fn pinned_for_server(&self) -> Vec<String> {
        let Some(server) = self.server_key() else {
            return Vec::new();
        };
        let layout = self.inner.layout.lock().unwrap();
        layout
            .pinned_list()
            .iter()
            .filter(|item| item.server == server.as_str())
            .map(|item| item.session.clone())
            .collect()
    }

    pub fn tree(&self) -> NavigationTree<NavigationProjectItem> {
        let projects: Vec<NavigationProjectItem> = self
            .context()
            .map(|ctx| {
                ctx.projects
                    .list()
                    .into_iter()
                    .map(NavigationProjectItem)
                    .collect()
            })
            .unwrap_or_default();
        let sessions = self.sessions();
        let pinned_owned = self.pinned_for_server();
        let pinned_refs: Vec<&str> = pinned_owned.iter().map(String::as_str).collect();
        let statuses = self.statuses();

        let (grouping, expanded_map) = {
            let layout = self.inner.layout.lock().unwrap();
            let grouping = layout.navigation_grouping();
            let expanded_map: HashMap<String, bool> = projects
                .iter()
                .map(|p| {
                    let key = navigation_project_key(&p.worktree);
                    let expanded = layout.navigation_expanded(&key);
                    (key, expanded)
                })
                .collect();
            (grouping, expanded_map)
        };

        let (query, show_all_map, hidden_set) = {
            let state = self.inner.state.lock().unwrap();
            (
                state.query.clone(),
                state.show_all.clone(),
                state.hidden.clone(),
            )
        };

        let mut input = NavigationInput::new(&projects, &sessions, &pinned_refs);
        input.grouping = Some(grouping);
        input.query = Some(&query);
        input.expanded = Some(Box::new(move |key| {
            expanded_map.get(key).copied().unwrap_or(true)
        }));
        input.show_all = Some(Box::new(move |key| {
            show_all_map.get(key).copied().unwrap_or(false)
        }));
        input.hidden = Some(&hidden_set);
        input.status = Some(Box::new(move |id| statuses.get(id).copied()));
        build_navigation_tree(input)
    }

    /// Pre-syncs VCS metadata once per unique visible session `location::Ref` while the navigation
    /// panel/drawer is open.
    pub fn sync_visible_vcs(&self) {
        if !self.panel_opened() {
            return;
        }
        let Some(key) = self.server_key() else {
            return;
        };
        if self.inner.host.server_ctx(&key).is_none() {
            return;
        }

        let current = self.tree();
        let is_open = |id: &str| {
            current.filtered || self.inner.layout.lock().unwrap().navigation_section_open(id)
        };

        let mut visible = Vec::new();
        if is_open("pinned") {
            visible.extend(current.pinned.iter());
        }
        match current.grouping {
            NavigationGrouping::Attention => {
                for group in &current.activity {
                    let id = match group.id {
                        ActivityGroupId::Attention => "attention",
                        ActivityGroupId::Working => "working",
                        ActivityGroupId::Other => "other",
                    };
                    if is_open(id) {
                        visible.extend(group.items.iter());
                    }
                }
            }
            NavigationGrouping::Projects => {
                if is_open("projects") {
                    for project in &current.projects {
                        if project.expanded {
                            visible.extend(project.sessions.iter());
                        }
                    }
                }
                if is_open("recents") {
                    visible.extend(current.recents.iter());
                }
            }
        }

        let mut unique_order: Vec<String> = Vec::new();
        let mut unique_locations: HashMap<String, location::Ref> = HashMap::new();
        for item in visible {
            let loc_key = location_key(&item.session.location);
            if !unique_locations.contains_key(&loc_key) {
                unique_order.push(loc_key.clone());
            }
            unique_locations.insert(loc_key, item.session.location.clone());
        }

        for loc_key in unique_order {
            if let Some(loc) = unique_locations.get(&loc_key)
                && !self.inner.host.has_vcs_info(&key, &loc_key)
            {
                self.inner.host.sync_vcs(&key, loc);
            }
        }
    }

    /// Root session currently displayed by the active route when it belongs to this server.
    pub fn current_session(&self) -> Option<String> {
        let route = self.inner.route.lock().unwrap().clone();
        let server_key = self.server_key()?;
        match route {
            LayoutRoute::Session { server, session_id } if server == server_key => {
                if self.inner.host.server_ctx(&server_key).is_some() {
                    Some(self.inner.host.session_root(&server_key, &session_id))
                } else {
                    Some(session_id)
                }
            }
            _ => None,
        }
    }

    pub fn current_project(&self) -> Option<String> {
        let id = self.current_session()?;
        let server_key = self.server_key();
        let session_dir = server_key
            .as_ref()
            .and_then(|key| self.inner.host.session_get(key, &id))
            .map(|s| s.location.directory.as_str().to_owned())
            .unwrap_or_default();

        self.tree()
            .projects
            .into_iter()
            .find(|project| {
                project
                    .sessions
                    .iter()
                    .any(|item| item.session.id.as_str() == id)
                    || session_dir == project.project.worktree
            })
            .map(|project| project.key)
    }

    /// Running root sessions across every reachable, authorized visible server.
    pub fn background(&self) -> Vec<BackgroundSession> {
        let mut out = Vec::new();
        for item in self.inner.servers.visible() {
            let key = ServerConnection::key(&item);
            if self
                .inner
                .host
                .server_health(&key)
                .and_then(|h| h.unauthorized)
                .unwrap_or(false)
            {
                continue;
            }
            let _ = self.inner.host.ensure_server_ctx(&item);
            let mut seen = HashSet::new();
            for active_id in self.inner.host.active_sessions(&key) {
                let root = self.inner.host.session_root(&key, &active_id);
                if seen.insert(root.clone())
                    && let Some(session) = self.inner.host.session_get(&key, &root)
                {
                    out.push(BackgroundSession {
                        server: item.clone(),
                        session,
                    });
                }
            }
        }
        out
    }

    fn close_drawer(&self) {
        if self.mobile() {
            self.inner.layout.lock().unwrap().hide_mobile_sidebar();
        }
    }

    fn show_agents(&self) {
        self.close_drawer();
        self.inner.host.navigate("/agents");
    }

    pub fn open_session(&self, session: &SessionInfo, options: OpenSessionOptions) {
        let Some(target) = options.server.or_else(|| self.server()) else {
            return;
        };
        let target_key = ServerConnection::key(&target);
        let context = self.inner.host.ensure_server_ctx(&target);
        let directory = context
            .as_ref()
            .and_then(|ctx| ctx.projects.for_session(session).map(|p| p.worktree))
            .unwrap_or_else(|| session.location.directory.as_str().to_owned());

        if !options.background {
            self.inner
                .host
                .sync_session_messages(&target_key, session.id.as_str());
        }

        {
            let mut tabs = self.inner.tabs.lock().unwrap();
            let tab = tabs.add_session_tab(SessionTab {
                server: target_key.clone(),
                session_id: session.id.as_str().to_owned(),
                route_session_id: None,
                route_parent_id: None,
            });
            if !options.background {
                tabs.select(&tab);
            }
        }

        self.inner.host.remember_session(&target_key, session);
        if let Some(ref ctx) = context {
            ctx.projects.open(&directory);
            if !options.background {
                ctx.projects.touch(&directory);
            }
        }
        if !options.background {
            self.close_drawer();
        }
    }

    pub fn toggle(&self) {
        let mut layout = self.inner.layout.lock().unwrap();
        if self.mobile() {
            layout.toggle_mobile_sidebar();
            return;
        }
        let next = !layout.navigation_opened();
        layout.set_navigation_opened(next);
    }

    pub fn step_session(&self, delta: i32) {
        let tree = self.tree();
        let order = navigation_session_order(&tree);
        let current = self.current_session();
        let Some(next_id) = step_navigation(&order, current.as_ref(), delta) else {
            return;
        };
        if let Some(session) = self
            .sessions()
            .into_iter()
            .find(|item| item.id.as_str() == next_id)
        {
            self.open_session(&session, OpenSessionOptions::default());
        }
    }

    pub fn next_awaiting_user(&self) {
        let tree = self.tree();
        let statuses = self.statuses();
        let current = self.current_session();
        let Some(next_id) =
            next_session_awaiting_user(&tree, |id| statuses.get(id).copied(), current.as_deref())
        else {
            return;
        };
        if let Some(session) = self
            .sessions()
            .into_iter()
            .find(|item| item.id.as_str() == next_id)
        {
            self.open_session(&session, OpenSessionOptions::default());
        }
    }

    pub fn step_project(&self, delta: i32) {
        let tree = self.tree();
        let keys: Vec<String> = tree.projects.iter().map(|p| p.key.clone()).collect();
        let current = self.current_project();
        let Some(target_key) = step_navigation(&keys, current.as_ref(), delta) else {
            return;
        };
        let Some(project) = tree.projects.iter().find(|item| item.key == *target_key) else {
            return;
        };
        if let Some(latest) = project.sessions.first() {
            self.open_session(&latest.session, OpenSessionOptions::default());
            return;
        }
        let Some(server) = self.server_key() else {
            return;
        };
        self.inner
            .layout
            .lock()
            .unwrap()
            .set_home_selection(HomeProjectSelection {
                server: Some(server),
                directory: Some(project.project.worktree.clone()),
            });
        self.inner.host.navigate("/");
    }

    // --- panel.* ---

    pub fn panel_opened(&self) -> bool {
        let layout = self.inner.layout.lock().unwrap();
        if self.mobile() {
            layout.mobile_sidebar_opened()
        } else {
            layout.navigation_opened()
        }
    }

    pub fn panel_width(&self) -> f64 {
        self.inner.layout.lock().unwrap().navigation_width()
    }

    pub fn panel_resize(&self, width: f64) {
        self.inner.layout.lock().unwrap().resize_navigation(width);
    }

    pub fn panel_close(&self) {
        let mut layout = self.inner.layout.lock().unwrap();
        if self.mobile() {
            layout.hide_mobile_sidebar();
        } else {
            layout.set_navigation_opened(false);
        }
    }

    // --- filter.* ---

    pub fn filter_value(&self) -> String {
        self.inner.state.lock().unwrap().query.clone()
    }

    pub fn filter_set(&self, value: impl Into<String>) {
        self.inner.state.lock().unwrap().query = value.into();
    }

    pub fn filter_clear(&self) {
        self.inner.state.lock().unwrap().query.clear();
    }

    // --- section.* & grouping.* ---

    pub fn section_open(&self, id: &str) -> bool {
        self.inner
            .layout
            .lock()
            .unwrap()
            .navigation_section_open(id)
    }

    pub fn section_toggle(&self, id: impl Into<String>) {
        self.inner
            .layout
            .lock()
            .unwrap()
            .toggle_navigation_section(id);
    }

    pub fn set_grouping(&self, grouping: NavigationGrouping) {
        self.inner
            .layout
            .lock()
            .unwrap()
            .set_navigation_grouping(grouping);
    }

    // --- project.* ---

    pub fn project_expanded(&self, key: &str) -> bool {
        self.tree()
            .projects
            .into_iter()
            .find(|project| project.key == key)
            .map(|project| project.expanded)
            .unwrap_or(true)
    }

    pub fn project_toggle(&self, key: &str) {
        let mut layout = self.inner.layout.lock().unwrap();
        let next = !layout.navigation_expanded(key);
        layout.set_navigation_expanded(key, next);
    }

    pub fn project_show_all(&self, key: impl Into<String>, value: bool) {
        self.inner
            .state
            .lock()
            .unwrap()
            .show_all
            .insert(key.into(), value);
    }

    pub fn project_showing_all(&self, key: &str) -> bool {
        self.inner
            .state
            .lock()
            .unwrap()
            .show_all
            .get(key)
            .copied()
            .unwrap_or(false)
    }

    pub fn project_new_session(&self, project: &EnrichedProject) {
        let Some(current) = self.server() else {
            return;
        };
        self.inner.host.new_session(&current, &project.worktree);
        self.close_drawer();
    }

    pub fn project_add(&self) {
        let Some(current) = self.server() else {
            return;
        };
        let title = self.inner.language.t("command.project.open", None);
        let host = Arc::clone(&self.inner.host);
        let target = current.clone();
        self.inner.host.pick_directories(
            &current,
            &title,
            true,
            Box::new(move |result| {
                let dirs = home_project_directories(result);
                host.add_projects(&target, &dirs);
            }),
        );
    }

    pub fn project_unseen(&self, project: &EnrichedProject) -> usize {
        let Some(current) = self.server() else {
            return 0;
        };
        self.inner.host.unseen_project_count(&current, project)
    }

    // --- session.* ---

    pub async fn session_rename(&self, session: &SessionInfo, title: &str) -> bool {
        let Some(server) = self.server() else {
            return false;
        };
        if self.context().is_none() {
            return false;
        }
        self.inner.host.rename_session(&server, session, title).await
    }

    /// When this client first saw the session's current execution running.
    pub fn session_since(&self, session_id: &str) -> Option<u64> {
        self.inner.state.lock().unwrap().since.get(session_id).copied()
    }

    pub fn session_mark_read(&self, session_id: &str) {
        if let Some(ctx) = self.context() {
            ctx.notification.session_mark_viewed(session_id);
        }
    }

    pub fn session_pinned(&self, session_id: &str) -> bool {
        let Some(server) = self.server_key() else {
            return false;
        };
        self.inner
            .layout
            .lock()
            .unwrap()
            .is_pinned(server.as_str(), session_id)
    }

    pub fn session_toggle_pin(&self, session_id: &str) {
        let Some(server) = self.server_key() else {
            return;
        };
        self.inner.layout.lock().unwrap().toggle_pinned(PinnedSession {
            server: server.as_str().to_owned(),
            session: session_id.to_owned(),
        });
    }

    pub async fn session_archive(&self, session_id: &str) {
        let Some(key) = self.server_key() else {
            return;
        };
        if self.inner.host.server_ctx(&key).is_none() {
            return;
        }
        self.inner.host.archive_session(&key, session_id, true).await;
    }

    pub async fn session_restore(&self, session_id: &str) {
        let Some(key) = self.server_key() else {
            return;
        };
        if self.inner.host.server_ctx(&key).is_none() {
            return;
        }
        self.inner.host.archive_session(&key, session_id, false).await;
    }

    pub async fn session_remove(&self, session_id: &str) {
        let Some(key) = self.server_key() else {
            return;
        };
        if self.inner.host.server_ctx(&key).is_none() {
            return;
        }
        self.inner.host.remove_session(&key, session_id).await;
    }

    /// Hides the session from this client's lists without touching the server.
    pub fn session_hide(&self, session_id: impl Into<String>) {
        self.inner
            .state
            .lock()
            .unwrap()
            .hidden
            .insert(session_id.into());
    }

    pub fn session_unhide(&self, session_id: &str) {
        self.inner.state.lock().unwrap().hidden.remove(session_id);
    }

    pub fn session_hidden(&self, session_id: &str) -> bool {
        self.inner.state.lock().unwrap().hidden.contains(session_id)
    }

    // --- route.* ---

    pub fn is_route_agents(&self) -> bool {
        matches!(*self.inner.route.lock().unwrap(), LayoutRoute::Agents)
    }

    pub fn is_route_home(&self) -> bool {
        matches!(*self.inner.route.lock().unwrap(), LayoutRoute::Home)
    }

    pub fn is_route_settings(&self) -> bool {
        matches!(*self.inner.route.lock().unwrap(), LayoutRoute::Settings)
    }

    pub fn is_route_servers(&self) -> bool {
        if !self.is_route_settings() {
            return false;
        }
        matches!(
            self.inner.settings_surface.lock().unwrap().view,
            SettingsView::Root {
                tab: SettingsRootOrExtensionTab::Root(SettingsRootTab::Servers),
                ..
            }
        )
    }

    // --- go.* ---

    pub fn go_agents(&self) {
        self.show_agents();
    }

    pub fn go_home(&self) {
        self.close_drawer();
        if self.is_route_home() {
            return;
        }
        self.inner
            .command
            .lock()
            .unwrap()
            .trigger("home.toggle", None, None);
    }

    pub fn go_new_session(&self) {
        self.close_drawer();
        self.inner
            .command
            .lock()
            .unwrap()
            .trigger("tab.new", None, None);
    }

    pub fn go_search(&self) {
        self.inner.host.show_command_palette();
    }

    pub fn go_settings(&self) {
        self.close_drawer();
        self.inner.host.open_settings(None);
    }

    pub fn go_servers(&self) {
        self.close_drawer();
        self.inner.host.open_settings(Some("servers"));
    }

    pub fn go_help(&self) {
        self.inner.host.open_external(HELP_ISSUE_URL);
    }

    pub fn key(&self, worktree: &str) -> String {
        navigation_project_key(worktree)
    }

    /// Unregisters navigation commands from the shared [`CommandController`].
    pub fn dispose(&self) {
        let ids: Vec<u64> = self
            .inner
            .registration_ids
            .lock()
            .unwrap()
            .drain(..)
            .collect();
        let mut command = self.inner.command.lock().unwrap();
        for id in ids {
            command.unregister(id);
        }
    }
}

pub fn create_navigation_controller(input: NavigationControllerInput) -> NavigationController {
    let controller = NavigationController {
        inner: Arc::new(NavigationControllerInner {
            layout: input.layout,
            servers: input.servers,
            tabs: input.tabs,
            command: input.command,
            language: input.language,
            settings: input.settings,
            settings_surface: input.settings_surface,
            route: input.route,
            mobile: input.mobile,
            host: input.host,
            state: Mutex::new(NavigationLocalState::default()),
            registration_ids: Mutex::new(Vec::new()),
        }),
    };

    controller.sync_active_since();

    let nav_for_cmds = controller.clone();
    let nav_reg = controller.inner.command.lock().unwrap().register(
        Some("navigation".to_owned()),
        Arc::new(move || {
            let lang = nav_for_cmds.language().clone();

            let c_toggle = nav_for_cmds.clone();
            let c_prev = nav_for_cmds.clone();
            let c_next = nav_for_cmds.clone();
            let c_await = nav_for_cmds.clone();
            let c_proj_prev = nav_for_cmds.clone();
            let c_proj_next = nav_for_cmds.clone();

            vec![
                CommandOption {
                    id: "sidebar.toggle".to_owned(),
                    title: lang.t("command.sidebar.toggle", None),
                    category: Some(lang.t("command.category.view", None)),
                    keybind: Some("mod+b".to_owned()),
                    on_select: Some(Arc::new(move |_, _| c_toggle.toggle())),
                    ..CommandOption::default()
                },
                CommandOption {
                    id: "session.previous".to_owned(),
                    title: lang.t("command.session.previous", None),
                    category: Some(lang.t("command.category.session", None)),
                    keybind: Some("alt+arrowup".to_owned()),
                    on_select: Some(Arc::new(move |_, _| c_prev.step_session(-1))),
                    ..CommandOption::default()
                },
                CommandOption {
                    id: "session.next".to_owned(),
                    title: lang.t("command.session.next", None),
                    category: Some(lang.t("command.category.session", None)),
                    keybind: Some("alt+arrowdown".to_owned()),
                    on_select: Some(Arc::new(move |_, _| c_next.step_session(1))),
                    ..CommandOption::default()
                },
                CommandOption {
                    id: "session.awaiting.next".to_owned(),
                    title: lang.t("command.session.awaiting.next", None),
                    category: Some(lang.t("command.category.session", None)),
                    keybind: Some("alt+shift+arrowdown".to_owned()),
                    on_select: Some(Arc::new(move |_, _| c_await.next_awaiting_user())),
                    ..CommandOption::default()
                },
                CommandOption {
                    id: "project.previous".to_owned(),
                    title: lang.t("command.project.previous", None),
                    category: Some(lang.t("command.category.project", None)),
                    keybind: Some("mod+alt+arrowup".to_owned()),
                    on_select: Some(Arc::new(move |_, _| c_proj_prev.step_project(-1))),
                    ..CommandOption::default()
                },
                CommandOption {
                    id: "project.next".to_owned(),
                    title: lang.t("command.project.next", None),
                    category: Some(lang.t("command.category.project", None)),
                    keybind: Some("mod+alt+arrowdown".to_owned()),
                    on_select: Some(Arc::new(move |_, _| c_proj_next.step_project(1))),
                    ..CommandOption::default()
                },
            ]
        }),
    );

    let nav_for_agents = controller.clone();
    let agents_reg = controller.inner.command.lock().unwrap().register(
        None,
        Arc::new(move || {
            let lang = nav_for_agents.language().clone();
            let c_agents = nav_for_agents.clone();
            vec![CommandOption {
                id: "agents.open".to_owned(),
                title: lang.t("agents.title", None),
                category: Some(lang.t("command.category.view", None)),
                keybind: Some("mod+shift+a".to_owned()),
                on_select: Some(Arc::new(move |_, _| c_agents.show_agents())),
                ..CommandOption::default()
            }]
        }),
    );

    controller
        .inner
        .registration_ids
        .lock()
        .unwrap()
        .extend([nav_reg, agents_reg]);

    controller
}

/// Headless context provider wrapper matching `NavigationProvider` in `controller.tsx`.
#[derive(Clone)]
pub struct NavigationProvider {
    controller: NavigationController,
}

impl NavigationProvider {
    pub fn new(input: NavigationControllerInput) -> Self {
        Self {
            controller: create_navigation_context().provide(input),
        }
    }

    pub fn controller(&self) -> &NavigationController {
        &self.controller
    }
}

pub fn create_navigation_context() -> SimpleContext<NavigationController, NavigationControllerInput>
{
    create_simple_context(NAVIGATION_CONTEXT_NAME, None, create_navigation_controller)
}

pub fn use_navigation(provider: Option<&NavigationProvider>) -> Result<&NavigationController> {
    let ctx = create_navigation_context();
    ctx.require(provider.map(NavigationProvider::controller))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::platform::platform::PlatformKind;
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase};
    use crate::runtime::server::registry::{ServersRegistryOptions, create_servers_registry};
    use crate::runtime::server::runtime::{GlobalRuntime, GlobalRuntimeConfig};
    use crate::runtime::server::types::Project;
    use crate::schema::form::{self, Field, StringField};
    use crate::schema::money::USD;
    use crate::schema::permission;
    use crate::schema::project;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session::Time;
    use crate::schema::session_id::SessionID;
    use crate::schema::token_usage;
    use crate::settings::model::SettingsProviderProps;
    use crate::shell::state::layout::initial_layout;
    use serde_json::{Map, Value, json};

    fn sid(id: &str) -> SessionID {
        serde_json::from_value(Value::String(id.to_owned())).unwrap()
    }

    fn make_session(id: &str, dir: &str, project_id: &str, updated: i64) -> SessionInfo {
        SessionInfo {
            id: sid(id),
            parent_id: None,
            fork: None,
            project_id: project::ID::new(project_id),
            agent: None,
            model: None,
            cost: USD::ZERO,
            tokens: token_usage::Info::default(),
            outcome: None,
            time: Time {
                created: DateTimeUtcFromMillis(updated),
                updated: DateTimeUtcFromMillis(updated),
                idle: None,
                viewed: None,
                archived: None,
            },
            title: Some(format!("Session {id}")),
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

    fn make_permission(id: &str, session_id: &str, protected: bool) -> PermissionRequest {
        let metadata = protected.then(|| {
            let mut m = Map::new();
            m.insert("protected".to_owned(), json!(true));
            m
        });
        PermissionRequest {
            id: permission::ID::parse(id).unwrap(),
            created: None,
            session_id: sid(session_id),
            action: "bash".to_owned(),
            resources: Vec::new(),
            save: None,
            metadata,
            source: None,
            message: None,
        }
    }

    fn make_form(id: &str, session_id: &str, kind: &str) -> FormInfo {
        let mut meta = Map::new();
        meta.insert("kind".to_owned(), json!(kind));
        FormInfo {
            id: form::ID::parse(id).unwrap(),
            session_id: session_id.to_owned(),
            title: "Question".to_owned(),
            metadata: Some(meta),
            fields: vec![Field::String(StringField {
                key: "q0".to_owned(),
                ..Default::default()
            })],
        }
    }

    #[derive(Default)]
    struct MockHostState {
        ctxs: HashMap<ServerConnectionKey, NavigationServerCtx>,
        health: HashMap<ServerConnectionKey, ServerHealth>,
        sessions: HashMap<ServerConnectionKey, Vec<SessionInfo>>,
        roots: HashMap<(ServerConnectionKey, String), String>,
        active: HashMap<ServerConnectionKey, Vec<String>>,
        permissions: HashMap<(ServerConnectionKey, String), Vec<PermissionRequest>>,
        forms: HashMap<(ServerConnectionKey, String), Vec<FormInfo>>,
        pending: HashSet<(ServerConnectionKey, String)>,
        vcs_cached: HashSet<(ServerConnectionKey, String)>,
        events: Vec<String>,
        now_ms: u64,
    }

    #[derive(Default)]
    struct MockHost {
        state: Mutex<MockHostState>,
    }

    impl NavigationHost for MockHost {
        fn server_health(&self, server: &ServerConnectionKey) -> Option<ServerHealth> {
            self.state.lock().unwrap().health.get(server).cloned()
        }

        fn server_ctx(&self, server: &ServerConnectionKey) -> Option<NavigationServerCtx> {
            self.state.lock().unwrap().ctxs.get(server).cloned()
        }

        fn sessions(&self, server: &ServerConnectionKey) -> Vec<SessionInfo> {
            self.state
                .lock()
                .unwrap()
                .sessions
                .get(server)
                .cloned()
                .unwrap_or_default()
        }

        fn session_root(&self, server: &ServerConnectionKey, session_id: &str) -> String {
            self.state
                .lock()
                .unwrap()
                .roots
                .get(&(server.clone(), session_id.to_owned()))
                .cloned()
                .unwrap_or_else(|| session_id.to_owned())
        }

        fn session_get(&self, server: &ServerConnectionKey, session_id: &str) -> Option<SessionInfo> {
            self.state
                .lock()
                .unwrap()
                .sessions
                .get(server)?
                .iter()
                .find(|s| s.id.as_str() == session_id)
                .cloned()
        }

        fn active_sessions(&self, server: &ServerConnectionKey) -> Vec<String> {
            self.state
                .lock()
                .unwrap()
                .active
                .get(server)
                .cloned()
                .unwrap_or_default()
        }

        fn permission_sessions(&self, server: &ServerConnectionKey) -> Vec<String> {
            self.state
                .lock()
                .unwrap()
                .permissions
                .keys()
                .filter(|(srv, _)| srv == server)
                .map(|(_, id)| id.clone())
                .collect()
        }

        fn permission_list(
            &self,
            server: &ServerConnectionKey,
            session_id: &str,
        ) -> Vec<PermissionRequest> {
            self.state
                .lock()
                .unwrap()
                .permissions
                .get(&(server.clone(), session_id.to_owned()))
                .cloned()
                .unwrap_or_default()
        }

        fn form_sessions(&self, server: &ServerConnectionKey) -> Vec<String> {
            self.state
                .lock()
                .unwrap()
                .forms
                .keys()
                .filter(|(srv, _)| srv == server)
                .map(|(_, id)| id.clone())
                .collect()
        }

        fn form_list(&self, server: &ServerConnectionKey, session_id: &str) -> Vec<FormInfo> {
            self.state
                .lock()
                .unwrap()
                .forms
                .get(&(server.clone(), session_id.to_owned()))
                .cloned()
                .unwrap_or_default()
        }

        fn pending_has_non_synthetic(
            &self,
            server: &ServerConnectionKey,
            session_id: &str,
        ) -> bool {
            self.state
                .lock()
                .unwrap()
                .pending
                .contains(&(server.clone(), session_id.to_owned()))
        }

        fn has_vcs_info(&self, server: &ServerConnectionKey, loc_key: &str) -> bool {
            self.state
                .lock()
                .unwrap()
                .vcs_cached
                .contains(&(server.clone(), loc_key.to_owned()))
        }

        fn sync_vcs(&self, _server: &ServerConnectionKey, loc: &location::Ref) {
            self.state
                .lock()
                .unwrap()
                .events
                .push(format!("vcs:{}", loc.directory.as_str()));
        }

        fn sync_session_messages(&self, _server: &ServerConnectionKey, session_id: &str) {
            self.state
                .lock()
                .unwrap()
                .events
                .push(format!("sync:{session_id}"));
        }

        fn remember_session(&self, _server: &ServerConnectionKey, session: &SessionInfo) {
            self.state
                .lock()
                .unwrap()
                .events
                .push(format!("remember:{}", session.id.as_str()));
        }

        fn rename_session(
            &self,
            _server: &ServerConnectionAny,
            session: &SessionInfo,
            title: &str,
        ) -> BoxFuture<bool> {
            self.state
                .lock()
                .unwrap()
                .events
                .push(format!("rename:{}:{title}", session.id.as_str()));
            Box::pin(async { true })
        }

        fn archive_session(
            &self,
            _server: &ServerConnectionKey,
            session_id: &str,
            archived: bool,
        ) -> BoxFuture<()> {
            self.state
                .lock()
                .unwrap()
                .events
                .push(format!("archive:{session_id}:{archived}"));
            Box::pin(async {})
        }

        fn remove_session(&self, _server: &ServerConnectionKey, session_id: &str) -> BoxFuture<()> {
            self.state
                .lock()
                .unwrap()
                .events
                .push(format!("remove:{session_id}"));
            Box::pin(async {})
        }

        fn navigate(&self, path: &str) {
            self.state
                .lock()
                .unwrap()
                .events
                .push(format!("navigate:{path}"));
        }

        fn open_settings(&self, tab: Option<&str>) {
            self.state
                .lock()
                .unwrap()
                .events
                .push(format!("settings:{}", tab.unwrap_or("root")));
        }

        fn show_command_palette(&self) {
            self.state
                .lock()
                .unwrap()
                .events
                .push("palette".to_owned());
        }

        fn open_external(&self, url: &str) {
            self.state
                .lock()
                .unwrap()
                .events
                .push(format!("external:{url}"));
        }

        fn now_ms(&self) -> u64 {
            self.state.lock().unwrap().now_ms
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

    struct Harness {
        provider: NavigationProvider,
        key: ServerConnectionKey,
        key2: ServerConnectionKey,
        host: Arc<MockHost>,
        layout: Arc<Mutex<LayoutController>>,
        tabs: Arc<Mutex<TabsController>>,
        command: Arc<Mutex<CommandController>>,
        settings: SettingsModel,
        settings_surface: Arc<Mutex<SettingsSurfaceState>>,
        route: Arc<Mutex<LayoutRoute>>,
    }

    fn build_harness() -> Harness {
        let srv1 = http_server("http://127.0.0.1:4096");
        let srv2 = http_server("http://127.0.0.1:4097");
        let key = ServerConnection::key(&srv1);
        let key2 = ServerConnection::key(&srv2);

        let servers = Arc::new(create_servers_registry(ServersRegistryOptions {
            canonical_local_server: None,
            servers: vec![srv1, srv2],
            initial_state: Default::default(),
            hydrated: true,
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
            api_factory: None,
            data_factory: None,
            persist_factory: None,
            now: None,
        })
        .unwrap();

        // Seed two projects on server 1.
        let ctx1 = global.server_ctx(&key).unwrap();
        ctx1.sync().set(|store| {
            store.project.push(Project {
                id: "prj_a".to_owned(),
                worktree: "/repo/a".to_owned(),
                name: Some("Alpha".to_owned()),
                ..Project::default()
            });
            store.project.push(Project {
                id: "prj_b".to_owned(),
                worktree: "/repo/b".to_owned(),
                name: Some("Beta".to_owned()),
                ..Project::default()
            });
        });
        ctx1.projects().open("/repo/b");
        ctx1.projects().open("/repo/a");
        let ctx2 = global.server_ctx(&key2).unwrap();

        let host = Arc::new(MockHost::default());
        {
            let mut st = host.state.lock().unwrap();
            st.ctxs.insert(key.clone(), NavigationServerCtx::from(&ctx1));
            st.ctxs.insert(key2.clone(), NavigationServerCtx::from(&ctx2));
        }

        let layout = Arc::new(Mutex::new(LayoutController::new(initial_layout(Some(
            key.clone(),
        )))));
        layout
            .lock()
            .unwrap()
            .set_navigation_grouping(NavigationGrouping::Projects);
        let tabs = Arc::new(Mutex::new(TabsController::new()));
        let command = Arc::new(Mutex::new(CommandController::new()));
        let settings = SettingsModel::new(SettingsProviderProps::default());
        let settings_surface = Arc::new(Mutex::new(SettingsSurfaceState::default()));
        let route = Arc::new(Mutex::new(LayoutRoute::Home));

        let provider = NavigationProvider::new(NavigationControllerInput {
            layout: Arc::clone(&layout),
            servers,
            tabs: Arc::clone(&tabs),
            command: Arc::clone(&command),
            language: LanguageContext::default(),
            settings: settings.clone(),
            settings_surface: Arc::clone(&settings_surface),
            route: Arc::clone(&route),
            mobile: Arc::new(AtomicBool::new(false)),
            host: Arc::clone(&host) as Arc<dyn NavigationHost>,
        });

        Harness {
            provider,
            key,
            key2,
            host,
            layout,
            tabs,
            command,
            settings,
            settings_surface,
            route,
        }
    }

    #[test]
    fn requires_navigation_provider_and_registers_commands() {
        assert!(use_navigation(None).is_err());
        let h = build_harness();
        let nav = use_navigation(Some(&h.provider)).unwrap();

        let ids: Vec<String> = h
            .command
            .lock()
            .unwrap()
            .registered()
            .into_iter()
            .map(|o| o.id)
            .collect();
        for expected in [
            "sidebar.toggle",
            "session.previous",
            "session.next",
            "session.awaiting.next",
            "project.previous",
            "project.next",
            "agents.open",
        ] {
            assert!(ids.iter().any(|id| id == expected), "missing {expected}");
        }

        assert!(nav.panel_opened());
        assert!(h.command.lock().unwrap().trigger("sidebar.toggle", None, None));
        assert!(!nav.panel_opened());

        nav.dispose();
        assert!(h.command.lock().unwrap().registered().is_empty());
    }

    #[test]
    fn rolls_up_subagent_statuses_respects_auto_approve_and_tracks_active_since() {
        let h = build_harness();
        let nav = h.provider.controller();

        {
            let mut st = h.host.state.lock().unwrap();
            st.now_ms = 1000;
            st.sessions.insert(
                h.key.clone(),
                vec![
                    make_session("s_root", "/repo/a", "prj_a", 30),
                    make_session("s_form", "/repo/a", "prj_a", 20),
                    make_session("s_work", "/repo/b", "prj_b", 10),
                ],
            );
            st.roots
                .insert((h.key.clone(), "s_child".to_owned()), "s_root".to_owned());
            st.permissions.insert(
                (h.key.clone(), "s_child".to_owned()),
                vec![make_permission("per_1", "s_child", false)],
            );
            st.forms.insert(
                (h.key.clone(), "s_form".to_owned()),
                vec![make_form("frm_1", "s_form", "question")],
            );
            st.active.insert(h.key.clone(), vec!["s_work".to_owned()]);
        }

        nav.sync_active_since();
        assert_eq!(nav.session_since("s_work"), Some(1000));

        // Subagent permission rolls up to root as Approval.
        assert_eq!(nav.session_status("s_root"), Some(SessionStatus::Approval));
        assert_eq!(nav.session_status("s_form"), Some(SessionStatus::Input));
        assert_eq!(nav.session_status("s_work"), Some(SessionStatus::Working));

        // Enabling auto-approve hides non-protected permission requests.
        h.settings.permissions().set_auto_approve(true);
        assert_eq!(nav.session_status("s_root"), None);

        // Protected permission still shows Approval even with auto-approve enabled.
        h.host.state.lock().unwrap().permissions.insert(
            (h.key.clone(), "s_child".to_owned()),
            vec![make_permission("per_2", "s_child", true)],
        );
        assert_eq!(nav.session_status("s_root"), Some(SessionStatus::Approval));

        // Advancing clock keeps existing `since` and records new timestamp for newly active session.
        {
            let mut st = h.host.state.lock().unwrap();
            st.now_ms = 5000;
            st.active
                .insert(h.key.clone(), vec!["s_work".to_owned(), "s_form".to_owned()]);
        }
        nav.sync_active_since();
        assert_eq!(nav.session_since("s_work"), Some(1000));
        assert_eq!(nav.session_since("s_form"), Some(5000));
    }

    #[test]
    fn navigates_sessions_projects_and_awaiting_user_and_dedupes_vcs_sync() {
        let h = build_harness();
        let nav = h.provider.controller();

        {
            let mut st = h.host.state.lock().unwrap();
            st.sessions.insert(
                h.key.clone(),
                vec![
                    make_session("s1", "/repo/a", "prj_a", 30),
                    make_session("s2", "/repo/a", "prj_a", 20),
                ],
            );
            st.forms.insert(
                (h.key.clone(), "s2".to_owned()),
                vec![make_form("frm_2", "s2", "question")],
            );
        }

        // VCS sync deduplicates shared locations (/repo/a appears on both s1 and s2).
        nav.sync_visible_vcs();
        assert_eq!(h.host.state.lock().unwrap().events, vec!["vcs:/repo/a"]);

        // Stepping forward opens s1, then next_awaiting_user jumps to s2.
        nav.step_session(1);
        assert_eq!(h.tabs.lock().unwrap().store().len(), 1);
        *h.route.lock().unwrap() = LayoutRoute::Session {
            server: h.key.clone(),
            session_id: "s1".to_owned(),
        };
        assert_eq!(nav.current_session().as_deref(), Some("s1"));

        nav.next_awaiting_user();
        assert_eq!(h.tabs.lock().unwrap().store().len(), 2);

        // Stepping project to Beta (no sessions) selects Beta on Home and navigates to "/".
        h.host.state.lock().unwrap().events.clear();
        nav.step_project(1);
        assert_eq!(
            h.layout.lock().unwrap().home_selection().directory.as_deref(),
            Some("/repo/b")
        );
        assert!(
            h.host
                .state
                .lock()
                .unwrap()
                .events
                .contains(&"navigate:/".to_owned())
        );
    }

    #[tokio::test]
    async fn handles_pins_hide_routes_go_actions_background_and_async_mutations() {
        let h = build_harness();
        let nav = h.provider.controller();

        // Background excludes unauthorized servers and deduplicates root sessions.
        {
            let mut st = h.host.state.lock().unwrap();
            st.sessions
                .insert(h.key.clone(), vec![make_session("s1", "/repo/a", "prj_a", 10)]);
            st.sessions
                .insert(h.key2.clone(), vec![make_session("s2", "/repo/x", "prj_x", 10)]);
            st.active.insert(h.key.clone(), vec!["s1".to_owned()]);
            st.active.insert(h.key2.clone(), vec!["s2".to_owned()]);
            st.health.insert(
                h.key2.clone(),
                ServerHealth {
                    healthy: false,
                    unauthorized: Some(true),
                    ..Default::default()
                },
            );
        }
        let bg = nav.background();
        assert_eq!(bg.len(), 1);
        assert_eq!(bg[0].session.id.as_str(), "s1");

        // Pin & hide toggles.
        assert!(!nav.session_pinned("s1"));
        nav.session_toggle_pin("s1");
        assert!(nav.session_pinned("s1"));
        nav.session_hide("s1");
        assert!(nav.session_hidden("s1"));
        nav.session_unhide("s1");
        assert!(!nav.session_hidden("s1"));

        // Route predicates including settings/servers.
        *h.route.lock().unwrap() = LayoutRoute::Settings;
        assert!(nav.is_route_settings());
        assert!(!nav.is_route_servers());
        h.settings_surface.lock().unwrap().view = SettingsView::Root {
            tab: SettingsRootOrExtensionTab::Root(SettingsRootTab::Servers),
            subtab: None,
            target: None,
            search_activation: None,
        };
        assert!(nav.is_route_servers());

        // Async session mutations & go actions.
        let s1 = make_session("s1", "/repo/a", "prj_a", 10);
        assert!(nav.session_rename(&s1, "New Title").await);
        nav.session_archive("s1").await;
        nav.session_restore("s1").await;
        nav.session_remove("s1").await;
        nav.go_search();
        nav.go_servers();
        nav.go_help();

        let events = h.host.state.lock().unwrap().events.clone();
        assert!(events.contains(&"rename:s1:New Title".to_owned()));
        assert!(events.contains(&"archive:s1:true".to_owned()));
        assert!(events.contains(&"archive:s1:false".to_owned()));
        assert!(events.contains(&"remove:s1".to_owned()));
        assert!(events.contains(&"palette".to_owned()));
        assert!(events.contains(&"settings:servers".to_owned()));
        assert!(events.contains(&format!("external:{HELP_ISSUE_URL}")));
    }
}
