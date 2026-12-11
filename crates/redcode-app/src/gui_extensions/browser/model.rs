//! 1:1 port of `packages/gui-extensions/src/browser/model.ts`.
//!
//! Headless desktop browser extension model: per-session native pane attachments surviving route
//! changes, IPC event fan-out, strip tab mirroring with deferred location writes, browsing history
//! recording with icon backfill, workspace file preview & `file://` URL opening, design canvas
//! tab/action bridge, element inspection & comment reveal, and mounted pane stack.

use crate::gui_extensions::browser::comment::read_href;
use crate::gui_extensions::browser::connection::{
    AddressFn, BoxFuture, BrowserPaneClient, Connection, ConnectionError, ConnectionInput,
    ConnectionTarget, InspectEvent, InspectFn, MirrorFn, PageEvent, PaneEvent, PaneEventListener,
    Registration, SiteInfo, StripCallbacks, TimerScheduler, Zoom, create_connection, unavailable,
};
use crate::gui_extensions::browser::contract::{
    Browser as BrowserContract, BrowserDesign, CanvasTab,
};
use crate::gui_extensions::browser::history::{History, Visit, recordable, remember, with_icon};
use crate::gui_extensions::browser::link::{WorkspaceRoot, workspace_file_url};
use crate::gui_extensions::sdk::context::SessionRef;
use crate::gui_extensions::sdk::core::Cleanup;
use crate::gui_extensions::sdk::registries::Link;
use crate::plugin_browser::rpc::{
    Action, Ref as BrowserRef, State as BrowserState, Tab as BrowserTab, TabID,
};
use crate::runtime::extension::host_apis::{OpenOptions, OpenTabPlacement, PanelState};
use crate::util::design_review::{
    DESIGN_CANVAS_EVENT, DESIGN_CANVAS_TITLE, DesignCanvasAction, DesignReviewUrlOptions,
    design_review_url,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use url::Url;

/// What panels read for an attached session. `registration` numbers each registration so a new one
/// is observable (`Attachment` in `browser/model.ts`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attachment {
    pub registration: Option<u64>,
    pub browser: Option<BrowserState>,
    pub embeds: BTreeMap<String, String>,
    pub suspended: bool,
    pub persistent: Option<bool>,
    pub error: Option<String>,
}

/// A page's icon as a data URL, and its zoom factor (`1.0` at 100%).
#[derive(Clone, Debug, PartialEq)]
pub struct PageDetail {
    pub icon: Option<String>,
    pub zoom: f64,
}

/// A mounted browser pane; the newest one answers the reload, inspect, and address commands.
pub trait PaneHandle: Send + Sync {
    fn visible(&self) -> bool;
    fn address(&self) -> String;
    fn reload(&self);
    fn inspectable(&self) -> bool;
    /// Turns the element picker on or off.
    fn inspect(&self);
    /// Focuses the address field and selects its text.
    fn focus_address(&self);
}

/// Persisted global browsing history store (`ctx.stores.history`).
pub trait BrowserHistoryStore: Send + Sync {
    fn value(&self) -> History;
    fn set(&self, next: History);
}

/// In-memory [`BrowserHistoryStore`] for headless usage and tests.
#[derive(Clone, Default)]
pub struct InMemoryBrowserHistoryStore {
    state: Arc<Mutex<History>>,
}

impl InMemoryBrowserHistoryStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl BrowserHistoryStore for InMemoryBrowserHistoryStore {
    fn value(&self) -> History {
        self.state.lock().unwrap().clone()
    }

    fn set(&self, next: History) {
        *self.state.lock().unwrap() = next;
    }
}

/// Routed session screen's workspace file resolver (`ctx.screen.current()?.file`).
pub trait BrowserFiles: WorkspaceRoot + Send + Sync {
    fn absolute(&self, path: &str) -> bool;
}

/// Host context surface required by [`create_model`].
pub trait BrowserModelContext: Send + Sync {
    fn id(&self) -> &str;
    fn t(&self, key: &str) -> String;
    fn pane_client(&self) -> Option<Arc<dyn BrowserPaneClient>>;
    fn sessions_list(&self) -> Vec<SessionRef>;
    fn sessions_current(&self) -> Option<SessionRef>;
    fn screen_files(&self) -> Option<Arc<dyn BrowserFiles>>;
    fn layout_narrow(&self) -> bool;
    fn layout_stored(&self, session: &SessionRef) -> Vec<String>;
    fn layout_state(&self, key: &str, session: &SessionRef) -> PanelState;
    fn layout_open(&self, key: &str, session: &SessionRef, options: Option<OpenOptions>);
    fn layout_close(&self, key: &str, session: &SessionRef);
    fn links_open(&self, link: &Link) -> bool;
    fn history(&self) -> Arc<dyn BrowserHistoryStore>;
    /// Headless equivalent of `document.visibilityState === "visible"`.
    fn document_visible(&self) -> bool {
        true
    }
    /// Optional custom timer scheduler passed into [`create_connection`] for deterministic tests.
    fn scheduler(&self) -> Option<Arc<dyn TimerScheduler>> {
        None
    }
}

struct LiveEntry {
    session: SessionRef,
    connection: Connection,
    registration: Option<Registration>,
    revision: u64,
    held_mirror: Option<MirrorFn>,
    held_focus: Option<TabID>,
    previews: Vec<String>,
}

#[derive(Default)]
struct ModelState {
    attachments: HashMap<String, Attachment>,
    unsupported: HashSet<String>,
    errors: HashMap<String, String>,
    pages: HashMap<String, HashMap<String, PageDetail>>,
    live: HashMap<String, LiveEntry>,
    listeners: HashMap<String, PaneEventListener>,
    inspectors: HashMap<String, Vec<(u64, InspectFn)>>,
    addressed: HashMap<String, Vec<(u64, AddressFn)>>,
    opening: HashSet<String>,
    recorded: HashMap<String, String>,
    panes: Vec<(u64, Arc<dyn PaneHandle>)>,
}

struct ModelInner {
    ctx: Arc<dyn BrowserModelContext>,
    next_id: AtomicU64,
    state: Mutex<ModelState>,
}

impl ModelInner {
    fn tab_key(&self, tab_id: &str) -> String {
        format!("{}:{tab_id}", self.ctx.id())
    }

    /// Maps main-process error codes to localized descriptions (`describe` in `browser/model.ts`).
    fn describe(&self, error: &str) -> String {
        match error {
            "browser.pane.replaced" => self.ctx.t("replaced"),
            "browser.address.credentials" => self.ctx.t("refused.credentials"),
            "browser.address.workspace" => self.ctx.t("refused.workspace"),
            "browser.address.web" => self.ctx.t("refused.web"),
            _ => self.ctx.t("common.requestFailed"),
        }
    }

    fn canvas_url(session: &SessionRef) -> String {
        if session.server.url.is_empty() || Url::parse(&session.server.url).is_err() {
            return String::new();
        }
        design_review_url(
            &session.server.url,
            &session.id,
            Some(DesignReviewUrlOptions {
                embed: false,
                canvas: true,
            }),
        )
    }

    fn record(
        &self,
        session_key: &str,
        browser: Option<&BrowserState>,
        embeds: &BTreeMap<String, String>,
    ) {
        let Some(browser) = browser else {
            return;
        };

        let mut to_remember: Vec<(String, String, Option<String>)> = Vec::new();
        {
            let mut state = self.state.lock().unwrap();
            for tab in &browser.tabs {
                if tab.loading
                    || tab.load_error.is_some()
                    || !embeds.contains_key(tab.id.as_str())
                    || !recordable(&tab.url)
                {
                    continue;
                }
                let page = format!("{}\n{}", tab.url, tab.title);
                let rec_key = format!("{session_key}\n{}", tab.id.as_str());
                if state.recorded.get(&rec_key).map(String::as_str) == Some(page.as_str()) {
                    continue;
                }
                state.recorded.insert(rec_key, page);
                let icon = state
                    .pages
                    .get(session_key)
                    .and_then(|tabs| tabs.get(tab.id.as_str()))
                    .and_then(|detail| detail.icon.clone());
                to_remember.push((tab.url.clone(), tab.title.clone(), icon));
            }
        }

        if to_remember.is_empty() {
            return;
        }

        let history = self.ctx.history();
        for (url, title, icon) in to_remember {
            let current = history.value();
            let visits = remember(&current.visits, &url, &title, icon.as_deref());
            history.set(History { visits });
        }
    }

    fn close(&self, session_key: &str) {
        let connection = {
            let mut state = self.state.lock().unwrap();
            let removed = state.live.remove(session_key).map(|entry| entry.connection);
            state.opening.remove(session_key);
            let prefix = format!("{session_key}\n");
            state.recorded.retain(|k, _| !k.starts_with(&prefix));
            state.attachments.remove(session_key);
            state.pages.remove(session_key);
            removed
        };

        if let Some(conn) = connection {
            conn.dispose();
        }
    }

    fn preview(&self, session_key: &str, path: String) {
        let current = self.ctx.sessions_current();
        if let Some(view) = current
            && view.key == session_key
            && self.ctx.screen_files().is_some()
        {
            self.ctx.links_open(&Link {
                href: path,
                origin: None,
                exact: None,
                background: Some(true),
                base: None,
                session: Some(view),
            });
            return;
        }

        let mut state = self.state.lock().unwrap();
        if let Some(entry) = state.live.get_mut(session_key)
            && !entry.previews.contains(&path)
        {
            entry.previews.push(path);
        }
    }

    fn attach(self: &Arc<Self>, session: SessionRef) {
        let id = session.key.clone();
        {
            let state = self.state.lock().unwrap();
            if state.live.contains_key(&id)
                || state.unsupported.contains(&session.server.id)
                || !session.server.compatible
            {
                return;
            }
        }

        let weak_client: Weak<Self> = Arc::downgrade(self);
        let weak_listen: Weak<Self> = Arc::downgrade(self);
        let weak_focus: Weak<Self> = Arc::downgrade(self);
        let weak_preview: Weak<Self> = Arc::downgrade(self);
        let weak_inspect: Weak<Self> = Arc::downgrade(self);
        let weak_page: Weak<Self> = Arc::downgrade(self);
        let weak_address: Weak<Self> = Arc::downgrade(self);
        let weak_change: Weak<Self> = Arc::downgrade(self);
        let weak_stored: Weak<Self> = Arc::downgrade(self);
        let weak_open: Weak<Self> = Arc::downgrade(self);
        let weak_close: Weak<Self> = Arc::downgrade(self);

        let server_id_for_target = session.server.id.clone();
        let session_id_for_target = session.id.clone();
        let id_for_focus = id.clone();
        let id_for_preview = id.clone();
        let id_for_inspect = id.clone();
        let id_for_page = id.clone();
        let id_for_address = id.clone();
        let id_for_change = id.clone();
        let server_id_for_change = session.server.id.clone();
        let id_for_stored = id.clone();
        let id_for_open = id.clone();
        let id_for_close = id.clone();
        let fallback_stored = session.clone();
        let fallback_open = session.clone();
        let fallback_close = session.clone();

        let connection = create_connection(ConnectionInput {
            client: Arc::new(move || weak_client.upgrade().and_then(|s| s.ctx.pane_client())),
            listen: Arc::new(move |binding, listener| {
                if let Some(strong) = weak_listen.upgrade() {
                    strong
                        .state
                        .lock()
                        .unwrap()
                        .listeners
                        .insert(binding.clone(), listener);
                    let weak_unsub = Arc::downgrade(&strong);
                    Box::new(move || {
                        if let Some(inner) = weak_unsub.upgrade() {
                            inner.state.lock().unwrap().listeners.remove(&binding);
                        }
                    })
                } else {
                    Box::new(|| {})
                }
            }),
            target: Arc::new(move || ConnectionTarget {
                server: server_id_for_target.clone(),
                session: session_id_for_target.clone(),
            }),
            focus: Arc::new(move |tab_id| {
                let Some(strong) = weak_focus.upgrade() else {
                    return;
                };
                let target_session = {
                    let mut state = strong.state.lock().unwrap();
                    let Some(entry) = state.live.get_mut(&id_for_focus) else {
                        return;
                    };
                    if entry.session.location.is_none() {
                        entry.held_focus = Some(tab_id);
                        return;
                    }
                    entry.session.clone()
                };
                strong.ctx.layout_open(
                    &strong.tab_key(tab_id.as_str()),
                    &target_session,
                    Some(OpenOptions {
                        tab: Some(OpenTabPlacement::Select),
                        background: None,
                    }),
                );
            }),
            preview: Arc::new(move |path| {
                if let Some(strong) = weak_preview.upgrade() {
                    strong.preview(&id_for_preview, path);
                }
            }),
            inspect: Arc::new(move |event: InspectEvent| {
                let Some(strong) = weak_inspect.upgrade() else {
                    return;
                };
                let callbacks: Vec<InspectFn> = strong
                    .state
                    .lock()
                    .unwrap()
                    .inspectors
                    .get(&id_for_inspect)
                    .map(|list| list.iter().map(|(_, cb)| Arc::clone(cb)).collect())
                    .unwrap_or_default();
                for cb in callbacks {
                    cb(event.clone());
                }
            }),
            page: Arc::new(move |event: PageEvent| {
                let Some(strong) = weak_page.upgrade() else {
                    return;
                };
                let url = {
                    let mut state = strong.state.lock().unwrap();
                    let entry = state.pages.entry(id_for_page.clone()).or_default();
                    entry.insert(
                        event.tab_id.as_str().to_owned(),
                        PageDetail {
                            icon: event.icon.clone(),
                            zoom: event.zoom,
                        },
                    );
                    state
                        .attachments
                        .get(&id_for_page)
                        .and_then(|att| att.browser.as_ref())
                        .and_then(|browser| browser.tabs.iter().find(|t| t.id == event.tab_id))
                        .map(|t| t.url.clone())
                };

                if let (Some(url), Some(icon)) = (url, event.icon) {
                    let history = strong.ctx.history();
                    let current = history.value();
                    if let Some(visits) = with_icon(&current.visits, &url, &icon) {
                        history.set(History { visits });
                    }
                }
            }),
            address: Arc::new(move |tab_id: TabID| {
                let Some(strong) = weak_address.upgrade() else {
                    return;
                };
                let callbacks: Vec<AddressFn> = strong
                    .state
                    .lock()
                    .unwrap()
                    .addressed
                    .get(&id_for_address)
                    .map(|list| list.iter().map(|(_, cb)| Arc::clone(cb)).collect())
                    .unwrap_or_default();
                for cb in callbacks {
                    cb(tab_id.clone());
                }
            }),
            change: Arc::new(move |next, mirror, native| {
                let Some(strong) = weak_change.upgrade() else {
                    return;
                };

                if next.error.as_deref() == Some("browser.pane.unsupported") {
                    strong
                        .state
                        .lock()
                        .unwrap()
                        .unsupported
                        .insert(server_id_for_change.clone());
                    strong.close(&id_for_change);
                    return;
                }

                let described_error = next.error.as_deref().map(|err| strong.describe(err));

                let should_mirror = {
                    let mut state = strong.state.lock().unwrap();
                    let Some(entry) = state.live.get_mut(&id_for_change) else {
                        return;
                    };

                    if next.registration != entry.registration {
                        entry.registration = next.registration.clone();
                        if entry.registration.is_some() {
                            entry.revision = entry.revision.saturating_add(1);
                        }
                    }

                    let registration_rev = entry.registration.as_ref().map(|_| entry.revision);
                    let has_location = entry.session.location.is_some();
                    if !has_location {
                        entry.held_mirror = Some(Arc::clone(&mirror));
                    }

                    state.attachments.insert(
                        id_for_change.clone(),
                        Attachment {
                            registration: registration_rev,
                            browser: next.browser.clone(),
                            embeds: next.embeds.clone(),
                            suspended: next.suspended,
                            persistent: next.persistent,
                            error: described_error,
                        },
                    );
                    has_location
                };

                if native {
                    strong.record(&id_for_change, next.browser.as_ref(), &next.embeds);
                }

                // After the store: closing a strip tab asks this model whether the desktop still has it.
                if should_mirror {
                    mirror();
                }
            }),
            strip: StripCallbacks {
                stored: Arc::new(move || {
                    let Some(strong) = weak_stored.upgrade() else {
                        return Vec::new();
                    };
                    let current_ref = strong
                        .state
                        .lock()
                        .unwrap()
                        .live
                        .get(&id_for_stored)
                        .map(|e| e.session.clone())
                        .unwrap_or_else(|| fallback_stored.clone());
                    strong.ctx.layout_stored(&current_ref)
                }),
                open: Arc::new(move |tab_id| {
                    let Some(strong) = weak_open.upgrade() else {
                        return;
                    };
                    let current_ref = strong
                        .state
                        .lock()
                        .unwrap()
                        .live
                        .get(&id_for_open)
                        .map(|e| e.session.clone())
                        .unwrap_or_else(|| fallback_open.clone());
                    let panel_key = strong.tab_key(tab_id.as_str());
                    if strong.ctx.layout_state(&panel_key, &current_ref) == PanelState::Closed {
                        strong.ctx.layout_open(
                            &panel_key,
                            &current_ref,
                            Some(OpenOptions {
                                tab: Some(OpenTabPlacement::Append),
                                background: None,
                            }),
                        );
                    }
                }),
                close: Arc::new(move |tab_id| {
                    let Some(strong) = weak_close.upgrade() else {
                        return;
                    };
                    let current_ref = strong
                        .state
                        .lock()
                        .unwrap()
                        .live
                        .get(&id_for_close)
                        .map(|e| e.session.clone())
                        .unwrap_or_else(|| fallback_close.clone());
                    strong
                        .ctx
                        .layout_close(&strong.tab_key(&tab_id), &current_ref);
                }),
            },
            scheduler: self.ctx.scheduler(),
        });

        let pending = session.pending;
        {
            let mut state = self.state.lock().unwrap();
            if state.live.contains_key(&id)
                || state.unsupported.contains(&session.server.id)
                || !session.server.compatible
            {
                drop(state);
                connection.dispose();
                return;
            }
            state.live.insert(
                id.clone(),
                LiveEntry {
                    session,
                    connection: connection.clone(),
                    registration: None,
                    revision: 0,
                    held_mirror: None,
                    held_focus: None,
                    previews: Vec::new(),
                },
            );
            state.attachments.insert(id, Attachment::default());
        }

        if !pending {
            connection.wake();
        }
    }

    fn wake_current(&self) {
        if !self.ctx.document_visible() {
            return;
        }
        let Some(view) = self.ctx.sessions_current() else {
            return;
        };
        let connection = self
            .state
            .lock()
            .unwrap()
            .live
            .get(&view.key)
            .map(|e| e.connection.clone());
        if let Some(conn) = connection {
            conn.wake();
        }
    }

    fn files_for(&self, session_key: &str) -> Option<Arc<dyn BrowserFiles>> {
        let screen = self.ctx.screen_files()?;
        let current = self.ctx.sessions_current()?;
        (current.key == session_key).then_some(screen)
    }

    fn handle_command_failure(&self, session_key: &str, is_tabs_open: bool, cause: &ConnectionError) {
        let described = if unavailable(cause) {
            None
        } else {
            Some(self.describe(&cause.message))
        };
        let mut state = self.state.lock().unwrap();
        if is_tabs_open {
            state.opening.remove(session_key);
        }
        if let Some(message) = described {
            state.errors.insert(session_key.to_owned(), message);
        }
    }

    fn start_command(
        self: &Arc<Self>,
        session_key: &str,
        action: Action,
    ) -> BoxFuture<Result<(), ConnectionError>> {
        let is_tabs_open = matches!(action, Action::TabsOpen { .. });
        let connection = {
            let mut state = self.state.lock().unwrap();
            state.errors.remove(session_key);
            if let Some(att) = state.attachments.get_mut(session_key) {
                att.error = None;
            }
            state
                .live
                .get(session_key)
                .map(|entry| entry.connection.clone())
        };

        let Some(connection) = connection else {
            let err = ConnectionError::new("browser.pane.unavailable");
            self.handle_command_failure(session_key, is_tabs_open, &err);
            return Box::pin(async move { Err(err) });
        };

        // Calling `connection.command` synchronously triggers `register()` immediately.
        let fut = connection.command(action);
        let inner = Arc::clone(self);
        let key = session_key.to_owned();
        Box::pin(async move {
            let result = fut.await;
            if let Err(ref cause) = result {
                inner.handle_command_failure(&key, is_tabs_open, cause);
            }
            result
        })
    }

    fn fire_command(self: &Arc<Self>, session_key: &str, action: Action) {
        let fut = self.start_command(session_key, action);
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            rt.spawn(async move {
                let _ = fut.await;
            });
        }
    }
}

/// Desktop browser extension model (`Model` in `browser/model.ts`).
#[derive(Clone)]
pub struct Model {
    inner: Arc<ModelInner>,
}

/// Convenience alias for [`Model`].
pub type BrowserModel = Model;

impl Model {
    /// Routes an incoming `browser.pane` IPC `"event"` payload to its registered binding listener.
    pub fn dispatch_pane_event(&self, binding: &str, event: PaneEvent) {
        let listener = self
            .inner
            .state
            .lock()
            .unwrap()
            .listeners
            .get(binding)
            .cloned();
        if let Some(cb) = listener {
            cb(event);
        }
    }

    /// Processes a change in the `browser.pane` IPC availability (`createKeyed(pane, ...)`).
    pub fn on_pane_changed(&self, active: bool) {
        let connections: Vec<Connection> = self
            .inner
            .state
            .lock()
            .unwrap()
            .live
            .values()
            .map(|entry| entry.connection.clone())
            .collect();
        for conn in connections {
            conn.refresh();
        }
        if active {
            self.inner.wake_current();
        }
    }

    /// Wakes the currently routed session's connection when the window/document is visible.
    pub fn wake_current(&self) {
        self.inner.wake_current();
    }

    /// Handles server events (`"session.created"` / `"session.execution.started"`).
    pub fn on_session_event(&self, server_id: &str, session_id: &str, event_type: &str) {
        if !matches!(event_type, "session.created" | "session.execution.started") {
            return;
        }
        let connections: Vec<Connection> = self
            .inner
            .state
            .lock()
            .unwrap()
            .live
            .values()
            .filter(|entry| entry.session.server.id == server_id && entry.session.id == session_id)
            .map(|entry| entry.connection.clone())
            .collect();
        for conn in connections {
            conn.wake();
        }
    }

    /// Synchronizes live attachments against `ctx.sessions_list()`, `ctx.sessions_current()`, and
    /// `ctx.screen_files()`:
    /// - Attaches the routed session once its server is compatible.
    /// - Flushes held mirror/focus writes when a session's `location` arrives.
    /// - Flushes queued agent previews when a session returns to screen.
    /// - Closes attachments whose shell tab closed or whose server became incompatible.
    pub fn sync(&self) {
        let list = self.inner.ctx.sessions_list();
        let current = self.inner.ctx.sessions_current();

        // 1. Attach routed session once compatible.
        if let Some(ref view) = current
            && !view.id.is_empty()
            && let Some(matched) = list.iter().find(|item| item.key == view.key)
            && matched.server.compatible
        {
            self.inner.attach(matched.clone());
        }

        // 2. Refresh stored SessionRef metadata, flush held location writes & previews, find stale.
        let by_key: HashMap<&str, &SessionRef> =
            list.iter().map(|item| (item.key.as_str(), item)).collect();
        let has_screen = self.inner.ctx.screen_files().is_some();
        let current_key = current.as_ref().map(|v| v.key.as_str());

        let mut mirrors_to_run: Vec<MirrorFn> = Vec::new();
        let mut focuses_to_run: Vec<(String, SessionRef)> = Vec::new();
        let mut previews_to_run: Vec<(String, Vec<String>)> = Vec::new();
        let mut stale_keys: Vec<String> = Vec::new();

        {
            let mut state = self.inner.state.lock().unwrap();
            for (key, entry) in &mut state.live {
                match by_key.get(key.as_str()) {
                    Some(updated) if updated.server.compatible => {
                        let had_location = entry.session.location.is_some();
                        entry.session = (*updated).clone();
                        let has_location = entry.session.location.is_some();
                        if !had_location && has_location {
                            if let Some(mirror) = entry.held_mirror.take() {
                                mirrors_to_run.push(mirror);
                            }
                            if let Some(tab_id) = entry.held_focus.take() {
                                focuses_to_run.push((
                                    self.inner.tab_key(tab_id.as_str()),
                                    entry.session.clone(),
                                ));
                            }
                        }
                        if has_screen
                            && current_key == Some(key.as_str())
                            && !entry.previews.is_empty()
                        {
                            let drained = std::mem::take(&mut entry.previews);
                            previews_to_run.push((key.clone(), drained));
                        }
                    }
                    _ => {
                        stale_keys.push(key.clone());
                    }
                }
            }
        }

        for mirror in mirrors_to_run {
            mirror();
        }
        for (panel_key, session_ref) in focuses_to_run {
            self.inner.ctx.layout_open(
                &panel_key,
                &session_ref,
                Some(OpenOptions {
                    tab: Some(OpenTabPlacement::Select),
                    background: None,
                }),
            );
        }
        for (session_key, paths) in previews_to_run {
            for path in paths {
                self.inner.preview(&session_key, path);
            }
        }
        for key in stale_keys {
            self.inner.close(&key);
        }
    }

    pub fn attachment(&self, session_key: &str) -> Option<Attachment> {
        self.inner
            .state
            .lock()
            .unwrap()
            .attachments
            .get(session_key)
            .cloned()
    }

    pub fn available(&self, session: &SessionRef) -> bool {
        let unsupported = self
            .inner
            .state
            .lock()
            .unwrap()
            .unsupported
            .contains(&session.server.id);
        !unsupported
            && !session.id.is_empty()
            && session.server.compatible
            && !self.inner.ctx.layout_narrow()
    }

    pub fn attached(&self, session_key: &str) -> bool {
        self.inner
            .state
            .lock()
            .unwrap()
            .attachments
            .get(session_key)
            .is_some_and(|value| value.registration.is_some() || value.browser.is_some())
    }

    pub fn pending(&self, session: &SessionRef) -> bool {
        let state = self.inner.state.lock().unwrap();
        match state.attachments.get(&session.key) {
            None => {
                !state.unsupported.contains(&session.server.id)
                    && session.server.compatible
                    && !session.pending
            }
            Some(value) => {
                value.registration.is_some() && value.browser.is_none() && value.error.is_none()
            }
        }
    }

    pub fn can_open(&self, session: &SessionRef, path: Option<&str>) -> bool {
        if !session.server.builtin || !self.available(session) || !self.attached(&session.key) {
            return false;
        }
        let Some(path) = path else {
            return true;
        };
        let Some(current) = self.inner.files_for(&session.key) else {
            return false;
        };
        !current.absolute(path)
    }

    pub fn open_file(&self, session_key: &str, path: &str) {
        if let Some(current) = self.inner.files_for(session_key) {
            self.open_url(session_key, workspace_file_url(current.as_ref(), path));
        }
    }

    pub fn open_url(&self, session_key: &str, url: impl Into<String>) {
        self.command(
            session_key,
            Action::TabsOpen {
                url: Some(url.into()),
                focus: None,
            },
        );
    }

    pub fn open_design(&self, session: &SessionRef) {
        let url = ModelInner::canvas_url(session);
        self.command(
            &session.key,
            Action::TabsOpen {
                url: Some(url),
                focus: Some(false),
            },
        );
    }

    fn canvas_tab(&self, session: &SessionRef) -> Option<(BrowserTab, Option<String>)> {
        let url = ModelInner::canvas_url(session);
        if url.is_empty() {
            return None;
        }
        let state = self.inner.state.lock().unwrap();
        let att = state.attachments.get(&session.key)?;
        let item = att
            .browser
            .as_ref()?
            .tabs
            .iter()
            .find(|item| item.url == url)?
            .clone();
        let embed = att.embeds.get(item.id.as_str()).cloned();
        Some((item, embed))
    }

    pub fn design_tab(&self, session: &SessionRef) -> Option<CanvasTab> {
        let (item, embed) = self.canvas_tab(session)?;
        Some(CanvasTab {
            id: item.id.as_str().to_owned(),
            embed,
            loading: item.loading,
            failed: item.load_error.is_some(),
            controls: item.title == DESIGN_CANVAS_TITLE,
        })
    }

    pub fn load_design(&self, session: &SessionRef, id: &str) {
        let Some((item, _)) = self.canvas_tab(session) else {
            return;
        };
        if item.id.as_str() != id {
            return;
        }
        let reg = self
            .inner
            .state
            .lock()
            .unwrap()
            .live
            .get(&session.key)
            .and_then(|e| e.registration.clone());
        if let Some(registration) = reg {
            registration.load(item.id);
        }
    }

    pub fn design_action(&self, session: &SessionRef, action: DesignCanvasAction) {
        let Some((item, _)) = self.canvas_tab(session) else {
            return;
        };
        if item.loading || item.load_error.is_some() || item.title != DESIGN_CANVAS_TITLE {
            return;
        }
        // Recheck location inside the document in case this tab navigated after the last inventory.
        let url = serde_json::to_string(&ModelInner::canvas_url(session)).unwrap_or_default();
        let event = serde_json::to_string(DESIGN_CANVAS_EVENT).unwrap_or_default();
        let detail = serde_json::to_string(&action).unwrap_or_default();
        let script = format!(
            r#"if(location.href==={url})document.getElementById("review")?.dispatchEvent(new CustomEvent({event},{{detail:{detail}}}))"#
        );
        self.command(
            &session.key,
            Action::Evaluate {
                tab_id: item.id,
                frame_id: None,
                r#ref: None,
                script,
            },
        );
    }

    pub fn command(&self, session_key: &str, action: Action) {
        self.inner.fire_command(session_key, action);
    }

    pub fn command_async(
        &self,
        session_key: &str,
        action: Action,
    ) -> BoxFuture<Result<(), ConnectionError>> {
        self.inner.start_command(session_key, action)
    }

    pub fn tab(&self, session_key: &str, tab_id: &str) -> Option<BrowserTab> {
        self.inner
            .state
            .lock()
            .unwrap()
            .attachments
            .get(session_key)
            .and_then(|att| att.browser.as_ref())
            .and_then(|browser| browser.tabs.iter().find(|item| item.id.as_str() == tab_id))
            .cloned()
    }

    /// Opens a blank tab for the user, whose pane then focuses the address field.
    pub fn open(&self, session: &SessionRef) {
        if !self.available(session) {
            return;
        }
        self.inner
            .state
            .lock()
            .unwrap()
            .opening
            .insert(session.key.clone());
        self.command(
            &session.key,
            Action::TabsOpen {
                url: None,
                focus: None,
            },
        );
    }

    /// Whether the user just opened a tab in this session; `true` once, for focusing its address.
    pub fn opened(&self, session_key: &str) -> bool {
        self.inner.state.lock().unwrap().opening.remove(session_key)
    }

    /// A page's icon and zoom, once this desktop reported them.
    pub fn page(&self, session_key: &str, tab_id: &str) -> Option<PageDetail> {
        self.inner
            .state
            .lock()
            .unwrap()
            .pages
            .get(session_key)
            .and_then(|tabs| tabs.get(tab_id))
            .cloned()
    }

    pub fn zoom(&self, session_key: &str, tab_id: TabID, zoom: Zoom) {
        let conn = self
            .inner
            .state
            .lock()
            .unwrap()
            .live
            .get(session_key)
            .map(|e| e.connection.clone());
        if let Some(conn) = conn {
            conn.zoom(tab_id, zoom);
        }
    }

    /// The page's cookie count; `None` while the pane cannot answer.
    pub fn site(
        &self,
        session_key: &str,
        tab_id: TabID,
    ) -> Option<BoxFuture<Result<SiteInfo, ConnectionError>>> {
        let conn = self
            .inner
            .state
            .lock()
            .unwrap()
            .live
            .get(session_key)
            .map(|e| e.connection.clone())?;
        conn.site(tab_id)
    }

    /// Deletes the page's cookies and stored data, and reloads it.
    pub fn clear_site(
        &self,
        session_key: &str,
        tab_id: TabID,
    ) -> Option<BoxFuture<Result<(), ConnectionError>>> {
        let conn = self
            .inner
            .state
            .lock()
            .unwrap()
            .live
            .get(session_key)
            .map(|e| e.connection.clone())?;
        conn.clear_site(tab_id)
    }

    pub fn persistent(&self, session_key: &str) -> Option<bool> {
        self.inner
            .state
            .lock()
            .unwrap()
            .attachments
            .get(session_key)
            .and_then(|att| att.persistent)
    }

    pub fn profile(
        &self,
        session_key: &str,
        persistent: bool,
    ) -> Option<BoxFuture<Result<(), ConnectionError>>> {
        let conn = self
            .inner
            .state
            .lock()
            .unwrap()
            .live
            .get(session_key)
            .map(|e| e.connection.clone())?;
        Some(Box::pin(async move { conn.profile(persistent).await }))
    }

    /// Pages the browser showed, newest first.
    pub fn visits(&self) -> Vec<Visit> {
        self.inner.ctx.history().value().visits
    }

    pub fn clear_history(&self) {
        self.inner.state.lock().unwrap().recorded.clear();
        self.inner
            .ctx
            .history()
            .set(History { visits: Vec::new() });
    }

    /// Subscribes to the page asking for the address field via its shortcut.
    pub fn on_address(&self, session_key: &str, listener: AddressFn) -> Cleanup {
        let sub_id = self.inner.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let key = session_key.to_owned();
        self.inner
            .state
            .lock()
            .unwrap()
            .addressed
            .entry(key.clone())
            .or_default()
            .push((sub_id, listener));

        let weak = Arc::downgrade(&self.inner);
        Box::new(move || {
            if let Some(strong) = weak.upgrade() {
                let mut state = strong.state.lock().unwrap();
                if let Some(list) = state.addressed.get_mut(&key) {
                    list.retain(|(id, _)| *id != sub_id);
                    if list.is_empty() {
                        state.addressed.remove(&key);
                    }
                }
            }
        })
    }

    /// Tab IDs to list in the side panel: the desktop's inventory, limited to tabs stored in the
    /// strip and excluding the design canvas tab. Until the first inventory arrives, returns `open`.
    pub fn tabs(&self, session: &SessionRef, open: &[String]) -> Vec<String> {
        if self.pending(session) {
            return open.to_vec();
        }
        if !self.attached(&session.key) {
            return Vec::new();
        }
        let canvas = ModelInner::canvas_url(session);
        let state = self.inner.state.lock().unwrap();
        state
            .attachments
            .get(&session.key)
            .and_then(|att| att.browser.as_ref())
            .map(|browser| {
                browser
                    .tabs
                    .iter()
                    .filter(|item| {
                        open.iter().any(|o| o == item.id.as_str())
                            && (canvas.is_empty() || item.url != canvas)
                    })
                    .map(|item| item.id.as_str().to_owned())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn error(&self, session_key: &str) -> Option<String> {
        let state = self.inner.state.lock().unwrap();
        state
            .errors
            .get(session_key)
            .cloned()
            .or_else(|| state.attachments.get(session_key).and_then(|a| a.error.clone()))
    }

    pub fn suspended(&self, session_key: &str) -> bool {
        self.inner
            .state
            .lock()
            .unwrap()
            .attachments
            .get(session_key)
            .is_some_and(|att| att.suspended)
    }

    /// The host embed of a tab's page, once main created the page.
    pub fn embed(&self, session_key: &str, tab_id: &str) -> Option<String> {
        self.inner
            .state
            .lock()
            .unwrap()
            .attachments
            .get(session_key)
            .and_then(|att| att.embeds.get(tab_id))
            .cloned()
    }

    /// Creates a restored tab's page on the active registration, which then reports its embed.
    pub fn load(&self, session_key: &str, tab_id: TabID) {
        let reg = self
            .inner
            .state
            .lock()
            .unwrap()
            .live
            .get(session_key)
            .and_then(|entry| entry.registration.clone());
        if let Some(registration) = reg {
            registration.load(tab_id);
        }
    }

    pub fn close_tab(&self, session_key: &str, tab_id: &str) {
        if let Some(item) = self.tab(session_key, tab_id) {
            self.command(session_key, Action::TabsClose { tab_id: item.id });
        }
    }

    pub fn focus_tab(&self, session_key: &str, tab_id: &str) {
        let Some(item) = self.tab(session_key, tab_id) else {
            return;
        };
        let already_focused = self
            .inner
            .state
            .lock()
            .unwrap()
            .attachments
            .get(session_key)
            .and_then(|att| att.browser.as_ref())
            .and_then(|b| b.focused_tab_id.as_ref())
            == Some(&item.id);
        if !already_focused {
            self.command(session_key, Action::TabsFocus { tab_id: item.id });
        }
    }

    /// Subscribes to element picker events (starting, stopping, or picking an element).
    pub fn on_inspect(&self, session_key: &str, listener: InspectFn) -> Cleanup {
        let sub_id = self.inner.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let key = session_key.to_owned();
        self.inner
            .state
            .lock()
            .unwrap()
            .inspectors
            .entry(key.clone())
            .or_default()
            .push((sub_id, listener));

        let weak = Arc::downgrade(&self.inner);
        Box::new(move || {
            if let Some(strong) = weak.upgrade() {
                let mut state = strong.state.lock().unwrap();
                if let Some(list) = state.inspectors.get_mut(&key) {
                    list.retain(|(id, _)| *id != sub_id);
                    if list.is_empty() {
                        state.inspectors.remove(&key);
                    }
                }
            }
        })
    }

    pub fn inspect(&self, session_key: &str, tab_id: TabID, enabled: bool) {
        let conn = self
            .inner
            .state
            .lock()
            .unwrap()
            .live
            .get(session_key)
            .map(|e| e.connection.clone());
        if let Some(conn) = conn {
            conn.inspect(tab_id, enabled);
        }
    }

    /// Flashes a picked element, or clears any highlight when `ref` is `None`.
    pub fn highlight(&self, session_key: &str, tab_id: TabID, r#ref: Option<BrowserRef>) {
        let conn = self
            .inner
            .state
            .lock()
            .unwrap()
            .live
            .get(session_key)
            .map(|e| e.connection.clone());
        if let Some(conn) = conn {
            conn.highlight(tab_id, r#ref);
        }
    }

    /// Shows the browser tab a comment names and flashes its element while the page still has it.
    pub fn reveal(&self, session: &SessionRef, href: &str) {
        let Some(target) = read_href(href) else {
            return;
        };
        let Some(item) = self.tab(&session.key, target.tab_id.as_str()) else {
            return;
        };
        self.inner.ctx.layout_open(
            &self.inner.tab_key(item.id.as_str()),
            session,
            Some(OpenOptions {
                tab: Some(OpenTabPlacement::Select),
                background: None,
            }),
        );
        if let Some(r) = target.r#ref {
            self.highlight(&session.key, item.id, Some(r));
        }
    }

    /// Returns the most recently mounted [`PaneHandle`], if any.
    pub fn pane(&self) -> Option<Arc<dyn PaneHandle>> {
        self.inner
            .state
            .lock()
            .unwrap()
            .panes
            .first()
            .map(|(_, handle)| Arc::clone(handle))
    }

    /// Mounts a [`PaneHandle`] at the top of the pane stack; returns a cleanup that unmounts it.
    pub fn mount(&self, handle: Arc<dyn PaneHandle>) -> Cleanup {
        let mount_id = self.inner.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        self.inner
            .state
            .lock()
            .unwrap()
            .panes
            .insert(0, (mount_id, handle));

        let weak = Arc::downgrade(&self.inner);
        Box::new(move || {
            if let Some(strong) = weak.upgrade() {
                strong
                    .state
                    .lock()
                    .unwrap()
                    .panes
                    .retain(|(id, _)| *id != mount_id);
            }
        })
    }

    /// Closes every live attachment (`onCleanup` in `browser/model.ts`).
    pub fn dispose(&self) {
        let keys: Vec<String> = self
            .inner
            .state
            .lock()
            .unwrap()
            .live
            .keys()
            .cloned()
            .collect();
        for key in keys {
            self.inner.close(&key);
        }
    }
}

impl BrowserDesign for Model {
    fn open(&self, session: &SessionRef) {
        self.open_design(session);
    }

    fn tab(&self, session: &SessionRef) -> Option<CanvasTab> {
        self.design_tab(session)
    }

    fn load(&self, session: &SessionRef, id: &str) {
        self.load_design(session, id);
    }

    fn action(&self, session: &SessionRef, action: DesignCanvasAction) {
        self.design_action(session, action);
    }
}

impl BrowserContract for Model {
    fn attached(&self, session: &SessionRef) -> bool {
        Self::attached(self, &session.key)
    }

    fn can_open(&self, session: &SessionRef, path: Option<&str>) -> bool {
        Self::can_open(self, session, path)
    }

    fn open(&self, session: &SessionRef, url: &str) {
        self.open_url(&session.key, url);
    }

    fn open_file(&self, session: &SessionRef, path: &str) {
        Self::open_file(self, &session.key, path);
    }

    fn design(&self) -> Option<&dyn BrowserDesign> {
        Some(self)
    }
}

/// Creates a new desktop browser [`Model`] (`createModel` in `browser/model.ts`).
pub fn create_model(ctx: Arc<dyn BrowserModelContext>) -> Model {
    let model = Model {
        inner: Arc::new(ModelInner {
            ctx,
            next_id: AtomicU64::new(0),
            state: Mutex::new(ModelState::default()),
        }),
    };
    model.sync();
    model
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::browser::connection::RegisterInput;
    use crate::gui_extensions::browser::i18n::en::lookup;
    use crate::gui_extensions::sdk::context::ServerRef;
    use crate::schema::location::Ref as LocationRef;
    use crate::schema::schema::AbsolutePath;
    use std::sync::atomic::AtomicBool;

    const TAB_1: &str = "tab_00000000-0000-4000-8000-000000000001";
    const TAB_2: &str = "tab_00000000-0000-4000-8000-000000000002";
    const TAB_CANVAS: &str = "tab_00000000-0000-4000-8000-000000000003";

    struct MockFiles {
        root: String,
    }

    impl WorkspaceRoot for MockFiles {
        fn root(&self) -> &str {
            &self.root
        }
    }

    impl BrowserFiles for MockFiles {
        fn absolute(&self, path: &str) -> bool {
            path.starts_with('/')
        }
    }

    struct MockPaneClient {
        registrations: Mutex<Vec<RegisterInput>>,
        commands: Mutex<Vec<(String, Action)>>,
        loads: Mutex<Vec<(String, TabID)>>,
        highlights: Mutex<Vec<(String, TabID, Option<BrowserRef>)>>,
        inspects: Mutex<Vec<(String, TabID, bool)>>,
        zooms: Mutex<Vec<(String, TabID, Zoom)>>,
        closed: Mutex<Vec<String>>,
        next_command_error: Mutex<Option<ConnectionError>>,
    }

    impl MockPaneClient {
        fn new() -> Self {
            Self {
                registrations: Mutex::new(Vec::new()),
                commands: Mutex::new(Vec::new()),
                loads: Mutex::new(Vec::new()),
                highlights: Mutex::new(Vec::new()),
                inspects: Mutex::new(Vec::new()),
                zooms: Mutex::new(Vec::new()),
                closed: Mutex::new(Vec::new()),
                next_command_error: Mutex::new(None),
            }
        }

        fn last_binding(&self) -> String {
            self.registrations
                .lock()
                .unwrap()
                .last()
                .expect("registration")
                .binding
                .clone()
        }
    }

    impl BrowserPaneClient for MockPaneClient {
        fn register(&self, input: RegisterInput) -> BoxFuture<Result<(), ConnectionError>> {
            self.registrations.lock().unwrap().push(input);
            Box::pin(async { Ok(()) })
        }

        fn load(&self, binding: String, tab_id: TabID) -> BoxFuture<Result<(), ConnectionError>> {
            self.loads.lock().unwrap().push((binding, tab_id));
            Box::pin(async { Ok(()) })
        }

        fn command(
            &self,
            binding: String,
            command: Action,
        ) -> BoxFuture<Result<(), ConnectionError>> {
            self.commands.lock().unwrap().push((binding, command));
            let err = self.next_command_error.lock().unwrap().take();
            Box::pin(async move {
                match err {
                    Some(e) => Err(e),
                    None => Ok(()),
                }
            })
        }

        fn inspect(
            &self,
            binding: String,
            tab_id: TabID,
            enabled: bool,
        ) -> BoxFuture<Result<(), ConnectionError>> {
            self.inspects
                .lock()
                .unwrap()
                .push((binding, tab_id, enabled));
            Box::pin(async { Ok(()) })
        }

        fn highlight(
            &self,
            binding: String,
            tab_id: TabID,
            r#ref: Option<BrowserRef>,
        ) -> BoxFuture<Result<(), ConnectionError>> {
            self.highlights
                .lock()
                .unwrap()
                .push((binding, tab_id, r#ref));
            Box::pin(async { Ok(()) })
        }

        fn zoom(
            &self,
            binding: String,
            tab_id: TabID,
            zoom: Zoom,
        ) -> BoxFuture<Result<(), ConnectionError>> {
            self.zooms.lock().unwrap().push((binding, tab_id, zoom));
            Box::pin(async { Ok(()) })
        }

        fn site(
            &self,
            _binding: String,
            _tab_id: TabID,
        ) -> BoxFuture<Result<SiteInfo, ConnectionError>> {
            Box::pin(async { Ok(SiteInfo { cookies: 4 }) })
        }

        fn clear_site(
            &self,
            _binding: String,
            _tab_id: TabID,
        ) -> BoxFuture<Result<(), ConnectionError>> {
            Box::pin(async { Ok(()) })
        }

        fn profile(
            &self,
            _binding: String,
            _persistent: bool,
        ) -> BoxFuture<Result<(), ConnectionError>> {
            Box::pin(async { Ok(()) })
        }

        fn close(&self, binding: String) -> BoxFuture<Result<(), ConnectionError>> {
            self.closed.lock().unwrap().push(binding);
            Box::pin(async { Ok(()) })
        }
    }

    struct MockContext {
        client: Mutex<Option<Arc<MockPaneClient>>>,
        sessions: Mutex<Vec<SessionRef>>,
        current: Mutex<Option<SessionRef>>,
        files: Mutex<Option<Arc<dyn BrowserFiles>>>,
        narrow: AtomicBool,
        visible: AtomicBool,
        stored_tabs: Mutex<Vec<String>>,
        opened_layout: Mutex<Vec<(String, Option<OpenOptions>)>>,
        closed_layout: Mutex<Vec<String>>,
        links: Mutex<Vec<Link>>,
        history: Arc<InMemoryBrowserHistoryStore>,
    }

    impl MockContext {
        fn new(client: Arc<MockPaneClient>, session: SessionRef) -> Self {
            Self {
                client: Mutex::new(Some(client)),
                sessions: Mutex::new(vec![session.clone()]),
                current: Mutex::new(Some(session)),
                files: Mutex::new(Some(Arc::new(MockFiles {
                    root: "/repo".to_owned(),
                }))),
                narrow: AtomicBool::new(false),
                visible: AtomicBool::new(true),
                stored_tabs: Mutex::new(Vec::new()),
                opened_layout: Mutex::new(Vec::new()),
                closed_layout: Mutex::new(Vec::new()),
                links: Mutex::new(Vec::new()),
                history: Arc::new(InMemoryBrowserHistoryStore::new()),
            }
        }
    }

    impl BrowserModelContext for MockContext {
        fn id(&self) -> &str {
            "browser"
        }

        fn t(&self, key: &str) -> String {
            lookup(key).unwrap_or(key).to_owned()
        }

        fn pane_client(&self) -> Option<Arc<dyn BrowserPaneClient>> {
            self.client
                .lock()
                .unwrap()
                .clone()
                .map(|c| c as Arc<dyn BrowserPaneClient>)
        }

        fn sessions_list(&self) -> Vec<SessionRef> {
            self.sessions.lock().unwrap().clone()
        }

        fn sessions_current(&self) -> Option<SessionRef> {
            self.current.lock().unwrap().clone()
        }

        fn screen_files(&self) -> Option<Arc<dyn BrowserFiles>> {
            self.files.lock().unwrap().clone()
        }

        fn layout_narrow(&self) -> bool {
            self.narrow.load(Ordering::SeqCst)
        }

        fn layout_stored(&self, _: &SessionRef) -> Vec<String> {
            self.stored_tabs.lock().unwrap().clone()
        }

        fn layout_state(&self, key: &str, _: &SessionRef) -> PanelState {
            let id = key.strip_prefix("browser:").unwrap_or(key);
            if self.stored_tabs.lock().unwrap().iter().any(|t| t == id) {
                PanelState::Open
            } else {
                PanelState::Closed
            }
        }

        fn layout_open(&self, key: &str, _: &SessionRef, options: Option<OpenOptions>) {
            self.opened_layout
                .lock()
                .unwrap()
                .push((key.to_owned(), options));
            if let Some(id) = key.strip_prefix("browser:") {
                let mut stored = self.stored_tabs.lock().unwrap();
                if !stored.iter().any(|t| t == id) {
                    stored.push(id.to_owned());
                }
            }
        }

        fn layout_close(&self, key: &str, _: &SessionRef) {
            self.closed_layout.lock().unwrap().push(key.to_owned());
            if let Some(id) = key.strip_prefix("browser:") {
                self.stored_tabs.lock().unwrap().retain(|t| t != id);
            }
        }

        fn links_open(&self, link: &Link) -> bool {
            self.links.lock().unwrap().push(link.clone());
            true
        }

        fn history(&self) -> Arc<dyn BrowserHistoryStore> {
            Arc::clone(&self.history) as Arc<dyn BrowserHistoryStore>
        }

        fn document_visible(&self) -> bool {
            self.visible.load(Ordering::SeqCst)
        }
    }

    struct StubPaneHandle {
        addr: String,
    }

    impl PaneHandle for StubPaneHandle {
        fn visible(&self) -> bool {
            true
        }
        fn address(&self) -> String {
            self.addr.clone()
        }
        fn reload(&self) {}
        fn inspectable(&self) -> bool {
            true
        }
        fn inspect(&self) {}
        fn focus_address(&self) {}
    }

    async fn flush_tasks() {
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
    }

    fn sample_session(with_location: bool) -> SessionRef {
        SessionRef {
            key: "sidecar\nses_1".to_owned(),
            id: "ses_1".to_owned(),
            tab: "tab-1".to_owned(),
            server: ServerRef {
                id: "sidecar".to_owned(),
                name: "Local".to_owned(),
                url: "http://127.0.0.1:4096".to_owned(),
                password: None,
                local: true,
                builtin: true,
                compatible: true,
                connected: true,
            },
            pending: false,
            location: with_location.then(|| LocationRef {
                directory: AbsolutePath::new("/repo"),
                workspace_id: None,
            }),
        }
    }

    fn make_tab(id: &str, url: &str, title: &str, loading: bool) -> BrowserTab {
        BrowserTab {
            id: TabID::make(id),
            url: url.to_owned(),
            title: title.to_owned(),
            loading,
            load_error: None,
            can_go_back: false,
            can_go_forward: false,
            generation: 1,
        }
    }

    #[tokio::test]
    async fn attaches_mirrors_records_history_icons_and_filters_canvas_tab() {
        let client = Arc::new(MockPaneClient::new());
        let session = sample_session(true);
        let ctx = Arc::new(MockContext::new(client.clone(), session.clone()));
        let model = create_model(ctx.clone());

        assert!(model.available(&session));
        assert!(model.attached(&session.key));
        assert!(model.pending(&session));
        assert!(model.can_open(&session, None));
        assert!(model.can_open(&session, Some("preview/index.html")));
        assert!(!model.can_open(&session, Some("/etc/passwd")));

        let binding = client.last_binding();
        let canvas_url = "http://127.0.0.1:4096/design/session/ses_1/review?embed=1&canvas=1";

        // Emit embed + loaded state with one normal page and one design canvas tab.
        model.dispatch_pane_event(
            &binding,
            PaneEvent::Embed {
                tab_id: TabID::make(TAB_1),
                embed: "embed-1".to_owned(),
            },
        );
        model.dispatch_pane_event(
            &binding,
            PaneEvent::State {
                state: Some(BrowserState {
                    tabs: vec![
                        make_tab(TAB_1, "https://example.com/docs", "Docs", false),
                        make_tab(TAB_CANVAS, canvas_url, DESIGN_CANVAS_TITLE, false),
                    ],
                    focused_tab_id: Some(TabID::make(TAB_1)),
                }),
                error: None,
            },
        );

        assert!(!model.pending(&session));
        assert_eq!(model.embed(&session.key, TAB_1).as_deref(), Some("embed-1"));

        // History records the loaded embedded web page (and skips canvas/unembedded tabs).
        let visits = model.visits();
        assert_eq!(visits.len(), 1);
        assert_eq!(visits[0].url, "https://example.com/docs");
        assert_eq!(visits[0].title, "Docs");
        assert_eq!(visits[0].icon, None);

        // Page event backfills icon onto history and records zoom.
        model.dispatch_pane_event(
            &binding,
            PaneEvent::Page(PageEvent {
                tab_id: TabID::make(TAB_1),
                icon: Some("data:image/png;base64,AAA".to_owned()),
                zoom: 1.25,
            }),
        );
        assert_eq!(model.page(&session.key, TAB_1).unwrap().zoom, 1.25);
        assert_eq!(
            model.visits()[0].icon.as_deref(),
            Some("data:image/png;base64,AAA")
        );

        // `tabs()` excludes the design canvas tab from the workbench strip list.
        let open = vec![TAB_1.to_owned(), TAB_CANVAS.to_owned(), TAB_2.to_owned()];
        assert_eq!(model.tabs(&session, &open), vec![TAB_1.to_owned()]);

        // Design tab & action dispatch.
        let canvas = model.design_tab(&session).expect("canvas tab");
        assert_eq!(canvas.id, TAB_CANVAS);
        assert!(canvas.controls);
        assert!(!canvas.loading);
        assert!(!canvas.failed);

        model.design_action(&session, DesignCanvasAction::Annotate);
        flush_tasks().await;
        let cmds = client.commands.lock().unwrap().clone();
        assert_eq!(cmds.len(), 1);
        match &cmds[0].1 {
            Action::Evaluate { tab_id, script, .. } => {
                assert_eq!(tab_id.as_str(), TAB_CANVAS);
                assert!(script.contains(DESIGN_CANVAS_EVENT));
                assert!(script.contains("\"annotate\""));
            }
            other => panic!("expected Evaluate, got {other:?}"),
        }

        // Reveal opens tab and highlights element ref.
        model.reveal(&session, &format!("{TAB_1}#e7"));
        model.load_design(&session, TAB_CANVAS);
        model.inspect(&session.key, TabID::make(TAB_1), true);
        model.zoom(&session.key, TabID::make(TAB_1), Zoom::In);
        flush_tasks().await;
        assert_eq!(client.highlights.lock().unwrap().len(), 1);
        assert_eq!(
            client.highlights.lock().unwrap()[0].2,
            Some(BrowserRef::make("e7"))
        );
        assert_eq!(client.loads.lock().unwrap().len(), 1);
        assert_eq!(client.loads.lock().unwrap()[0].1.as_str(), TAB_CANVAS);
        assert_eq!(client.inspects.lock().unwrap().len(), 1);
        assert!(client.inspects.lock().unwrap()[0].2);
        assert_eq!(client.zooms.lock().unwrap().len(), 1);
        assert_eq!(client.zooms.lock().unwrap()[0].2, Zoom::In);

        // Pruning a stored strip tab missing from desktop inventory closes it in layout.
        ctx.stored_tabs.lock().unwrap().push(TAB_2.to_owned());
        model.dispatch_pane_event(
            &binding,
            PaneEvent::State {
                state: Some(BrowserState {
                    tabs: vec![
                        make_tab(TAB_1, "https://example.com/docs", "Docs", false),
                        make_tab(TAB_CANVAS, canvas_url, DESIGN_CANVAS_TITLE, false),
                    ],
                    focused_tab_id: Some(TabID::make(TAB_1)),
                }),
                error: None,
            },
        );
        assert_eq!(
            *ctx.closed_layout.lock().unwrap(),
            vec![format!("browser:{TAB_2}")]
        );

        // Clear history resets visits.
        model.clear_history();
        assert!(model.visits().is_empty());

        // Disposing closes active registrations.
        model.dispose();
        flush_tasks().await;
        assert_eq!(*client.closed.lock().unwrap(), vec![binding]);
    }

    #[tokio::test]
    async fn defers_mirror_focus_and_previews_until_location_and_screen_arrive() {
        let client = Arc::new(MockPaneClient::new());
        let mut session = sample_session(false);
        let ctx = Arc::new(MockContext::new(client.clone(), session.clone()));
        // Screen initially unmounted.
        *ctx.files.lock().unwrap() = None;

        let model = create_model(ctx.clone());
        let binding = client.last_binding();

        // State, focus, and preview arrive before location & screen exist -> held.
        model.dispatch_pane_event(
            &binding,
            PaneEvent::State {
                state: Some(BrowserState {
                    tabs: vec![make_tab(TAB_1, "https://example.com", "Example", false)],
                    focused_tab_id: Some(TabID::make(TAB_1)),
                }),
                error: None,
            },
        );
        model.dispatch_pane_event(
            &binding,
            PaneEvent::Focus {
                tab_id: TabID::make(TAB_1),
            },
        );
        model.dispatch_pane_event(
            &binding,
            PaneEvent::Preview {
                path: "index.html".to_owned(),
            },
        );

        assert!(ctx.opened_layout.lock().unwrap().is_empty());
        assert!(ctx.links.lock().unwrap().is_empty());

        // Location arrives and screen mounts -> sync flushes mirror, focus, and previews.
        session.location = Some(LocationRef {
            directory: AbsolutePath::new("/repo"),
            workspace_id: None,
        });
        *ctx.sessions.lock().unwrap() = vec![session.clone()];
        *ctx.current.lock().unwrap() = Some(session);
        *ctx.files.lock().unwrap() = Some(Arc::new(MockFiles {
            root: "/repo".to_owned(),
        }));
        model.sync();

        assert!(!ctx.opened_layout.lock().unwrap().is_empty());
        assert_eq!(ctx.links.lock().unwrap().len(), 1);
        assert_eq!(ctx.links.lock().unwrap()[0].href, "index.html");
        assert_eq!(ctx.links.lock().unwrap()[0].background, Some(true));
    }

    #[tokio::test]
    async fn error_description_opening_flag_unsupported_server_and_pane_mount_stack() {
        let client = Arc::new(MockPaneClient::new());
        let session = sample_session(true);
        let ctx = Arc::new(MockContext::new(client.clone(), session.clone()));
        let model = create_model(ctx.clone());
        let binding = client.last_binding();

        // `open` sets one-shot `opened` flag.
        model.open(&session);
        assert!(model.opened(&session.key));
        assert!(!model.opened(&session.key));
        flush_tasks().await;

        // Refused address command translates error message and clears opening flag.
        *client.next_command_error.lock().unwrap() =
            Some(ConnectionError::new("browser.address.credentials"));
        model
            .command_async(
                &session.key,
                Action::TabsOpen {
                    url: Some("https://user:pass@example.com".to_owned()),
                    focus: None,
                },
            )
            .await
            .unwrap_err();
        assert_eq!(
            model.error(&session.key).as_deref(),
            Some("Addresses with a user name or password can't open here.")
        );

        // Pane mount stack returns newest handle first and restores previous on unmount.
        let p1 = Arc::new(StubPaneHandle {
            addr: "one".to_owned(),
        });
        let p2 = Arc::new(StubPaneHandle {
            addr: "two".to_owned(),
        });
        let unmount_1 = model.mount(p1);
        let unmount_2 = model.mount(p2);
        assert_eq!(model.pane().unwrap().address(), "two");
        unmount_2();
        assert_eq!(model.pane().unwrap().address(), "one");
        unmount_1();
        assert!(model.pane().is_none());

        // Unsupported error marks server unsupported and closes attachment.
        model.dispatch_pane_event(
            &binding,
            PaneEvent::State {
                state: None,
                error: Some("browser.pane.unsupported".to_owned()),
            },
        );
        assert!(!model.available(&session));
        assert!(!model.attached(&session.key));
        assert!(!model.pending(&session));
    }
}
