//! 1:1 port of `packages/app/src/runtime/extension/host-apis.tsx` (and `attachment.ts`).
//!
//! Headless Rust state, owned Review contribution API, pre-mount write queuing (`HostApis`),
//! and session/layout attachment controllers (Rule 6: no DOM/JSX).

use crate::gui_extensions::sdk::core::{Cleanup, OnceCleanup};
use crate::gui_extensions::sdk::{
    AbortSignal, MountedSession, ReviewAnnotationContribution, ReviewAnnotationLoadFn,
    ReviewLensContribution, ReviewLensFileFn, ReviewLensHunkFn, SessionScreen,
};
use crate::runtime::server::scope::{ServerScope, SessionRouteKey, SessionStateKey};
use crate::util::encode::base64_encode;
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

// ---------------------------------------------------------------------------
// Reactive owner scope (headless equivalent of SolidJS createRoot / getOwner / onCleanup)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct OwnerCleanups {
    disposed: bool,
    cleanups: Vec<Cleanup>,
}

thread_local! {
    static CURRENT_OWNER: RefCell<Option<Arc<Mutex<OwnerCleanups>>>> = const { RefCell::new(None) };
}

struct OwnerGuard {
    previous: Option<Arc<Mutex<OwnerCleanups>>>,
}

impl Drop for OwnerGuard {
    fn drop(&mut self) {
        CURRENT_OWNER.with(|slot| {
            *slot.borrow_mut() = self.previous.take();
        });
    }
}

/// Disposes a reactive owner scope created by [`create_root`], running registered cleanups once.
#[derive(Clone)]
pub struct OwnerDispose {
    cleanups: Arc<Mutex<OwnerCleanups>>,
}

impl OwnerDispose {
    pub fn dispose(&self) {
        let pending = {
            let mut guard = self.cleanups.lock().unwrap();
            if guard.disposed {
                return;
            }
            guard.disposed = true;
            std::mem::take(&mut guard.cleanups)
        };
        for cleanup in pending {
            cleanup();
        }
    }
}

/// Runs `init` inside a new reactive owner scope and returns its result alongside the disposer.
pub fn create_root<T>(init: impl FnOnce(OwnerDispose) -> T) -> T {
    let owner = Arc::new(Mutex::new(OwnerCleanups::default()));
    let dispose = OwnerDispose {
        cleanups: Arc::clone(&owner),
    };
    let previous = CURRENT_OWNER.with(|slot| slot.borrow_mut().replace(owner));
    let _guard = OwnerGuard { previous };
    init(dispose)
}

/// Returns true when executing inside an active [`create_root`] owner scope (`getOwner()`).
pub fn has_owner() -> bool {
    CURRENT_OWNER.with(|slot| slot.borrow().is_some())
}

/// Registers a cleanup callback on the current owner scope (`onCleanup`).
/// Returns `true` if an owner was active, `false` otherwise.
pub fn on_cleanup(cleanup: impl FnOnce() + Send + 'static) -> bool {
    let current = CURRENT_OWNER.with(|slot| slot.borrow().clone());
    let Some(owner) = current else {
        return false;
    };
    let mut cleanup = Some(cleanup);
    let run_immediately = {
        let mut guard = owner.lock().unwrap();
        if guard.disposed {
            true
        } else {
            if let Some(cb) = cleanup.take() {
                guard.cleanups.push(Box::new(cb));
            }
            false
        }
    };
    if run_immediately
        && let Some(cb) = cleanup
    {
        cb();
    }
    true
}

// ---------------------------------------------------------------------------
// Extension abort controller with synchronous abort listeners
// ---------------------------------------------------------------------------

struct ExtensionAbortInner {
    signal: AbortSignal,
    listeners: Mutex<Vec<Cleanup>>,
}

/// Extension-lifetime abort controller whose signal supports synchronous `on_abort` listeners
/// in addition to the async [`AbortSignal`] token.
#[derive(Clone)]
pub struct ExtensionAbortController {
    inner: Arc<ExtensionAbortInner>,
}

impl Default for ExtensionAbortController {
    fn default() -> Self {
        Self::new()
    }
}

impl ExtensionAbortController {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(ExtensionAbortInner {
                signal: AbortSignal::new(),
                listeners: Mutex::new(Vec::new()),
            }),
        }
    }

    pub fn signal(&self) -> ExtensionAbortSignal {
        ExtensionAbortSignal {
            inner: Arc::clone(&self.inner),
        }
    }

    pub fn abort(&self) {
        self.inner.signal.abort();
        let listeners = {
            let mut guard = self.inner.listeners.lock().unwrap();
            std::mem::take(&mut *guard)
        };
        for listener in listeners {
            listener();
        }
    }
}

#[derive(Clone)]
pub struct ExtensionAbortSignal {
    inner: Arc<ExtensionAbortInner>,
}

impl ExtensionAbortSignal {
    pub fn is_aborted(&self) -> bool {
        self.inner.signal.is_aborted()
    }

    pub fn abort_signal(&self) -> AbortSignal {
        self.inner.signal.clone()
    }

    /// Registers a one-shot listener run synchronously when aborted (or immediately if already aborted).
    pub fn on_abort(&self, listener: impl FnOnce() + Send + 'static) {
        let mut guard = self.inner.listeners.lock().unwrap();
        if self.inner.signal.is_aborted() {
            drop(guard);
            listener();
            return;
        }
        guard.push(Box::new(listener));
    }
}

// ---------------------------------------------------------------------------
// Review contribution API (`createReviewApi`)
// ---------------------------------------------------------------------------

/// Input for [`ReviewApi::lens`].
pub struct ReviewLens {
    pub id: String,
    pub title: String,
    pub file: Option<ReviewLensFileFn>,
    pub hunk: Option<ReviewLensHunkFn>,
}

/// Input for [`ReviewApi::annotations`].
pub struct ReviewAnnotationSource {
    pub id: String,
    pub title: String,
    pub load: ReviewAnnotationLoadFn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReviewActionPlacement {
    Toolbar,
    File,
    Comment,
    ChangeRequest,
}

pub struct ReviewActionInput<'a> {
    pub session: &'a MountedSession,
    pub screen: &'a SessionScreen,
    pub file: Option<&'a str>,
    pub comment_id: Option<&'a str>,
    pub signal: AbortSignal,
}

pub type ReviewActionFuture = Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;
pub type ReviewActionWhenFn = Box<dyn Fn(&ReviewActionInput<'_>) -> bool + Send + Sync>;
pub type ReviewActionRunFn = Box<dyn Fn(ReviewActionInput<'_>) -> ReviewActionFuture + Send + Sync>;

/// Input for [`ReviewApi::action`].
pub struct ReviewAction {
    pub id: String,
    pub title: String,
    pub placement: ReviewActionPlacement,
    pub icon: Option<String>,
    pub when: Option<ReviewActionWhenFn>,
    pub run: ReviewActionRunFn,
}

/// Registered review action plus its host-owned lifetime (`ReviewActionContribution`).
pub struct ReviewActionContribution {
    pub id: String,
    pub title: String,
    pub placement: ReviewActionPlacement,
    pub icon: Option<String>,
    pub when: Option<ReviewActionWhenFn>,
    pub run: ReviewActionRunFn,
    pub owner: String,
    pub signal: AbortSignal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReviewRegistryKind {
    Lens,
    Annotation,
    Action,
}

pub enum ReviewContribution {
    Lens(ReviewLensContribution),
    Annotation(ReviewAnnotationContribution),
    Action(ReviewActionContribution),
}

impl ReviewContribution {
    pub fn id(&self) -> &str {
        match self {
            Self::Lens(v) => &v.id,
            Self::Annotation(v) => &v.id,
            Self::Action(v) => &v.id,
        }
    }

    pub fn owner(&self) -> &str {
        match self {
            Self::Lens(v) => &v.owner,
            Self::Annotation(v) => &v.owner,
            Self::Action(v) => &v.owner,
        }
    }

    pub fn signal(&self) -> &AbortSignal {
        match self {
            Self::Lens(v) => &v.signal,
            Self::Annotation(v) => &v.signal,
            Self::Action(v) => &v.signal,
        }
    }
}

/// Minimal context surface required by [`create_review_api`] (`Pick<Context, "add" | "signal">`).
pub trait ReviewContext: Send + Sync {
    fn signal(&self) -> ExtensionAbortSignal;
    fn add(&self, registry: ReviewRegistryKind, item: ReviewContribution) -> Cleanup;
}

/// Owned Review contribution API for one extension instance.
#[derive(Clone)]
pub struct ReviewApi {
    extension: String,
    sequence: Arc<AtomicU64>,
    context: Arc<dyn ReviewContext>,
}

impl ReviewApi {
    fn register(&self, registry: ReviewRegistryKind, make: impl FnOnce(String, AbortSignal) -> ReviewContribution) -> OnceCleanup {
        let controller = AbortSignal::new();
        let seq = self.sequence.fetch_add(1, Ordering::SeqCst) + 1;
        let owner = format!("{}:{seq}", self.extension);
        let item = make(owner, controller.clone());
        let remove = self.context.add(registry, item);

        let cleanup = OnceCleanup::new(move || {
            controller.abort();
            remove();
        });

        let cleanup_for_lifetime = cleanup.clone();
        if has_owner() {
            on_cleanup(move || cleanup_for_lifetime.call());
        } else {
            self.context.signal().on_abort(move || cleanup_for_lifetime.call());
        }

        cleanup
    }

    pub fn lens(&self, lens: ReviewLens) -> OnceCleanup {
        self.register(ReviewRegistryKind::Lens, |owner, signal| {
            ReviewContribution::Lens(ReviewLensContribution {
                id: lens.id,
                title: lens.title,
                owner,
                signal,
                file: lens.file,
                hunk: lens.hunk,
            })
        })
    }

    pub fn annotations(&self, source: ReviewAnnotationSource) -> OnceCleanup {
        self.register(ReviewRegistryKind::Annotation, |owner, signal| {
            ReviewContribution::Annotation(ReviewAnnotationContribution {
                id: source.id,
                title: source.title,
                owner,
                signal,
                load: source.load,
            })
        })
    }

    pub fn action(&self, action: ReviewAction) -> OnceCleanup {
        self.register(ReviewRegistryKind::Action, |owner, signal| {
            ReviewContribution::Action(ReviewActionContribution {
                id: action.id,
                title: action.title,
                placement: action.placement,
                icon: action.icon,
                when: action.when,
                run: action.run,
                owner,
                signal,
            })
        })
    }
}

/// Creates the owned Review contribution API for one extension instance (`createReviewApi`).
pub fn create_review_api(
    extension: impl Into<String>,
    context: Arc<dyn ReviewContext>,
) -> ReviewApi {
    ReviewApi {
        extension: extension.into(),
        sequence: Arc::new(AtomicU64::new(0)),
        context,
    }
}

// ---------------------------------------------------------------------------
// HostApis & pre-mount write queue (`createHostApis`)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelState {
    #[default]
    Closed,
    Open,
    Active,
    Visible,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OpenTabPlacement {
    #[default]
    Open,
    Preview,
    Append,
    Select,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenOptions {
    pub tab: Option<OpenTabPlacement>,
    pub background: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockPlacement {
    #[default]
    Side,
    Bottom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ScrollOffset {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceRemovedEvent {
    pub server: String,
    pub directory: String,
}

pub type WorkspaceRemovedHandler = Arc<dyn Fn(&WorkspaceRemovedEvent) + Send + Sync>;

/// Interface mounted once the app interface attaches to [`HostApis`].
pub trait AttachedHost: Send + Sync {
    fn layout_ready(&self) -> bool {
        false
    }
    fn open_panel(&self, key: &str, session_key: &str, options: Option<OpenOptions>);
    fn close_panel(&self, key: &str, session_key: &str);
    fn toggle_panel(&self, key: &str, session_key: &str);
    fn panel_state(&self, key: &str, session_key: &str) -> PanelState {
        let _ = (key, session_key);
        PanelState::Closed
    }
    fn stored_panels(&self, extension: &str, session_key: &str) -> Vec<String> {
        let _ = (extension, session_key);
        Vec::new()
    }
    fn side_opened(&self, session_key: &str) -> bool {
        let _ = session_key;
        false
    }
    fn toggle_side(&self, session_key: &str);
    fn sidebar_opened(&self) -> bool {
        true
    }
    fn dock_opened(&self, session_key: &str) -> bool {
        let _ = session_key;
        false
    }
    fn dock_placement(&self) -> DockPlacement {
        DockPlacement::Side
    }
    fn scroll_get(&self, session_key: &str, key: &str) -> Option<ScrollOffset> {
        let _ = (session_key, key);
        None
    }
    fn scroll_set(&self, session_key: &str, key: &str, value: ScrollOffset);
    fn open_settings(&self, page: Option<&str>);
    fn open_project(&self, server: &str, title: &str);
    fn open_session(&self, server: &str, session_id: &str);
    fn current_session(&self) -> Option<MountedSession> {
        None
    }
    fn current_screen(&self) -> Option<SessionScreen> {
        None
    }
    fn routing(&self) -> bool {
        false
    }
    fn path(&self) -> String {
        String::new()
    }
    fn servers(&self) -> Vec<String> {
        Vec::new()
    }
    fn keybind(&self, command: &str) -> Vec<String> {
        let _ = command;
        Vec::new()
    }
}

type EarlyWrite = Box<dyn FnOnce(&dyn AttachedHost) + Send>;

struct HostApisInner {
    narrow: bool,
    attached: Option<(u64, Arc<dyn AttachedHost>)>,
    next_attach_id: u64,
    early: Vec<EarlyWrite>,
    removed_listeners: Vec<(u64, WorkspaceRemovedHandler)>,
    next_listener_id: u64,
    memory: HashMap<String, Arc<Mutex<Value>>>,
}

/// HostApis the extension host owns (`createHostApis`).
/// Reads return documented defaults before mount; writes wait and flush in call order upon [`HostApis::attach`].
#[derive(Clone)]
pub struct HostApis {
    inner: Arc<Mutex<HostApisInner>>,
}

impl Default for HostApis {
    fn default() -> Self {
        Self::new(false)
    }
}

impl HostApis {
    pub fn new(narrow: bool) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HostApisInner {
                narrow,
                attached: None,
                next_attach_id: 1,
                early: Vec::new(),
                removed_listeners: Vec::new(),
                next_listener_id: 1,
                memory: HashMap::new(),
            })),
        }
    }

    pub fn narrow(&self) -> bool {
        self.inner.lock().unwrap().narrow
    }

    pub fn set_narrow(&self, narrow: bool) {
        self.inner.lock().unwrap().narrow = narrow;
    }

    fn write(&self, run: impl FnOnce(&dyn AttachedHost) + Send + 'static) {
        let immediate = {
            let mut guard = self.inner.lock().unwrap();
            if guard.early.is_empty()
                && let Some((_, ref attached)) = guard.attached
            {
                Some(Arc::clone(attached))
            } else {
                guard.early.push(Box::new(run));
                return;
            }
        };
        if let Some(attached) = immediate {
            let _ = catch_unwind(AssertUnwindSafe(|| run(attached.as_ref())));
        }
    }

    /// Runs `run` immediately when the interface is mounted and no write waits; otherwise
    /// behind earlier queued writes when [`Self::attach`] flushes. Returned handle cancels a waiting run.
    pub fn when_mounted(&self, run: impl FnOnce() + Send + 'static) -> OnceCleanup {
        let cancelled = Arc::new(AtomicBool::new(false));
        let cancelled_for_run = Arc::clone(&cancelled);
        self.write(move |_| {
            if !cancelled_for_run.load(Ordering::SeqCst) {
                run();
            }
        });
        OnceCleanup::new(move || {
            cancelled.store(true, Ordering::SeqCst);
        })
    }

    /// Mounts the interface and flushes all waiting writes in call order, isolating panics per write.
    /// Returns a detach handle that detaches only if this exact attachment is still mounted.
    pub fn attach(&self, value: Arc<dyn AttachedHost>) -> OnceCleanup {
        let (attach_id, queued) = {
            let mut guard = self.inner.lock().unwrap();
            let id = guard.next_attach_id;
            guard.next_attach_id += 1;
            guard.attached = Some((id, Arc::clone(&value)));
            (id, std::mem::take(&mut guard.early))
        };
        for run in queued {
            let _ = catch_unwind(AssertUnwindSafe(|| run(value.as_ref())));
        }

        let inner = Arc::clone(&self.inner);
        OnceCleanup::new(move || {
            let mut guard = inner.lock().unwrap();
            if guard
                .attached
                .as_ref()
                .is_some_and(|(current_id, _)| *current_id == attach_id)
            {
                guard.attached = None;
            }
        })
    }

    /// Subscribes to workspace removal events (`workspaces.on("remove", handler)`).
    pub fn on_workspace_removed(&self, handler: WorkspaceRemovedHandler) -> OnceCleanup {
        let id = {
            let mut guard = self.inner.lock().unwrap();
            let id = guard.next_listener_id;
            guard.next_listener_id += 1;
            guard.removed_listeners.push((id, handler));
            id
        };
        let inner = Arc::clone(&self.inner);
        OnceCleanup::new(move || {
            inner
                .lock()
                .unwrap()
                .removed_listeners
                .retain(|(entry_id, _)| *entry_id != id);
        })
    }

    /// Notifies all workspace removal listeners (`workspaceRemoved`).
    pub fn workspace_removed(&self, server: impl Into<String>, directory: impl Into<String>) {
        let event = WorkspaceRemovedEvent {
            server: server.into(),
            directory: directory.into(),
        };
        let listeners: Vec<WorkspaceRemovedHandler> = self
            .inner
            .lock()
            .unwrap()
            .removed_listeners
            .iter()
            .map(|(_, h)| Arc::clone(h))
            .collect();
        for handler in listeners {
            handler(&event);
        }
    }

    /// Window-local memory store (`storage.memory`): first open creates it with `initial`,
    /// subsequent opens return the same store and ignore `initial`.
    pub fn memory(&self, extension: &str, key: &str, initial: Value) -> Arc<Mutex<Value>> {
        let name = format!("{extension}.{key}");
        let mut guard = self.inner.lock().unwrap();
        Arc::clone(
            guard
                .memory
                .entry(name)
                .or_insert_with(|| Arc::new(Mutex::new(initial))),
        )
    }

    pub fn layout_ready(&self) -> bool {
        self.inner
            .lock()
            .unwrap()
            .attached
            .as_ref()
            .is_some_and(|(_, a)| a.layout_ready())
    }

    pub fn layout_open(&self, key: impl Into<String>, session_key: impl Into<String>, options: Option<OpenOptions>) {
        let key = key.into();
        let session_key = session_key.into();
        self.write(move |a| a.open_panel(&key, &session_key, options));
    }

    pub fn layout_close(&self, key: impl Into<String>, session_key: impl Into<String>) {
        let key = key.into();
        let session_key = session_key.into();
        self.write(move |a| a.close_panel(&key, &session_key));
    }

    pub fn layout_toggle(&self, key: impl Into<String>, session_key: impl Into<String>) {
        let key = key.into();
        let session_key = session_key.into();
        self.write(move |a| a.toggle_panel(&key, &session_key));
    }

    pub fn layout_state(&self, key: &str, session_key: &str) -> PanelState {
        self.inner
            .lock()
            .unwrap()
            .attached
            .as_ref()
            .map_or(PanelState::Closed, |(_, a)| a.panel_state(key, session_key))
    }

    pub fn layout_stored(&self, extension: &str, session_key: &str) -> Vec<String> {
        self.inner
            .lock()
            .unwrap()
            .attached
            .as_ref()
            .map_or_else(Vec::new, |(_, a)| a.stored_panels(extension, session_key))
    }

    pub fn layout_side_opened(&self, session_key: &str) -> bool {
        self.inner
            .lock()
            .unwrap()
            .attached
            .as_ref()
            .is_some_and(|(_, a)| a.side_opened(session_key))
    }

    pub fn layout_side_toggle(&self, session_key: impl Into<String>) {
        let session_key = session_key.into();
        self.write(move |a| a.toggle_side(&session_key));
    }

    pub fn layout_sidebar_opened(&self) -> bool {
        self.inner
            .lock()
            .unwrap()
            .attached
            .as_ref()
            .is_none_or(|(_, a)| a.sidebar_opened())
    }

    pub fn layout_dock_opened(&self, session_key: &str) -> bool {
        self.inner
            .lock()
            .unwrap()
            .attached
            .as_ref()
            .is_some_and(|(_, a)| a.dock_opened(session_key))
    }

    pub fn layout_dock_placement(&self) -> DockPlacement {
        self.inner
            .lock()
            .unwrap()
            .attached
            .as_ref()
            .map_or(DockPlacement::Side, |(_, a)| a.dock_placement())
    }

    pub fn layout_scroll_get(&self, session_key: &str, key: &str) -> Option<ScrollOffset> {
        self.inner
            .lock()
            .unwrap()
            .attached
            .as_ref()
            .and_then(|(_, a)| a.scroll_get(session_key, key))
    }

    pub fn layout_scroll_set(
        &self,
        session_key: impl Into<String>,
        key: impl Into<String>,
        value: ScrollOffset,
    ) {
        let session_key = session_key.into();
        let key = key.into();
        self.write(move |a| a.scroll_set(&session_key, &key, value));
    }

    pub fn layout_settings(&self, page: Option<String>) {
        self.write(move |a| a.open_settings(page.as_deref()));
    }

    pub fn layout_project(&self, server: impl Into<String>, title: impl Into<String>) {
        let server = server.into();
        let title = title.into();
        self.write(move |a| a.open_project(&server, &title));
    }

    pub fn sessions_open(&self, server: impl Into<String>, session_id: impl Into<String>) {
        let server = server.into();
        let session_id = session_id.into();
        self.write(move |a| a.open_session(&server, &session_id));
    }

    pub fn sessions_current(&self) -> Option<MountedSession> {
        self.inner
            .lock()
            .unwrap()
            .attached
            .as_ref()
            .and_then(|(_, a)| a.current_session())
    }

    /// Returns the mounted screen only when `sessions_current()` is defined (matching `screen.current()`).
    pub fn screen_current(&self) -> Option<SessionScreen> {
        let guard = self.inner.lock().unwrap();
        let (_, attached) = guard.attached.as_ref()?;
        attached.current_session()?;
        attached.current_screen()
    }

    pub fn router_routing(&self) -> bool {
        self.inner
            .lock()
            .unwrap()
            .attached
            .as_ref()
            .is_some_and(|(_, a)| a.routing())
    }

    pub fn router_path(&self) -> String {
        self.inner
            .lock()
            .unwrap()
            .attached
            .as_ref()
            .map_or_else(String::new, |(_, a)| a.path())
    }

    pub fn servers_list(&self) -> Vec<String> {
        self.inner
            .lock()
            .unwrap()
            .attached
            .as_ref()
            .map_or_else(Vec::new, |(_, a)| a.servers())
    }

    pub fn keybind(&self, command: &str) -> Vec<String> {
        self.inner
            .lock()
            .unwrap()
            .attached
            .as_ref()
            .map_or_else(Vec::new, |(_, a)| a.keybind(command))
    }
}

pub fn create_host_apis(narrow: bool) -> HostApis {
    HostApis::new(narrow)
}

// ---------------------------------------------------------------------------
// Extension attachment pure state machines (`createExtensionAttachment`)
// ---------------------------------------------------------------------------

/// Strips `${extension}:` prefix from stored strip keys for one extension.
pub fn stored_extension_tabs(extension: &str, all_keys: &[String]) -> Vec<String> {
    let prefix = format!("{extension}:");
    all_keys
        .iter()
        .filter_map(|key| key.strip_prefix(&prefix).map(str::to_owned))
        .collect()
}

/// Computes the scoped layout state key for a session's directory and id.
pub fn session_state_key(
    scope: &ServerScope,
    directory: &str,
    session_id: &str,
) -> Result<SessionStateKey> {
    let encoded_dir = base64_encode(directory);
    let route = SessionRouteKey::from_route(Some(&encoded_dir), Some(session_id))?;
    SessionStateKey::from(scope, &route)
}

/// Narrow-screen per-visit view state (`mobile` / `mobileView` / `selectMobile` in `host-apis.tsx`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MobileViewController {
    routed: Option<String>,
    visit: u64,
    session: Option<String>,
    view: String,
    selected_visit: u64,
}

impl Default for MobileViewController {
    fn default() -> Self {
        Self::new()
    }
}

impl MobileViewController {
    pub fn new() -> Self {
        Self {
            routed: None,
            visit: 0,
            session: None,
            view: "session".to_owned(),
            selected_visit: 0,
        }
    }

    pub fn set_routed(&mut self, key: Option<String>) {
        if self.routed != key {
            self.routed = key;
            self.visit += 1;
        }
    }

    pub fn select(&mut self, session_key: &str, view: impl Into<String>) {
        let target_visit = if self.routed.as_deref() == Some(session_key) {
            self.visit
        } else {
            self.visit + 1
        };
        self.session = Some(session_key.to_owned());
        self.view = view.into();
        self.selected_visit = target_visit;
    }

    pub fn current(&self, mounted_session_key: Option<&str>) -> &str {
        if self.session.as_deref() == mounted_session_key && self.selected_visit == self.visit {
            &self.view
        } else {
            "session"
        }
    }
}

/// Tracks which panel toggle opened each side-region visit so closing the last panel the
/// region was opened for also closes the region (lines 606-620 & 805-830 of `host-apis.tsx`).
#[derive(Clone, Debug, Default)]
pub struct SideToggleController {
    next_token: u64,
    visits: HashMap<String, u64>,
    opened_for: HashMap<u64, String>,
}

impl SideToggleController {
    pub fn new() -> Self {
        Self::default()
    }

    /// Synchronizes open side-region visit tokens; a closed region drops its token so reopening gets a new one.
    pub fn sync_open_sessions(&mut self, open_session_keys: &HashSet<String>) {
        self.visits.retain(|key, token| {
            let keep = open_session_keys.contains(key);
            if !keep {
                self.opened_for.remove(token);
            }
            keep
        });
        for key in open_session_keys {
            self.visits.entry(key.clone()).or_insert_with(|| {
                self.next_token += 1;
                self.next_token
            });
        }
    }

    /// Records that a panel was toggled open. Returns true if `key` is now the region's owner.
    pub fn record_toggle_open(&mut self, session_key: &str, panel_key: &str, was_open: bool) {
        if was_open {
            if let Some(&token) = self.visits.get(session_key) {
                self.opened_for.remove(&token);
            }
            return;
        }
        let token = *self.visits.entry(session_key.to_owned()).or_insert_with(|| {
            self.next_token += 1;
            self.next_token
        });
        self.opened_for.insert(token, panel_key.to_owned());
    }

    /// Returns true if closing `panel_key` when `remaining_panels == 0` should also close the side region.
    pub fn should_close_side_on_close(
        &self,
        session_key: &str,
        panel_key: &str,
        remaining_panels: usize,
    ) -> bool {
        if remaining_panels != 0 {
            return false;
        }
        self.visits
            .get(session_key)
            .and_then(|token| self.opened_for.get(token))
            .is_some_and(|owner| owner == panel_key)
    }
}

/// Headless attachment facade mirroring `createExtensionAttachment` & `ExtensionAttachmentProvider`.
#[derive(Clone)]
pub struct ExtensionAttachment {
    apis: HostApis,
    inner: Arc<Mutex<ExtensionAttachmentInner>>,
}

#[derive(Default)]
struct ExtensionAttachmentInner {
    current: Option<MountedSession>,
    screen: Option<SessionScreen>,
    mobile: MobileViewController,
    side_toggle: SideToggleController,
    pending_projects: Vec<(String, String)>,
    preloaded: Vec<String>,
}

impl ExtensionAttachment {
    pub fn new(apis: HostApis) -> Self {
        Self {
            apis,
            inner: Arc::new(Mutex::new(ExtensionAttachmentInner::default())),
        }
    }

    pub fn apis(&self) -> &HostApis {
        &self.apis
    }

    pub fn attach(&self, host: Arc<dyn AttachedHost>) -> OnceCleanup {
        self.apis.attach(host)
    }

    pub fn mount(&self, session: MountedSession) -> OnceCleanup {
        let key = session.key.clone();
        {
            let mut guard = self.inner.lock().unwrap();
            guard.mobile.set_routed(Some(key.clone()));
            guard.current = Some(session);
        }
        let inner = Arc::clone(&self.inner);
        OnceCleanup::new(move || {
            let mut guard = inner.lock().unwrap();
            if guard.current.as_ref().is_some_and(|c| c.key == key) {
                guard.current = None;
                guard.mobile.set_routed(None);
            }
        })
    }

    pub fn current(&self) -> Option<MountedSession> {
        self.inner.lock().unwrap().current.clone()
    }

    pub fn set_screen(&self, screen: SessionScreen) -> OnceCleanup {
        self.inner.lock().unwrap().screen = Some(screen);
        let inner = Arc::clone(&self.inner);
        OnceCleanup::new(move || {
            inner.lock().unwrap().screen = None;
        })
    }

    pub fn screen(&self) -> Option<SessionScreen> {
        let guard = self.inner.lock().unwrap();
        guard.current.as_ref()?;
        guard.screen.clone()
    }

    pub fn mobile_current(&self) -> String {
        let guard = self.inner.lock().unwrap();
        guard
            .mobile
            .current(guard.current.as_ref().map(|s| s.key.as_str()))
            .to_owned()
    }

    pub fn mobile_select(&self, view: impl Into<String>) {
        let mut guard = self.inner.lock().unwrap();
        if let Some(key) = guard.current.as_ref().map(|s| s.key.clone()) {
            guard.mobile.select(&key, view);
        }
    }

    pub fn enqueue_project(&self, server: impl Into<String>, title: impl Into<String>) {
        self.inner
            .lock()
            .unwrap()
            .pending_projects
            .push((server.into(), title.into()));
    }

    pub fn drain_ready_projects(&self, listed_servers: &HashSet<String>) -> Vec<(String, String)> {
        let mut guard = self.inner.lock().unwrap();
        let mut ready = Vec::new();
        let mut remaining = Vec::new();
        for item in std::mem::take(&mut guard.pending_projects) {
            if listed_servers.contains(&item.0) {
                ready.push(item);
            } else {
                remaining.push(item);
            }
        }
        guard.pending_projects = remaining;
        ready
    }

    pub fn preload(&self, session: &MountedSession) {
        self.inner.lock().unwrap().preloaded.push(session.key.clone());
    }

    pub fn side_toggle(&self) -> SideToggleController {
        self.inner.lock().unwrap().side_toggle.clone()
    }
}

pub fn create_extension_attachment(apis: HostApis) -> ExtensionAttachment {
    ExtensionAttachment::new(apis)
}

#[derive(Clone, Default)]
pub struct ExtensionAttachmentProvider {
    value: Option<ExtensionAttachment>,
}

impl ExtensionAttachmentProvider {
    pub fn new(attachment: ExtensionAttachment) -> Self {
        Self {
            value: Some(attachment),
        }
    }
}

/// Reads the attachment from [`ExtensionAttachmentProvider`], failing with
/// `"Extension attachment is unavailable"` when absent (`useExtensionAttachment`).
pub fn use_extension_attachment(
    provider: &ExtensionAttachmentProvider,
) -> Result<ExtensionAttachment> {
    match &provider.value {
        Some(value) => Ok(value.clone()),
        None => bail!("Extension attachment is unavailable"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        extension: ExtensionAbortController,
        signals: Arc<Mutex<Vec<AbortSignal>>>,
        removed: Arc<Mutex<Vec<String>>>,
        context: Arc<dyn ReviewContext>,
    }

    struct FixtureContext {
        extension: ExtensionAbortController,
        signals: Arc<Mutex<Vec<AbortSignal>>>,
        removed: Arc<Mutex<Vec<String>>>,
    }

    impl ReviewContext for FixtureContext {
        fn signal(&self) -> ExtensionAbortSignal {
            self.extension.signal()
        }

        fn add(&self, _registry: ReviewRegistryKind, item: ReviewContribution) -> Cleanup {
            self.signals.lock().unwrap().push(item.signal().clone());
            let id = item.id().to_owned();
            let removed = Arc::clone(&self.removed);
            let active = Arc::new(AtomicBool::new(true));
            Box::new(move || {
                if !active.swap(false, Ordering::SeqCst) {
                    return;
                }
                removed.lock().unwrap().push(id);
            })
        }
    }

    fn fixture() -> Fixture {
        let extension = ExtensionAbortController::new();
        let signals = Arc::new(Mutex::new(Vec::new()));
        let removed = Arc::new(Mutex::new(Vec::new()));
        let context: Arc<dyn ReviewContext> = Arc::new(FixtureContext {
            extension: extension.clone(),
            signals: Arc::clone(&signals),
            removed: Arc::clone(&removed),
        });
        Fixture {
            extension,
            signals,
            removed,
            context,
        }
    }

    #[test]
    fn installation_registers_all_contribution_kinds_and_owner_disposal_removes_and_aborts_them() {
        let state = fixture();
        let dispose = create_root(|dispose| {
            let review = create_review_api("fixture", Arc::clone(&state.context));
            review.lens(ReviewLens {
                id: "lens".to_owned(),
                title: "Lens".to_owned(),
                file: None,
                hunk: None,
            });
            review.annotations(ReviewAnnotationSource {
                id: "annotations".to_owned(),
                title: "Annotations".to_owned(),
                load: Box::new(|_| Box::pin(async { Ok(Vec::new()) })),
            });
            review.action(ReviewAction {
                id: "action".to_owned(),
                title: "Action".to_owned(),
                placement: ReviewActionPlacement::Toolbar,
                icon: None,
                when: None,
                run: Box::new(|_| Box::pin(async { Ok(()) })),
            });
            dispose
        });

        let aborted_before: Vec<bool> = state
            .signals
            .lock()
            .unwrap()
            .iter()
            .map(AbortSignal::is_aborted)
            .collect();
        assert_eq!(aborted_before, vec![false, false, false]);

        dispose.dispose();

        let mut removed = state.removed.lock().unwrap().clone();
        removed.sort();
        assert_eq!(removed, vec!["action", "annotations", "lens"]);

        let aborted_after: Vec<bool> = state
            .signals
            .lock()
            .unwrap()
            .iter()
            .map(AbortSignal::is_aborted)
            .collect();
        assert_eq!(aborted_after, vec![true, true, true]);
    }

    #[test]
    fn an_update_retires_the_previous_revision_before_the_replacement_contributes() {
        let state = fixture();
        let first = create_root(|dispose| {
            create_review_api("fixture", Arc::clone(&state.context)).action(ReviewAction {
                id: "revision-1".to_owned(),
                title: "First".to_owned(),
                placement: ReviewActionPlacement::File,
                icon: None,
                when: None,
                run: Box::new(|_| Box::pin(async { Ok(()) })),
            });
            dispose
        });
        first.dispose();

        let second = create_root(|dispose| {
            create_review_api("fixture", Arc::clone(&state.context)).action(ReviewAction {
                id: "revision-2".to_owned(),
                title: "Second".to_owned(),
                placement: ReviewActionPlacement::File,
                icon: None,
                when: None,
                run: Box::new(|_| Box::pin(async { Ok(()) })),
            });
            dispose
        });

        assert_eq!(*state.removed.lock().unwrap(), vec!["revision-1"]);
        let aborted: Vec<bool> = state
            .signals
            .lock()
            .unwrap()
            .iter()
            .map(AbortSignal::is_aborted)
            .collect();
        assert_eq!(aborted, vec![true, false]);

        second.dispose();
        assert_eq!(
            *state.removed.lock().unwrap(),
            vec!["revision-1", "revision-2"]
        );
    }

    #[test]
    fn extension_disable_or_removal_aborts_registrations_made_outside_a_component_owner() {
        let state = fixture();
        create_review_api("fixture", Arc::clone(&state.context)).lens(ReviewLens {
            id: "detached".to_owned(),
            title: "Detached".to_owned(),
            file: None,
            hunk: None,
        });

        state.extension.abort();

        assert_eq!(*state.removed.lock().unwrap(), vec!["detached"]);
        assert!(state.signals.lock().unwrap()[0].is_aborted());
    }

    struct StubAttached {
        log: Arc<Mutex<Vec<String>>>,
        session: Option<MountedSession>,
        screen: Option<SessionScreen>,
    }

    impl AttachedHost for StubAttached {
        fn layout_ready(&self) -> bool {
            true
        }
        fn open_panel(&self, key: &str, session_key: &str, _options: Option<OpenOptions>) {
            self.log
                .lock()
                .unwrap()
                .push(format!("open:{key}:{session_key}"));
        }
        fn close_panel(&self, key: &str, session_key: &str) {
            self.log
                .lock()
                .unwrap()
                .push(format!("close:{key}:{session_key}"));
        }
        fn toggle_panel(&self, key: &str, session_key: &str) {
            self.log
                .lock()
                .unwrap()
                .push(format!("toggle:{key}:{session_key}"));
        }
        fn toggle_side(&self, session_key: &str) {
            self.log.lock().unwrap().push(format!("side:{session_key}"));
        }
        fn scroll_set(&self, session_key: &str, key: &str, _value: ScrollOffset) {
            self.log
                .lock()
                .unwrap()
                .push(format!("scroll:{session_key}:{key}"));
        }
        fn open_settings(&self, page: Option<&str>) {
            self.log
                .lock()
                .unwrap()
                .push(format!("settings:{}", page.unwrap_or("general")));
        }
        fn open_project(&self, server: &str, title: &str) {
            self.log
                .lock()
                .unwrap()
                .push(format!("project:{server}:{title}"));
        }
        fn open_session(&self, server: &str, session_id: &str) {
            self.log
                .lock()
                .unwrap()
                .push(format!("session:{server}:{session_id}"));
        }
        fn current_session(&self) -> Option<MountedSession> {
            self.session.clone()
        }
        fn current_screen(&self) -> Option<SessionScreen> {
            self.screen.clone()
        }
    }

    #[test]
    fn queues_writes_before_mount_cancels_when_mounted_and_reuses_memory_store() {
        let apis = create_host_apis(false);
        assert!(!apis.layout_ready());
        assert_eq!(apis.layout_state("review:changes", "s1"), PanelState::Closed);
        assert!(apis.layout_sidebar_opened());
        assert_eq!(apis.layout_dock_placement(), DockPlacement::Side);

        let log = Arc::new(Mutex::new(Vec::<String>::new()));
        apis.layout_open("review:changes", "s1", None);
        let log_kept = Arc::clone(&log);
        let _keep = apis.when_mounted(move || {
            log_kept.lock().unwrap().push("mounted-1".to_owned());
        });
        let log_cancelled = Arc::clone(&log);
        let cancel = apis.when_mounted(move || {
            log_cancelled.lock().unwrap().push("cancelled".to_owned());
        });
        cancel.call();
        apis.layout_settings(Some("servers".to_owned()));

        let attached = Arc::new(StubAttached {
            log: Arc::clone(&log),
            session: Some(MountedSession {
                key: "s1".to_owned(),
            }),
            screen: Some(SessionScreen {}),
        });
        let detach = apis.attach(attached);

        assert!(apis.layout_ready());
        assert!(apis.screen_current().is_some());
        assert_eq!(
            *log.lock().unwrap(),
            vec!["open:review:changes:s1", "mounted-1", "settings:servers"]
        );

        let first_mem = apis.memory("ext", "prefs", serde_json::json!({ "count": 1 }));
        *first_mem.lock().unwrap() = serde_json::json!({ "count": 2 });
        let second_mem = apis.memory("ext", "prefs", serde_json::json!({ "count": 99 }));
        assert_eq!(*second_mem.lock().unwrap(), serde_json::json!({ "count": 2 }));

        detach.call();
        assert!(!apis.layout_ready());
        assert!(apis.screen_current().is_none());
    }

    #[test]
    fn tracks_mobile_visits_and_side_toggle_ownership() {
        let mut mobile = MobileViewController::new();
        mobile.set_routed(Some("s1".to_owned()));
        mobile.select("s1", "file:main");
        assert_eq!(mobile.current(Some("s1")), "file:main");

        // Selecting a view for an unrouted session targets the next visit.
        mobile.select("s2", "review:main");
        assert_eq!(mobile.current(Some("s1")), "session");
        mobile.set_routed(Some("s2".to_owned()));
        assert_eq!(mobile.current(Some("s2")), "review:main");
        mobile.set_routed(None);
        assert_eq!(mobile.current(Some("s2")), "session");

        let mut side = SideToggleController::new();
        side.record_toggle_open("s1", "review:changes", false);
        assert!(side.should_close_side_on_close("s1", "review:changes", 0));
        assert!(!side.should_close_side_on_close("s1", "review:changes", 1));
        // Opening another panel while already open hands the region to the user.
        side.record_toggle_open("s1", "file:a", true);
        assert!(!side.should_close_side_on_close("s1", "review:changes", 0));
    }

    #[test]
    fn extension_attachment_provider_errors_when_missing() {
        let empty = ExtensionAttachmentProvider::default();
        assert_eq!(
            use_extension_attachment(&empty)
                .err()
                .expect("missing attachment should error")
                .to_string(),
            "Extension attachment is unavailable"
        );
        let attachment = create_extension_attachment(create_host_apis(false));
        let provider = ExtensionAttachmentProvider::new(attachment);
        assert!(use_extension_attachment(&provider).is_ok());
    }
}
