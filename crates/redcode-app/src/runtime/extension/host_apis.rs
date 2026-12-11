//! 1:1 port of `packages/app/src/runtime/extension/host-apis.tsx` (and `attachment.ts`).
//!
//! Headless Rust state, reactive owner scopes, owned Review contribution API, pre-mount
//! write queuing and full SDK `HostApiFactories` (`HostApis`), and session/layout
//! attachment controllers (`ExtensionAttachment`) (Rule 6: no DOM/JSX).

use crate::gui_extensions::sdk::bridge::Bridge;
use crate::gui_extensions::sdk::context::{
    Appearance, Desktop, FontKind, HostBoolFuture, HostVoidFuture, KeyEventInput, Keybinds,
    Layout, Locale, RemoveStoreOptions, Review as SdkReview, Router, SaveFileInput, Screen,
    ServerRef as ContextServerRef, Servers, SessionRef as ContextSessionRef, Sessions, Storage,
    StorageScope, StoreOptions, System, Workspaces, WritingDirection,
};
use crate::gui_extensions::sdk::core::{
    Build, BuildChannel, BuildPlatform, Cleanup, OnceCleanup, Os, Persisted, StoreDeclaration,
    StoreFrom,
};
use crate::gui_extensions::sdk::registries::{
    PANEL_REGISTRY, Panel, PanelListInput, PanelProps, PanelRegion, PanelTab,
};
use crate::gui_extensions::sdk::solid::PanelSidebar;
use crate::gui_extensions::sdk::{
    AbortSignal, MountedSession, ReviewAnnotationContribution, ReviewAnnotationLoadFn,
    ReviewLensContribution, ReviewLensFileFn, ReviewLensHunkFn, SessionScreen,
};
use crate::runtime::extension::embeds::{
    BridgeLayout, EmbedBridge, EmbedCaptureFuture, Embeds, EmbedsInput, create_embeds,
};
use crate::runtime::extension::host::{
    ExtensionHost, HostApiFactories, HostApiFactoryArgs, WhenMountedFn,
};
use crate::runtime::extension::located::{
    LocatedWrites, ReactiveLocatedSession, create_located_writes,
};
use crate::runtime::extension::stores::{
    DeferredStoreSource, LiveSessionRef, PersistedHandle, PersistedHandleInput, deferred_handle,
    global_store_target, persisted_handle, store_imports, store_name,
};
use crate::runtime::i18n::language::{Direction, LanguageContext};
use crate::runtime::persistence::storage::{
    MemoryKvStorage, Persist, PersistTarget, PersistencePlatformHost, SyncStorage, persisted,
    remove_persisted,
};
use crate::runtime::platform::platform::{
    DesktopOS, PlatformContext, PlatformKind, SaveFilePickerOptions,
};
use crate::runtime::server::scope::{ServerScope, SessionRouteKey, SessionStateKey};
use crate::schema::session::Info as SessionInfo;
use crate::settings::model::terminal_font_family;
use crate::shell::commands::command::format_keybind_parts;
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
// Reactive owner scope (headless equivalent of SolidJS createRoot / getOwner / runWithOwner / onCleanup)
// ---------------------------------------------------------------------------

static NEXT_OWNER_ID: AtomicU64 = AtomicU64::new(1);

struct OwnerCleanups {
    id: u64,
    disposed: bool,
    cleanups: Vec<Cleanup>,
}

impl OwnerCleanups {
    fn new() -> Self {
        Self {
            id: NEXT_OWNER_ID.fetch_add(1, Ordering::SeqCst),
            disposed: false,
            cleanups: Vec::new(),
        }
    }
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

/// Captured handle to an active reactive owner scope (`Owner` returned by `getOwner()`).
#[derive(Clone)]
pub struct OwnerHandle {
    cleanups: Arc<Mutex<OwnerCleanups>>,
}

impl OwnerHandle {
    pub fn id(&self) -> u64 {
        self.cleanups.lock().unwrap().id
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
    let owner = Arc::new(Mutex::new(OwnerCleanups::new()));
    let dispose = OwnerDispose {
        cleanups: Arc::clone(&owner),
    };
    let previous = CURRENT_OWNER.with(|slot| slot.borrow_mut().replace(owner));
    let _guard = OwnerGuard { previous };
    init(dispose)
}

/// Captures the current reactive owner handle (`getOwner()`).
pub fn get_owner() -> Option<OwnerHandle> {
    CURRENT_OWNER.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|cleanups| OwnerHandle {
                cleanups: Arc::clone(cleanups),
            })
    })
}

/// Returns the unique id of the current reactive owner scope, if any.
pub fn current_owner_id() -> Option<u64> {
    CURRENT_OWNER.with(|slot| slot.borrow().as_ref().map(|c| c.lock().unwrap().id))
}

/// Runs `body` under `owner` (or with no owner when `None`), restoring the outer owner on exit
/// (`runWithOwner`).
pub fn run_with_owner<R>(owner: Option<&OwnerHandle>, body: impl FnOnce() -> R) -> R {
    let next = owner.map(|h| Arc::clone(&h.cleanups));
    let previous = CURRENT_OWNER.with(|slot| std::mem::replace(&mut *slot.borrow_mut(), next));
    let _guard = OwnerGuard { previous };
    body()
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
    fn register(
        &self,
        registry: ReviewRegistryKind,
        make: impl FnOnce(String, AbortSignal) -> ReviewContribution,
    ) -> OnceCleanup {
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
            self.context
                .signal()
                .on_abort(move || cleanup_for_lifetime.call());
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

impl SdkReview for ReviewApi {
    fn lens(&self, lens: ReviewLens) -> Cleanup {
        let cleanup = ReviewApi::lens(self, lens);
        Box::new(move || cleanup.call())
    }

    fn annotations(&self, source: ReviewAnnotationSource) -> Cleanup {
        let cleanup = ReviewApi::annotations(self, source);
        Box::new(move || cleanup.call())
    }

    fn action(&self, action: ReviewAction) -> Cleanup {
        let cleanup = ReviewApi::action(self, action);
        Box::new(move || cleanup.call())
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
pub type DialogActiveFn = Arc<dyn Fn() -> bool + Send + Sync>;
pub type ClipboardWriteFn = Arc<dyn Fn(&str) -> HostVoidFuture + Send + Sync>;
pub type DownloadSaveFn = Arc<dyn Fn(SaveFileInput) -> HostBoolFuture + Send + Sync>;

/// Interface mounted once the app interface attaches to [`HostApis`] (`Attached`).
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
    fn sessions(&self) -> Vec<ContextSessionRef> {
        Vec::new()
    }
    fn current_session(&self) -> Option<MountedSession> {
        None
    }
    fn current_screen(&self) -> Option<SessionScreen> {
        None
    }
    fn server_scope(&self, server: &str) -> Result<ServerScope> {
        Ok(ServerScope::make(server))
    }
    fn track_scoped_store(&self, _name: &str) {}
    fn font(&self) -> Option<String> {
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
    fn server(&self, _id: &str) -> Option<ContextServerRef> {
        None
    }
    fn keybind(&self, command: &str) -> Vec<String> {
        let _ = command;
        Vec::new()
    }
    fn matches_keybind(&self, _command: &str, _event: &KeyEventInput) -> bool {
        false
    }
}

/// Environment dependencies injected into [`create_host_apis_with_env`].
pub struct HostApisEnv {
    pub narrow: bool,
    pub platform: PlatformContext,
    pub language: LanguageContext,
    pub persistence: PersistencePlatformHost,
    pub channel: BuildChannel,
    pub dialog_active: DialogActiveFn,
    pub clipboard_fallback: Option<ClipboardWriteFn>,
    pub download_fallback: Option<DownloadSaveFn>,
}

impl Default for HostApisEnv {
    fn default() -> Self {
        Self {
            narrow: false,
            platform: PlatformContext::web(),
            language: LanguageContext::default(),
            persistence: PersistencePlatformHost {
                kind: PlatformKind::Web,
                window_id: None,
                local_storage: Arc::new(MemoryKvStorage::new()),
                draft_remove: None,
            },
            channel: BuildChannel::Local,
            dialog_active: Arc::new(|| false),
            clipboard_fallback: None,
            download_fallback: None,
        }
    }
}

/// Returns `true` when `raw` parses as a valid `file:` URL (`URL.canParse(url) && protocol === "file:"`).
pub fn is_file_url(raw: &str) -> bool {
    url::Url::parse(raw).is_ok_and(|parsed| parsed.scheme() == "file")
}

/// Computes the scoped [`PersistTarget`] for a server/workspace/session store (`target` in `host-apis.tsx`).
pub fn storage_target(
    extension: &str,
    key: &str,
    scope: &StorageScope,
    from: &[StoreFrom],
    connected: &dyn AttachedHost,
) -> Result<PersistTarget> {
    let name = store_name(extension, key);
    let from_opt = if from.is_empty() { None } else { Some(from) };

    match scope {
        StorageScope::Global => Ok(global_store_target(extension, key, from_opt)),
        StorageScope::Session { session } => {
            let Some(ref location) = session.location else {
                bail!("Session storage requires a session location");
            };
            connected.track_scoped_store(&name);
            let server = connected.server_scope(&session.server.id)?;
            let directory = base64_encode(location.directory.as_str());
            let route = SessionRouteKey::from_route(Some(&directory), Some(&session.id))?;
            let session_key = SessionStateKey::from(&server, &route)?;
            let mut target = Persist::server_session(&server, &directory, &session.id, &name);
            target.copy_from = Some(store_imports(from_opt, Some(&session_key)));
            Ok(target)
        }
        StorageScope::Server { server, directory } => {
            let server_scope = connected.server_scope(server)?;
            let copy_from = store_imports(from_opt, None);
            let mut target = match directory {
                None => Persist::server_global(&server_scope, &name),
                Some(dir) => Persist::server_workspace(&server_scope, &base64_encode(dir), &name),
            };
            target.copy_from = Some(copy_from);
            Ok(target)
        }
    }
}

struct BridgeEmbedAdapter {
    bridge: Arc<dyn Bridge>,
}

impl EmbedBridge for BridgeEmbedAdapter {
    fn embed(&self, id: &str, layout: Option<BridgeLayout>) {
        self.bridge.embed(id, layout);
    }

    fn capture(&self, id: &str) -> EmbedCaptureFuture {
        let fut = self.bridge.capture(id);
        Box::pin(async move { fut.await.ok().flatten() })
    }
}

fn desktop_os_to_sdk(os: DesktopOS) -> Os {
    match os {
        DesktopOS::Macos => Os::Macos,
        DesktopOS::Windows => Os::Windows,
        DesktopOS::Linux => Os::Linux,
    }
}

fn direction_to_writing(dir: Direction) -> WritingDirection {
    match dir {
        Direction::Ltr => WritingDirection::Ltr,
        Direction::Rtl => WritingDirection::Rtl,
    }
}

fn writing_to_direction(dir: WritingDirection) -> Direction {
    match dir {
        WritingDirection::Ltr => Direction::Ltr,
        WritingDirection::Rtl => Direction::Rtl,
    }
}

fn platform_kind_to_build(kind: PlatformKind) -> BuildPlatform {
    match kind {
        PlatformKind::Web => BuildPlatform::Web,
        PlatformKind::Desktop => BuildPlatform::Desktop,
    }
}

fn open_sync_persisted_handle(
    target: PersistTarget,
    persistence: &PersistencePlatformHost,
    schema: crate::gui_extensions::sdk::CodecFn,
    initial: Value,
) -> PersistedHandle<Value> {
    let schema_for_norm = Arc::clone(&schema);
    let opened = persisted(target, persistence, move |raw: &str| {
        let parsed: Value = serde_json::from_str(raw).ok()?;
        let decoded = schema_for_norm(parsed).ok()?;
        serde_json::to_string(&decoded).ok()
    });

    match opened {
        Ok((config, sync_storage)) => {
            let loaded_val = sync_storage
                .get_item(&config.key)
                .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
                .and_then(|parsed| schema(parsed).ok())
                .unwrap_or(initial);
            let sync_storage = Arc::new(sync_storage);
            let storage_key = config.key;
            persisted_handle(PersistedHandleInput {
                store: Arc::new(Mutex::new(loaded_val)),
                set: Some(Arc::new(move |val: &Value| {
                    if let Ok(serialized) = serde_json::to_string(val) {
                        sync_storage.set_item(&storage_key, &serialized);
                    }
                })),
                init: None,
            })
        }
        Err(_) => persisted_handle(PersistedHandleInput {
            store: Arc::new(Mutex::new(initial)),
            set: None,
            init: None,
        }),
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
    located: LocatedWrites,
    platform: PlatformContext,
    language: LanguageContext,
    persistence: Arc<PersistencePlatformHost>,
    channel: BuildChannel,
    embeds: Embeds,
    clipboard_fallback: Option<ClipboardWriteFn>,
    download_fallback: Option<DownloadSaveFn>,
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
        Self::with_env(HostApisEnv {
            narrow,
            ..HostApisEnv::default()
        })
    }

    pub fn with_env(env: HostApisEnv) -> Self {
        let embed_bridge = env
            .platform
            .extensions
            .as_ref()
            .map(|bridge| Arc::new(BridgeEmbedAdapter {
                bridge: Arc::clone(bridge),
            }) as Arc<dyn EmbedBridge>);
        let zoom_fn = env
            .platform
            .webview_zoom
            .clone()
            .unwrap_or_else(|| Arc::new(|| 1.0));
        let embeds = create_embeds(EmbedsInput {
            bridge: embed_bridge,
            zoom: zoom_fn,
            dialog: env.dialog_active,
            resolve_color: None,
            snapshot_codec: None,
        });

        Self {
            inner: Arc::new(Mutex::new(HostApisInner {
                narrow: env.narrow,
                attached: None,
                next_attach_id: 1,
                early: Vec::new(),
                removed_listeners: Vec::new(),
                next_listener_id: 1,
                memory: HashMap::new(),
                located: create_located_writes(),
                platform: env.platform,
                language: env.language,
                persistence: Arc::new(env.persistence),
                channel: env.channel,
                embeds,
                clipboard_fallback: env.clipboard_fallback,
                download_fallback: env.download_fallback,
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

    /// Adapts [`Self::when_mounted`] into the [`WhenMountedFn`] callback required by `HostInput`.
    pub fn when_mounted_fn(&self) -> WhenMountedFn {
        let this = self.clone();
        Arc::new(move |run| this.when_mounted(run))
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

    /// Flushes any session-scoped store removals waiting for their session's location.
    pub fn flush_located(&self) -> usize {
        let located = self.inner.lock().unwrap().located.clone();
        located.flush()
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

    /// Opens a durable store under `extension.<extension>.<key>` (`storage.store`).
    pub fn open_persisted_store(
        &self,
        extension: &str,
        key: &str,
        options: StoreOptions,
    ) -> Arc<dyn Persisted<Value> + Send + Sync> {
        let persistence = Arc::clone(&self.inner.lock().unwrap().persistence);
        let scope = options.scope.unwrap_or(StorageScope::Global);

        if matches!(scope, StorageScope::Global) {
            let from = if options.from.is_empty() {
                None
            } else {
                Some(options.from.as_slice())
            };
            let target = global_store_target(extension, key, from);
            return Arc::new(open_sync_persisted_handle(
                target,
                &persistence,
                options.schema,
                options.initial,
            ));
        }

        struct DeferredStoreCache {
            attach_id: u64,
            dir_key: Option<String>,
            handle: PersistedHandle<Value>,
        }

        let inner = Arc::clone(&self.inner);
        let ext = extension.to_owned();
        let key_owned = key.to_owned();
        let from = options.from;
        let schema = options.schema;
        let initial = options.initial;
        let cache: Arc<Mutex<Option<DeferredStoreCache>>> = Arc::new(Mutex::new(None));

        let source: DeferredStoreSource<Value> = Arc::new(move || {
            let (attach_id, connected) = {
                let guard = inner.lock().unwrap();
                let (id, host) = guard.attached.as_ref()?;
                (*id, Arc::clone(host))
            };

            let dir_key = match &scope {
                StorageScope::Session { session } => {
                    let loc = session.location.as_ref()?;
                    Some(loc.directory.as_str().to_owned())
                }
                StorageScope::Server { directory, .. } => directory.clone(),
                StorageScope::Global => None,
            };

            if let Some(cached) = cache.lock().unwrap().as_ref()
                && cached.attach_id == attach_id
                && cached.dir_key == dir_key
            {
                return Some(cached.handle.clone());
            }

            let target = storage_target(&ext, &key_owned, &scope, &from, connected.as_ref()).ok()?;
            let handle =
                open_sync_persisted_handle(target, &persistence, Arc::clone(&schema), initial.clone());
            *cache.lock().unwrap() = Some(DeferredStoreCache {
                attach_id,
                dir_key,
                handle: handle.clone(),
            });
            Some(handle)
        });

        Arc::new(deferred_handle(source))
    }

    /// Removes a persisted store (`storage.remove`).
    /// Session-scoped removals wait until the interface mounts and the session's location is known.
    pub fn remove_store(&self, extension: &str, key: &str, options: Option<RemoveStoreOptions>) {
        let persistence = Arc::clone(&self.inner.lock().unwrap().persistence);
        let scope = options
            .as_ref()
            .and_then(|o| o.scope.clone())
            .unwrap_or(StorageScope::Global);
        let from = options.map(|o| o.from).unwrap_or_default();

        if matches!(scope, StorageScope::Global) {
            let from_opt = if from.is_empty() {
                None
            } else {
                Some(from.as_slice())
            };
            let target = global_store_target(extension, key, from_opt);
            remove_persisted(&target, &persistence);
            return;
        }

        let ext = extension.to_owned();
        let key_owned = key.to_owned();
        let this = self.clone();

        self.write(move |connected| {
            if let StorageScope::Session { ref session } = scope
                && session.location.is_none()
            {
                let located = this.inner.lock().unwrap().located.clone();
                let this_for_hold = this.clone();
                let ext_hold = ext.clone();
                let key_hold = key_owned.clone();
                let scope_hold = scope.clone();
                let from_hold = from.clone();
                let persistence_hold = Arc::clone(&persistence);
                let session_key = session.key.clone();
                let session_reader = ReactiveLocatedSession::new(move || {
                    this_for_hold
                        .sessions_list()
                        .into_iter()
                        .find(|s| s.key == session_key)
                        .and_then(|s| s.location)
                });
                let this_for_run = this.clone();
                located.hold(session_reader, move || {
                    this_for_run.write(move |conn| {
                        let resolved_scope = match &scope_hold {
                            StorageScope::Session { session } => {
                                let mut updated = session.clone();
                                if updated.location.is_none() {
                                    updated.location = conn
                                        .sessions()
                                        .into_iter()
                                        .find(|s| s.key == updated.key)
                                        .and_then(|s| s.location);
                                }
                                StorageScope::Session { session: updated }
                            }
                            other => other.clone(),
                        };
                        if let Ok(target) = storage_target(
                            &ext_hold,
                            &key_hold,
                            &resolved_scope,
                            &from_hold,
                            conn,
                        ) {
                            remove_persisted(&target, &persistence_hold);
                        }
                    });
                });
                return;
            }

            if let Ok(target) = storage_target(&ext, &key_owned, &scope, &from, connected) {
                remove_persisted(&target, &persistence);
            }
        });
    }

    pub fn build_info(&self) -> Build {
        let guard = self.inner.lock().unwrap();
        Build {
            version: guard.platform.version.clone().unwrap_or_default(),
            channel: guard.channel,
            platform: platform_kind_to_build(guard.platform.platform()),
            packaged: guard
                .platform
                .extensions
                .as_ref()
                .is_some_and(|b| b.packaged()),
        }
    }

    pub fn embeds(&self) -> Embeds {
        self.inner.lock().unwrap().embeds.clone()
    }

    pub fn appearance_font(&self) -> String {
        self.inner
            .lock()
            .unwrap()
            .attached
            .as_ref()
            .and_then(|(_, a)| a.font())
            .unwrap_or_else(|| terminal_font_family(None))
    }

    pub fn keybind_keys(&self, bind: &str) -> Vec<String> {
        let language = self.inner.lock().unwrap().language.clone();
        let translate = |key: &str| language.t(key, None);
        format_keybind_parts(bind, Some(&translate))
    }

    pub fn keybind_matches(&self, command: &str, event: &KeyEventInput) -> bool {
        self.inner
            .lock()
            .unwrap()
            .attached
            .as_ref()
            .is_some_and(|(_, a)| a.matches_keybind(command, event))
    }

    pub fn server_get(&self, id: &str) -> Option<ContextServerRef> {
        self.inner
            .lock()
            .unwrap()
            .attached
            .as_ref()
            .and_then(|(_, a)| a.server(id))
    }

    pub fn sessions_list(&self) -> Vec<ContextSessionRef> {
        self.inner
            .lock()
            .unwrap()
            .attached
            .as_ref()
            .map_or_else(Vec::new, |(_, a)| a.sessions())
    }

    pub fn layout_ready(&self) -> bool {
        self.inner
            .lock()
            .unwrap()
            .attached
            .as_ref()
            .is_some_and(|(_, a)| a.layout_ready())
    }

    pub fn layout_open(
        &self,
        key: impl Into<String>,
        session_key: impl Into<String>,
        options: Option<OpenOptions>,
    ) {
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

    /// Builds the full [`HostApiFactories`] table consumed by `host::create_host` (`apis` on `createHostApis`).
    pub fn factories(&self) -> HostApiFactories {
        let apis_for_storage = self.clone();
        let apis_for_system = self.clone();
        let apis_for_desktop = self.clone();
        let apis_for_build = self.clone();
        let apis_for_locale = self.clone();
        let apis_for_appearance = self.clone();
        let apis_for_router = self.clone();
        let apis_for_keybinds = self.clone();
        let apis_for_servers = self.clone();
        let apis_for_workspaces = self.clone();
        let apis_for_sessions = self.clone();
        let apis_for_screen = self.clone();
        let apis_for_layout = self.clone();
        let apis_for_embeds = self.clone();
        let apis_for_global_store = self.clone();
        let apis_for_session_store = self.clone();

        HostApiFactories {
            review: Arc::new(|args: &HostApiFactoryArgs<'_>| {
                let ctx: Arc<dyn ReviewContext> = args.context.clone();
                Arc::new(create_review_api(args.extension, ctx)) as Arc<dyn SdkReview>
            }),
            storage: Arc::new(move |args: &HostApiFactoryArgs<'_>| {
                Arc::new(HostStorageApi {
                    extension: args.extension.to_owned(),
                    owner: args.owner.cloned(),
                    apis: apis_for_storage.clone(),
                }) as Arc<dyn Storage>
            }),
            system: Arc::new(move |_args: &HostApiFactoryArgs<'_>| {
                Arc::new(HostSystemApi {
                    apis: apis_for_system.clone(),
                }) as Arc<dyn System>
            }),
            desktop: Arc::new(move |_args: &HostApiFactoryArgs<'_>| {
                let guard = apis_for_desktop.inner.lock().unwrap();
                if !guard.platform.is_desktop() {
                    return None;
                }
                Some(Arc::new(HostDesktopApi {
                    platform: guard.platform.clone(),
                }) as Arc<dyn Desktop>)
            }),
            build: Arc::new(move |_args: &HostApiFactoryArgs<'_>| apis_for_build.build_info()),
            locale: Arc::new(move |_args: &HostApiFactoryArgs<'_>| {
                let language = apis_for_locale.inner.lock().unwrap().language.clone();
                Arc::new(HostLocaleApi { language }) as Arc<dyn Locale>
            }),
            appearance: Arc::new(move |_args: &HostApiFactoryArgs<'_>| {
                Arc::new(HostAppearanceApi {
                    apis: apis_for_appearance.clone(),
                }) as Arc<dyn Appearance>
            }),
            router: Arc::new(move |_args: &HostApiFactoryArgs<'_>| {
                Arc::new(HostRouterApi {
                    apis: apis_for_router.clone(),
                }) as Arc<dyn Router>
            }),
            keybinds: Arc::new(move |_args: &HostApiFactoryArgs<'_>| {
                Arc::new(HostKeybindsApi {
                    apis: apis_for_keybinds.clone(),
                }) as Arc<dyn Keybinds>
            }),
            servers: Arc::new(move |_args: &HostApiFactoryArgs<'_>| {
                Arc::new(HostServersApi {
                    apis: apis_for_servers.clone(),
                }) as Arc<dyn Servers>
            }),
            workspaces: Arc::new(move |args: &HostApiFactoryArgs<'_>| {
                Arc::new(HostWorkspacesApi {
                    apis: apis_for_workspaces.clone(),
                    register: Arc::clone(&args.register),
                }) as Arc<dyn Workspaces>
            }),
            sessions: Arc::new(move |_args: &HostApiFactoryArgs<'_>| {
                Arc::new(HostSessionsApi {
                    apis: apis_for_sessions.clone(),
                }) as Arc<dyn Sessions>
            }),
            screen: Arc::new(move |_args: &HostApiFactoryArgs<'_>| {
                Arc::new(HostScreenApi {
                    apis: apis_for_screen.clone(),
                }) as Arc<dyn Screen>
            }),
            layout: Arc::new(move |args: &HostApiFactoryArgs<'_>| {
                Arc::new(HostLayoutApi {
                    extension: args.extension.to_owned(),
                    apis: apis_for_layout.clone(),
                }) as Arc<dyn Layout>
            }),
            embeds: Arc::new(move |_args: &HostApiFactoryArgs<'_>| apis_for_embeds.embeds()),
            open_global_store: Some(Arc::new(
                move |extension: &str, key: &str, decl: &StoreDeclaration| {
                    let persistence = Arc::clone(&apis_for_global_store.inner.lock().unwrap().persistence);
                    let from_opt = if decl.from.is_empty() {
                        None
                    } else {
                        Some(decl.from.as_slice())
                    };
                    let target = global_store_target(extension, key, from_opt);
                    open_sync_persisted_handle(
                        target,
                        &persistence,
                        Arc::clone(&decl.schema),
                        decl.initial.clone(),
                    )
                },
            )),
            open_session_store: Some(Arc::new(
                move |extension: &str, key: &str, decl: &StoreDeclaration, session: &LiveSessionRef| {
                    let (persistence, connected) = {
                        let guard = apis_for_session_store.inner.lock().unwrap();
                        (
                            Arc::clone(&guard.persistence),
                            guard.attached.as_ref().map(|(_, a)| Arc::clone(a)),
                        )
                    };
                    let snap = session.snapshot();
                    let scope = StorageScope::Session {
                        session: ContextSessionRef {
                            key: snap.key,
                            id: snap.id,
                            tab: snap.tab,
                            server: ContextServerRef {
                                id: snap.server_id,
                                ..Default::default()
                            },
                            pending: snap.pending,
                            location: snap.location,
                        },
                    };
                    let target = connected
                        .as_deref()
                        .and_then(|conn| storage_target(extension, key, &scope, &decl.from, conn).ok());
                    match target {
                        Some(target) => open_sync_persisted_handle(
                            target,
                            &persistence,
                            Arc::clone(&decl.schema),
                            decl.initial.clone(),
                        ),
                        None => persisted_handle(PersistedHandleInput {
                            store: Arc::new(Mutex::new(decl.initial.clone())),
                            set: None,
                            init: None,
                        }),
                    }
                },
            )),
        }
    }
}

// ---------------------------------------------------------------------------
// Per-API SDK trait adapters produced by HostApis::factories()
// ---------------------------------------------------------------------------

struct HostStorageApi {
    extension: String,
    owner: Option<OwnerHandle>,
    apis: HostApis,
}

impl Storage for HostStorageApi {
    fn store(&self, key: &str, options: StoreOptions) -> Arc<dyn Persisted<Value> + Send + Sync> {
        let active_owner = get_owner().or_else(|| self.owner.clone());
        run_with_owner(active_owner.as_ref(), || {
            self.apis.open_persisted_store(&self.extension, key, options)
        })
    }

    fn memory(&self, key: &str, initial: Value) -> Arc<Mutex<Value>> {
        self.apis.memory(&self.extension, key, initial)
    }

    fn remove(&self, key: &str, options: Option<RemoveStoreOptions>) {
        self.apis.remove_store(&self.extension, key, options);
    }
}

struct HostSystemApi {
    apis: HostApis,
}

impl System for HostSystemApi {
    fn copy(&self, text: &str) -> HostVoidFuture {
        let (write_cb, fallback) = {
            let guard = self.apis.inner.lock().unwrap();
            (
                guard.platform.write_clipboard_text.clone(),
                guard.clipboard_fallback.clone(),
            )
        };
        if let Some(write) = write_cb {
            let fut = write(text);
            return Box::pin(async move {
                fut.await;
                Ok(())
            });
        }
        if let Some(fb) = fallback {
            return fb(text);
        }
        Box::pin(async { Ok(()) })
    }

    fn save(&self, file: SaveFileInput) -> HostBoolFuture {
        let (save_cb, fallback) = {
            let guard = self.apis.inner.lock().unwrap();
            (
                guard.platform.save_file.clone(),
                guard.download_fallback.clone(),
            )
        };
        if let Some(save) = save_cb {
            let fut = save(
                SaveFilePickerOptions {
                    title: None,
                    default_path: Some(file.name),
                },
                file.content,
            );
            return Box::pin(async move { Ok(fut.await) });
        }
        if let Some(fb) = fallback {
            return fb(file);
        }
        Box::pin(async { Ok(true) })
    }

    fn open_external(&self, url: &str) {
        let (open_local, open_ext) = {
            let guard = self.apis.inner.lock().unwrap();
            (
                guard.platform.open_local_file.clone(),
                Arc::clone(&guard.platform.open_external),
            )
        };
        if let Some(local) = open_local
            && is_file_url(url)
        {
            local(url);
            return;
        }
        open_ext(url);
    }
}

struct HostDesktopApi {
    platform: PlatformContext,
}

impl Desktop for HostDesktopApi {
    fn os(&self) -> Os {
        desktop_os_to_sdk(self.platform.os().unwrap_or(DesktopOS::Linux))
    }

    fn window(&self) -> &str {
        self.platform.window_id().unwrap_or("")
    }

    fn zoom(&self) -> f64 {
        self.platform.webview_zoom.as_ref().map_or(1.0, |z| z())
    }

    fn launch(&self, path: &str, app: Option<&str>) -> HostVoidFuture {
        let Some(ref open_path) = self.platform.open_path else {
            return Box::pin(async { Ok(()) });
        };
        let fut = open_path(path, app);
        Box::pin(async move {
            fut.await;
            Ok(())
        })
    }

    fn force_focus(&self, enabled: bool) -> HostVoidFuture {
        let Some(ref force) = self.platform.set_force_focus else {
            return Box::pin(async { Ok(()) });
        };
        let fut = force(enabled);
        Box::pin(async move {
            fut.await;
            Ok(())
        })
    }

    fn reveal(&self, path: &str) -> HostBoolFuture {
        let Some(ref reveal_path) = self.platform.reveal_path else {
            return Box::pin(async { Ok(false) });
        };
        let fut = reveal_path(path);
        Box::pin(async move { Ok(fut.await) })
    }

    fn installed(&self, app: &str) -> HostBoolFuture {
        let Some(ref check) = self.platform.check_app_exists else {
            return Box::pin(async { Ok(false) });
        };
        let fut = check(app);
        Box::pin(async move { Ok(fut.await) })
    }
}

struct HostLocaleApi {
    language: LanguageContext,
}

impl Locale for HostLocaleApi {
    fn locale(&self) -> String {
        self.language.intl().to_owned()
    }

    fn direction(&self) -> WritingDirection {
        direction_to_writing(self.language.direction())
    }

    fn set_direction(&self, direction: WritingDirection) {
        self.language.set_direction(writing_to_direction(direction));
    }
}

struct HostAppearanceApi {
    apis: HostApis,
}

impl Appearance for HostAppearanceApi {
    fn font(&self, _kind: FontKind) -> String {
        self.apis.appearance_font()
    }
}

struct HostRouterApi {
    apis: HostApis,
}

impl Router for HostRouterApi {
    fn routing(&self) -> bool {
        self.apis.router_routing()
    }

    fn path(&self) -> String {
        self.apis.router_path()
    }
}

struct HostKeybindsApi {
    apis: HostApis,
}

impl Keybinds for HostKeybindsApi {
    fn keybind(&self, command: &str) -> Vec<String> {
        self.apis.keybind(command)
    }

    fn keys(&self, bind: &str) -> Vec<String> {
        self.apis.keybind_keys(bind)
    }

    fn matches(&self, command: &str, event: &KeyEventInput) -> bool {
        self.apis.keybind_matches(command, event)
    }
}

struct HostServersApi {
    apis: HostApis,
}

impl Servers for HostServersApi {
    fn list(&self) -> Vec<String> {
        self.apis.servers_list()
    }

    fn get(&self, id: &str) -> Option<ContextServerRef> {
        self.apis.server_get(id)
    }
}

struct HostWorkspacesApi {
    apis: HostApis,
    register: crate::runtime::extension::host::RegisterCleanupFn,
}

impl Workspaces for HostWorkspacesApi {
    fn on_remove(&self, handler: WorkspaceRemovedHandler) -> Cleanup {
        let unsubscribe = self.apis.on_workspace_removed(handler);
        (self.register)(Box::new(move || unsubscribe.call()))
    }
}

struct HostSessionsApi {
    apis: HostApis,
}

impl Sessions for HostSessionsApi {
    fn list(&self) -> Vec<ContextSessionRef> {
        self.apis.sessions_list()
    }

    fn current(&self) -> Option<MountedSession> {
        self.apis.sessions_current()
    }

    fn open(&self, server: &str, session: &SessionInfo) {
        self.apis.sessions_open(server, session.id.as_str());
    }
}

struct HostScreenApi {
    apis: HostApis,
}

impl Screen for HostScreenApi {
    fn current(&self) -> Option<SessionScreen> {
        self.apis.screen_current()
    }
}

struct HostLayoutApi {
    extension: String,
    apis: HostApis,
}

impl Layout for HostLayoutApi {
    fn narrow(&self) -> bool {
        self.apis.narrow()
    }

    fn ready(&self) -> bool {
        self.apis.layout_ready()
    }

    fn open(&self, key: &str, session: &ContextSessionRef, options: Option<OpenOptions>) {
        self.apis.layout_open(key, &session.key, options);
    }

    fn close(&self, key: &str, session: &ContextSessionRef) {
        self.apis.layout_close(key, &session.key);
    }

    fn toggle(&self, key: &str, session: &ContextSessionRef) {
        self.apis.layout_toggle(key, &session.key);
    }

    fn state(&self, key: &str, session: &ContextSessionRef) -> PanelState {
        self.apis.layout_state(key, &session.key)
    }

    fn stored(&self, session: &ContextSessionRef) -> Vec<String> {
        self.apis.layout_stored(&self.extension, &session.key)
    }

    fn side_opened(&self, session: &ContextSessionRef) -> bool {
        self.apis.layout_side_opened(&session.key)
    }

    fn side_toggle(&self, session: &ContextSessionRef) {
        self.apis.layout_side_toggle(&session.key);
    }

    fn sidebar_opened(&self) -> bool {
        self.apis.layout_sidebar_opened()
    }

    fn dock_opened(&self, session: &ContextSessionRef) -> bool {
        self.apis.layout_dock_opened(&session.key)
    }

    fn dock_placement(&self) -> DockPlacement {
        self.apis.layout_dock_placement()
    }

    fn scroll_get(&self, session: &ContextSessionRef, key: &str) -> Option<ScrollOffset> {
        self.apis.layout_scroll_get(&session.key, key)
    }

    fn scroll_set(&self, session: &ContextSessionRef, key: &str, value: ScrollOffset) {
        self.apis.layout_scroll_set(&session.key, key, value);
    }

    fn settings(&self, page: Option<&str>) {
        self.apis.layout_settings(page.map(str::to_owned));
    }

    fn project(&self, server: &str, title: &str) {
        self.apis.layout_project(server, title);
    }
}

pub fn create_host_apis(narrow: bool) -> HostApis {
    HostApis::new(narrow)
}

pub fn create_host_apis_with_env(env: HostApisEnv) -> HostApis {
    HostApis::with_env(env)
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

/// Tracks each session's layout state key across temporary unknown-location gaps and copies
/// a moved session's panel strip to its new key once layout storage is ready (lines 563-597).
#[derive(Clone, Debug, Default)]
pub struct SessionKeyTracker {
    state_keys: HashMap<String, String>,
    last_keys: HashMap<String, String>,
}

impl SessionKeyTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Synchronizes `state_keys` and `last_keys` from the current session list and invokes
    /// `on_copy(from, to)` for every moved session when `layout_ready` is true.
    pub fn sync<F, S>(
        &mut self,
        sessions: &[ContextSessionRef],
        scope_of: S,
        layout_ready: bool,
        mut on_copy: F,
    ) where
        S: Fn(&str) -> ServerScope,
        F: FnMut(&str, &str),
    {
        let mut next = HashMap::with_capacity(sessions.len());
        for session in sessions {
            let computed = session.location.as_ref().and_then(|loc| {
                session_state_key(&scope_of(&session.server.id), loc.directory.as_str(), &session.id)
                    .ok()
                    .map(|k| k.as_str().to_owned())
            });
            let resolved = computed.or_else(|| self.state_keys.get(&session.key).cloned());
            if let Some(value) = resolved {
                next.insert(session.key.clone(), value);
            }
        }
        self.state_keys = next;

        self.last_keys.retain(|key, _| self.state_keys.contains_key(key));
        for (key, to) in &self.state_keys {
            self.last_keys.entry(key.clone()).or_insert_with(|| to.clone());
        }

        if !layout_ready {
            return;
        }
        for (key, to) in &self.state_keys {
            if let Some(from) = self.last_keys.get(key).cloned()
                && from != *to
            {
                on_copy(&from, to);
                self.last_keys.insert(key.clone(), to.clone());
            }
        }
    }

    pub fn key_of(&self, session_key: &str) -> Option<&str> {
        self.state_keys.get(session_key).map(String::as_str)
    }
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

    /// Records that a panel was toggled open.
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

    /// Clears a single session's side-region visit token and toggle ownership.
    pub fn clear_session(&mut self, session_key: &str) {
        if let Some(token) = self.visits.remove(session_key) {
            self.opened_for.remove(&token);
        }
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

/// One tab entry exposed by a mounted side [`AttachmentRegion`] (`RegionEntry` in `panels.tsx`).
#[derive(Clone)]
pub struct AttachmentRegionEntry {
    pub key: String,
    pub extension: String,
    pub tab: PanelTab,
}

/// Headless side-region surface mounted by the session screen (`Region` in `host-apis.tsx`).
pub trait AttachmentRegion: Send + Sync {
    fn entries(&self) -> Vec<AttachmentRegionEntry>;
    fn showing(&self, key: &str) -> bool;
    fn active(&self) -> Option<String>;
    fn selected(&self) -> Option<AttachmentRegionEntry>;
}

/// Snapshot of a session's stored side panel strip (`layout.panel.state(value)`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AttachmentPanelStrip {
    pub all: Vec<String>,
    pub active: Option<String>,
}

/// Layout/tab storage backend consumed by [`ExtensionAttachment`] panel operations
/// (`open`, `close`, `toggle`, `state`, `setScroll`).
pub trait AttachmentPanelBackend: Send + Sync {
    fn state_key(&self, session: &ContextSessionRef) -> Option<String>;
    fn strip(&self, state_key: &str) -> AttachmentPanelStrip;
    fn append(&self, state_key: &str, key: &str);
    fn focus(&self, state_key: &str, key: &str);
    fn preview(&self, state_key: &str, key: &str, transient: &HashSet<String>);
    fn open(&self, state_key: &str, key: &str, transient: &HashSet<String>, first: bool);
    fn close(&self, state_key: &str, key: &str);
    fn side_opened(&self, session: &ContextSessionRef) -> bool;
    fn set_side(&self, session: &ContextSessionRef, opened: bool);
    fn dock_opened(&self, session: &ContextSessionRef) -> bool;
    fn set_dock(&self, session: &ContextSessionRef, opened: bool);
    fn set_scroll(&self, state_key: &str, key: &str, value: ScrollOffset);
}

/// Headless attachment facade mirroring `createExtensionAttachment` & `ExtensionAttachmentProvider`.
#[derive(Clone)]
pub struct ExtensionAttachment {
    apis: HostApis,
    inner: Arc<Mutex<ExtensionAttachmentInner>>,
}

struct ExtensionAttachmentInner {
    host: Option<ExtensionHost>,
    current: Option<MountedSession>,
    screen: Option<SessionScreen>,
    region: Option<(u64, Arc<dyn AttachmentRegion>)>,
    sidebar: Option<(u64, Arc<dyn PanelSidebar>)>,
    next_slot_id: u64,
    mobile: MobileViewController,
    side_toggle: SideToggleController,
    located: LocatedWrites,
    pending_projects: Vec<(String, String)>,
    preloaded: Vec<String>,
}

impl Default for ExtensionAttachmentInner {
    fn default() -> Self {
        Self {
            host: None,
            current: None,
            screen: None,
            region: None,
            sidebar: None,
            next_slot_id: 1,
            mobile: MobileViewController::default(),
            side_toggle: SideToggleController::default(),
            located: create_located_writes(),
            pending_projects: Vec::new(),
            preloaded: Vec::new(),
        }
    }
}

impl ExtensionAttachment {
    pub fn new(apis: HostApis) -> Self {
        Self {
            apis,
            inner: Arc::new(Mutex::new(ExtensionAttachmentInner::default())),
        }
    }

    pub fn with_host(apis: HostApis, host: ExtensionHost) -> Self {
        let attachment = Self::new(apis);
        attachment.bind_host(host);
        attachment
    }

    pub fn bind_host(&self, host: ExtensionHost) {
        self.inner.lock().unwrap().host = Some(host);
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

    /// Registers the routed session's side region (`region(value)` in `host-apis.tsx`).
    pub fn set_region(&self, region: Arc<dyn AttachmentRegion>) -> OnceCleanup {
        let id = {
            let mut guard = self.inner.lock().unwrap();
            let id = guard.next_slot_id;
            guard.next_slot_id += 1;
            guard.region = Some((id, region));
            id
        };
        let inner = Arc::clone(&self.inner);
        OnceCleanup::new(move || {
            let mut guard = inner.lock().unwrap();
            if guard.region.as_ref().is_some_and(|(cur, _)| *cur == id) {
                guard.region = None;
            }
        })
    }

    /// Registers the session screen's shared inner sidebar preference (`sidebar(value)`).
    pub fn set_sidebar(&self, sidebar: Arc<dyn PanelSidebar>) -> OnceCleanup {
        let id = {
            let mut guard = self.inner.lock().unwrap();
            let id = guard.next_slot_id;
            guard.next_slot_id += 1;
            guard.sidebar = Some((id, sidebar));
            id
        };
        let inner = Arc::clone(&self.inner);
        OnceCleanup::new(move || {
            let mut guard = inner.lock().unwrap();
            if guard.sidebar.as_ref().is_some_and(|(cur, _)| *cur == id) {
                guard.sidebar = None;
            }
        })
    }

    /// Shared inner sidebar preference; defaults to `true` until a screen mounts one.
    pub fn sidebar_opened(&self) -> bool {
        self.inner
            .lock()
            .unwrap()
            .sidebar
            .as_ref()
            .is_none_or(|(_, sidebar)| sidebar.opened())
    }

    /// Workspace files shown in the routed session's side tabs, deduplicated in strip order (`files.opened`).
    pub fn files_opened(&self) -> Vec<String> {
        let region = self
            .inner
            .lock()
            .unwrap()
            .region
            .as_ref()
            .map(|(_, r)| Arc::clone(r));
        let Some(region) = region else {
            return Vec::new();
        };
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for entry in region.entries() {
            if let Some(file) = entry.tab.file
                && seen.insert(file.clone())
            {
                out.push(file);
            }
        }
        out
    }

    /// Selected workspace file in the routed session's side region (`files.active`).
    pub fn files_active(&self) -> Option<String> {
        let region = self
            .inner
            .lock()
            .unwrap()
            .region
            .as_ref()
            .map(|(_, r)| Arc::clone(r))?;
        region.selected().and_then(|entry| entry.tab.file)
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
        let host = {
            let mut guard = self.inner.lock().unwrap();
            guard.preloaded.push(session.key.clone());
            guard.host.clone()
        };
        if let Some(host) = host {
            host.preload_mounted(session);
        }
    }

    pub fn side_toggle(&self) -> SideToggleController {
        self.inner.lock().unwrap().side_toggle.clone()
    }

    /// Finds the panel provider for `${extension}:${tab_id}`, preferring `PanelRegion::Side`
    /// (`provider(key)` in `host-apis.tsx`).
    pub fn panel_provider(&self, key: &str) -> Option<(String, Panel)> {
        let host = self.inner.lock().unwrap().host.clone()?;
        let extension = key.split(':').next()?;
        let matches: Vec<_> = host
            .items(&PANEL_REGISTRY)
            .into_iter()
            .filter(|item| item.extension == extension)
            .collect();
        let picked = matches
            .iter()
            .find(|item| item.value.region == PanelRegion::Side)
            .or_else(|| matches.first())?;
        Some((picked.extension.clone(), picked.value.clone()))
    }

    fn listed_side_tabs(
        &self,
        session: &ContextSessionRef,
        state_key: &str,
        adding: Option<&str>,
        backend: &dyn AttachmentPanelBackend,
    ) -> Vec<(String, PanelTab)> {
        let (host, view, screen) = {
            let guard = self.inner.lock().unwrap();
            let view = guard
                .current
                .as_ref()
                .filter(|c| c.key == session.key)
                .cloned();
            (guard.host.clone(), view, guard.screen.clone())
        };
        let (Some(host), Some(view), Some(screen)) = (host, view, screen) else {
            return Vec::new();
        };

        let mut stored = backend.strip(state_key).all;
        if let Some(key) = adding
            && !stored.iter().any(|existing| existing == key)
        {
            stored.push(key.to_owned());
        }

        let mut out = Vec::new();
        for item in host.items(&PANEL_REGISTRY) {
            if item.value.region != PanelRegion::Side {
                continue;
            }
            let prefix = format!("{}:", item.extension);
            let open: Vec<String> = stored
                .iter()
                .filter_map(|k| k.strip_prefix(&prefix).map(str::to_owned))
                .collect();
            let tabs = (item.value.list)(&PanelListInput {
                session: &view,
                screen: &screen,
                open: &open,
            });
            for tab in tabs {
                let full_key = format!("{prefix}{}", tab.id);
                out.push((full_key, tab));
            }
        }
        out
    }

    /// Opens a panel tab using the exact `host-apis.tsx` placement, narrow-screen, pinned,
    /// transient, and located-write rules (lines 688-730).
    pub fn open_panel_with(
        &self,
        key: &str,
        session: ContextSessionRef,
        options: Option<OpenOptions>,
        backend: Arc<dyn AttachmentPanelBackend>,
    ) {
        let item = self.panel_provider(key);
        if item.as_ref().is_some_and(|(_, p)| p.region == PanelRegion::Dock) {
            backend.set_dock(&session, true);
            return;
        }

        let Some(state_key) = backend.state_key(&session) else {
            let located = self.inner.lock().unwrap().located.clone();
            let this = self.clone();
            let key_owned = key.to_owned();
            let session_clone = session.clone();
            located.hold(session, move || {
                this.open_panel_with(&key_owned, session_clone, options, backend);
            });
            return;
        };

        let placement = options.and_then(|o| o.tab).unwrap_or(OpenTabPlacement::Open);
        if placement == OpenTabPlacement::Append {
            backend.append(&state_key, key);
            return;
        }
        if placement == OpenTabPlacement::Select {
            backend.set_side(&session, true);
            backend.append(&state_key, key);
            backend.focus(&state_key, key);
            return;
        }

        let known = self.listed_side_tabs(&session, &state_key, Some(key), backend.as_ref());
        let transient: HashSet<String> = known
            .iter()
            .filter_map(|(k, tab)| tab.transient.then_some(k.clone()))
            .collect();
        let first = known.iter().any(|(k, tab)| k == key && tab.first);
        let narrow = self.apis.narrow();
        let background = options.and_then(|o| o.background).unwrap_or(false);

        if narrow && !background {
            backend.set_dock(&session, false);
            if let Some((ext, panel)) = &item
                && panel.mobile.is_some()
            {
                let view_key = format!("{ext}:{}", panel.id);
                self.inner
                    .lock()
                    .unwrap()
                    .mobile
                    .select(&session.key, view_key);
            }
            let is_mounted = self
                .inner
                .lock()
                .unwrap()
                .current
                .as_ref()
                .is_some_and(|c| c.key == session.key);
            if is_mounted && !known.iter().any(|(k, tab)| k == key && !tab.transient) {
                return;
            }
        }

        if !narrow || background {
            backend.set_side(&session, true);
        }

        if known.iter().any(|(k, tab)| k == key && tab.pinned) {
            backend.focus(&state_key, key);
            return;
        }

        if placement == OpenTabPlacement::Preview {
            backend.preview(&state_key, key, &transient);
            return;
        }
        backend.open(&state_key, key, &transient, first);
    }

    /// Closes a panel tab and invokes `panel.close` when mounted (lines 732-745).
    pub fn close_panel_with(
        &self,
        key: &str,
        session: ContextSessionRef,
        backend: Arc<dyn AttachmentPanelBackend>,
    ) {
        let item = self.panel_provider(key);
        if item.as_ref().is_some_and(|(_, p)| p.region == PanelRegion::Dock) {
            backend.set_dock(&session, false);
            return;
        }

        let Some(state_key) = backend.state_key(&session) else {
            let located = self.inner.lock().unwrap().located.clone();
            let this = self.clone();
            let key_owned = key.to_owned();
            let session_clone = session.clone();
            located.hold(session, move || {
                this.close_panel_with(&key_owned, session_clone, backend);
            });
            return;
        };

        let tab = self
            .listed_side_tabs(&session, &state_key, None, backend.as_ref())
            .into_iter()
            .find(|(k, _)| k == key)
            .map(|(_, tab)| tab);
        backend.close(&state_key, key);

        let (view, screen) = {
            let guard = self.inner.lock().unwrap();
            let view = guard
                .current
                .as_ref()
                .filter(|c| c.key == session.key)
                .cloned();
            (view, guard.screen.clone())
        };
        if let (Some(view), Some(tab), Some(screen), Some((_, panel))) = (view, tab, screen, item)
            && let Some(close_fn) = panel.close
        {
            close_fn(&PanelProps {
                tab,
                session: view,
                screen,
            });
        }
    }

    /// Computes where a panel key stands (`state(key, session)` in lines 758-771).
    pub fn panel_state_with(
        &self,
        key: &str,
        session: &ContextSessionRef,
        backend: &dyn AttachmentPanelBackend,
    ) -> PanelState {
        if self
            .panel_provider(key)
            .is_some_and(|(_, p)| p.region == PanelRegion::Dock)
        {
            return if backend.dock_opened(session) {
                PanelState::Visible
            } else {
                PanelState::Closed
            };
        }
        let Some(state_key) = backend.state_key(session) else {
            return PanelState::Closed;
        };
        let panel = backend.strip(&state_key);
        let (is_mounted, shown) = {
            let guard = self.inner.lock().unwrap();
            let mounted = guard
                .current
                .as_ref()
                .is_some_and(|c| c.key == session.key);
            let region = guard.region.as_ref().map(|(_, r)| Arc::clone(r));
            (mounted, region)
        };
        let active = match (is_mounted, shown) {
            (true, Some(region)) => region.showing(key) || region.active().as_deref() == Some(key),
            _ => panel.active.as_deref() == Some(key),
        };
        if !active {
            return if panel.all.iter().any(|k| k == key) {
                PanelState::Open
            } else {
                PanelState::Closed
            };
        }
        if backend.side_opened(session) {
            PanelState::Visible
        } else {
            PanelState::Active
        }
    }

    /// Toggles a panel tab, tracking side-region toggle ownership (lines 805-830).
    pub fn toggle_panel_with(
        &self,
        key: &str,
        session: ContextSessionRef,
        backend: Arc<dyn AttachmentPanelBackend>,
    ) {
        if self
            .panel_provider(key)
            .is_some_and(|(_, p)| p.region == PanelRegion::Dock)
        {
            let opened = backend.dock_opened(&session);
            backend.set_dock(&session, !opened);
            return;
        }
        let Some(state_key) = backend.state_key(&session) else {
            let located = self.inner.lock().unwrap().located.clone();
            let this = self.clone();
            let key_owned = key.to_owned();
            let session_clone = session.clone();
            located.hold(session, move || {
                this.toggle_panel_with(&key_owned, session_clone, backend);
            });
            return;
        };

        let was_side_open = backend.side_opened(&session);
        if self.panel_state_with(key, &session, backend.as_ref()) == PanelState::Visible {
            self.close_panel_with(key, session.clone(), Arc::clone(&backend));
            let remaining = backend.strip(&state_key).all.len();
            let should_close = {
                let guard = self.inner.lock().unwrap();
                guard
                    .side_toggle
                    .should_close_side_on_close(&session.key, key, remaining)
            };
            if should_close {
                backend.set_side(&session, false);
                self.inner
                    .lock()
                    .unwrap()
                    .side_toggle
                    .clear_session(&session.key);
            }
            return;
        }

        self.open_panel_with(key, session.clone(), None, Arc::clone(&backend));
        let now_side_open = backend.side_opened(&session);
        if now_side_open {
            self.inner
                .lock()
                .unwrap()
                .side_toggle
                .record_toggle_open(&session.key, key, was_side_open);
        }
    }

    /// Stores a scroll offset for `session`, holding the write while `session`'s location is unknown.
    pub fn set_scroll_with(
        &self,
        session: ContextSessionRef,
        key: &str,
        next: ScrollOffset,
        backend: Arc<dyn AttachmentPanelBackend>,
    ) {
        let Some(state_key) = backend.state_key(&session) else {
            let located = self.inner.lock().unwrap().located.clone();
            let this = self.clone();
            let key_owned = key.to_owned();
            let session_clone = session.clone();
            located.hold(session, move || {
                this.set_scroll_with(session_clone, &key_owned, next, backend);
            });
            return;
        };
        backend.set_scroll(&state_key, key, next);
    }

    /// Flushes panel/scroll writes waiting on a session's location.
    pub fn flush_located(&self) -> usize {
        let located = self.inner.lock().unwrap().located.clone();
        located.flush()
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
    use crate::gui_extensions::sdk::context::Context;
    use crate::gui_extensions::sdk::core::Definition;
    use crate::gui_extensions::sdk::registries::{MobileView, MobileViewKind};
    use crate::runtime::extension::host::{
        HeadlessDialogStack, HostDefinition, HostInput, create_host,
    };
    use crate::runtime::platform::platform::PickerPaths;
    use crate::schema::location::Ref as LocationRef;
    use crate::schema::schema::AbsolutePath;
    use serde_json::json;
    use std::sync::atomic::AtomicUsize;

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
        fn server_scope(&self, server: &str) -> Result<ServerScope> {
            if server == "sidecar" {
                Ok(ServerScope::local())
            } else {
                Ok(ServerScope::make(server))
            }
        }
        fn track_scoped_store(&self, name: &str) {
            self.log.lock().unwrap().push(format!("scoped:{name}"));
        }
        fn font(&self) -> Option<String> {
            Some("CustomMono, monospace".to_owned())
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

    #[test]
    fn owner_handle_and_run_with_owner_restore_outer_owner_and_run_cleanups() {
        let cleaned = Arc::new(AtomicUsize::new(0));
        let cleaned_cb = Arc::clone(&cleaned);
        let (handle, dispose) = create_root(|dispose| (get_owner().unwrap(), dispose));

        assert!(current_owner_id().is_none());
        let id = handle.id();
        run_with_owner(Some(&handle), || {
            assert_eq!(current_owner_id(), Some(id));
            assert!(on_cleanup(move || {
                cleaned_cb.fetch_add(1, Ordering::SeqCst);
            }));
        });
        assert!(current_owner_id().is_none());
        assert_eq!(cleaned.load(Ordering::SeqCst), 0);

        dispose.dispose();
        assert_eq!(cleaned.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn host_apis_factories_wire_system_desktop_build_locale_appearance_storage_and_workspaces() {
        let local_opened = Arc::new(Mutex::new(Vec::<String>::new()));
        let ext_opened = Arc::new(Mutex::new(Vec::<String>::new()));
        let copied = Arc::new(Mutex::new(Vec::<String>::new()));
        let local_cb = Arc::clone(&local_opened);
        let ext_cb = Arc::clone(&ext_opened);
        let copy_cb = Arc::clone(&copied);

        let mut platform = PlatformContext::desktop(
            "win-1",
            Some(DesktopOS::Macos),
            Arc::new(|_| Box::pin(async { PickerPaths::None })),
        );
        platform.version = Some("2.1.0".to_owned());
        platform.open_local_file = Some(Arc::new(move |url| {
            local_cb.lock().unwrap().push(url.to_owned());
        }));
        platform.open_external = Arc::new(move |url| {
            ext_cb.lock().unwrap().push(url.to_owned());
        });
        platform.write_clipboard_text = Some(Arc::new(move |text| {
            copy_cb.lock().unwrap().push(text.to_owned());
            Box::pin(async {})
        }));
        platform.webview_zoom = Some(Arc::new(|| 1.25));

        let kv = Arc::new(MemoryKvStorage::new());
        let apis = create_host_apis_with_env(HostApisEnv {
            narrow: false,
            platform,
            language: LanguageContext::default(),
            persistence: PersistencePlatformHost {
                kind: PlatformKind::Desktop,
                window_id: Some("win-1".to_owned()),
                local_storage: kv,
                draft_remove: None,
            },
            channel: BuildChannel::Beta,
            dialog_active: Arc::new(|| false),
            clipboard_fallback: None,
            download_fallback: None,
        });

        let host = create_host(HostInput {
            definitions: vec![HostDefinition::with_sync_setup(
                Definition {
                    id: "tester".to_owned(),
                    ..Default::default()
                },
                |_ctx| Ok(()),
            )],
            disabled: Arc::new(|| Some(HashSet::new())),
            apis: apis.factories(),
            when_mounted: apis.when_mounted_fn(),
            ipc: None,
            generation: None,
            failed: None,
            language: LanguageContext::default(),
            dialog: Arc::new(HeadlessDialogStack::new()),
        });

        let ctx = host.context("tester").unwrap();
        // Build info
        assert_eq!(ctx.build().version, "2.1.0");
        assert_eq!(ctx.build().channel, BuildChannel::Beta);
        assert_eq!(ctx.build().platform, BuildPlatform::Desktop);
        assert!(!ctx.build().packaged);

        // Desktop API
        let desktop = ctx.desktop().expect("desktop platform");
        assert_eq!(desktop.os(), Os::Macos);
        assert_eq!(desktop.window(), "win-1");
        assert_eq!(desktop.zoom(), 1.25);

        // System API: file:// goes to open_local_file, https:// goes to open_external.
        ctx.system().copy("hello").await.unwrap();
        ctx.system().open_external("file:///tmp/a.txt");
        ctx.system().open_external("https://redcode.dev");
        assert_eq!(*copied.lock().unwrap(), vec!["hello".to_owned()]);
        assert_eq!(*local_opened.lock().unwrap(), vec!["file:///tmp/a.txt".to_owned()]);
        assert_eq!(*ext_opened.lock().unwrap(), vec!["https://redcode.dev".to_owned()]);

        // Appearance default font before mount vs attached font after mount.
        assert!(ctx.appearance().font(FontKind::Mono).contains("monospace"));
        let log = Arc::new(Mutex::new(Vec::new()));
        let _detach = apis.attach(Arc::new(StubAttached {
            log: Arc::clone(&log),
            session: None,
            screen: None,
        }));
        assert_eq!(ctx.appearance().font(FontKind::Mono), "CustomMono, monospace");

        // Locale direction override.
        assert_eq!(ctx.locale().direction(), WritingDirection::Ltr);
        ctx.locale().set_direction(WritingDirection::Rtl);
        assert_eq!(ctx.locale().direction(), WritingDirection::Rtl);

        // Global storage store & remove round-trip.
        let store = ctx.storage().store(
            "prefs",
            StoreOptions {
                schema: Arc::new(Ok),
                initial: json!({ "n": 1 }),
                scope: Some(StorageScope::Global),
                from: Vec::new(),
            },
        );
        assert_eq!(store.value(), Some(json!({ "n": 1 })));
        store.set(json!({ "n": 7 }));
        let reopened = ctx.storage().store(
            "prefs",
            StoreOptions {
                schema: Arc::new(Ok),
                initial: json!({ "n": 1 }),
                scope: Some(StorageScope::Global),
                from: Vec::new(),
            },
        );
        assert_eq!(reopened.value(), Some(json!({ "n": 7 })));
        ctx.storage().remove("prefs", None);
        let reset = ctx.storage().store(
            "prefs",
            StoreOptions {
                schema: Arc::new(Ok),
                initial: json!({ "n": 1 }),
                scope: Some(StorageScope::Global),
                from: Vec::new(),
            },
        );
        assert_eq!(reset.value(), Some(json!({ "n": 1 })));

        // Workspace removal listener cleans up on dispose.
        let seen_removed = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen_cb = Arc::clone(&seen_removed);
        let unsub = ctx.workspaces().on_remove(Arc::new(move |ev| {
            seen_cb
                .lock()
                .unwrap()
                .push(format!("{}:{}", ev.server, ev.directory));
        }));
        apis.workspace_removed("sidecar", "/repo");
        unsub();
        apis.workspace_removed("sidecar", "/repo-2");
        assert_eq!(*seen_removed.lock().unwrap(), vec!["sidecar:/repo".to_owned()]);
    }

    #[test]
    fn storage_target_requires_session_location_and_tracks_scoped_store_name() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let attached = StubAttached {
            log: Arc::clone(&log),
            session: None,
            screen: None,
        };
        let unlocated = ContextSessionRef {
            key: "sidecar\nses_1".to_owned(),
            id: "ses_1".to_owned(),
            server: ContextServerRef {
                id: "sidecar".to_owned(),
                ..Default::default()
            },
            location: None,
            ..Default::default()
        };
        assert_eq!(
            storage_target(
                "review",
                "state",
                &StorageScope::Session { session: unlocated },
                &[],
                &attached,
            )
            .unwrap_err()
            .to_string(),
            "Session storage requires a session location"
        );

        let located = ContextSessionRef {
            key: "sidecar\nses_1".to_owned(),
            id: "ses_1".to_owned(),
            server: ContextServerRef {
                id: "sidecar".to_owned(),
                ..Default::default()
            },
            location: Some(LocationRef {
                directory: AbsolutePath::new("/repo"),
                workspace_id: None,
            }),
            ..Default::default()
        };
        let target = storage_target(
            "review",
            "state",
            &StorageScope::Session { session: located },
            &[],
            &attached,
        )
        .unwrap();
        assert_eq!(target.key, "session:ses_1:extension.review.state");
        assert_eq!(
            *log.lock().unwrap(),
            vec!["scoped:extension.review.state".to_owned()]
        );
    }

    #[test]
    fn session_key_tracker_keeps_key_when_unlocated_and_copies_after_layout_ready() {
        let mut tracker = SessionKeyTracker::new();
        let mut copies = Vec::<(String, String)>::new();

        let make_session = |dir: Option<&str>| ContextSessionRef {
            key: "sidecar\nses_1".to_owned(),
            id: "ses_1".to_owned(),
            server: ContextServerRef {
                id: "sidecar".to_owned(),
                ..Default::default()
            },
            location: dir.map(|d| LocationRef {
                directory: AbsolutePath::new(d),
                workspace_id: None,
            }),
            ..Default::default()
        };

        // First location before layout is ready: recorded, no copy.
        tracker.sync(&[make_session(Some("/a"))], |_| ServerScope::local(), false, |f, t| {
            copies.push((f.to_owned(), t.to_owned()));
        });
        let key_a = tracker.key_of("sidecar\nses_1").unwrap().to_owned();
        assert!(copies.is_empty());

        // Location temporarily unknown (re-auth): keeps previous state key.
        tracker.sync(&[make_session(None)], |_| ServerScope::local(), true, |f, t| {
            copies.push((f.to_owned(), t.to_owned()));
        });
        assert_eq!(tracker.key_of("sidecar\nses_1"), Some(key_a.as_str()));
        assert!(copies.is_empty());

        // Session moves to `/b` while layout is ready: copies from key_a -> key_b once.
        tracker.sync(&[make_session(Some("/b"))], |_| ServerScope::local(), true, |f, t| {
            copies.push((f.to_owned(), t.to_owned()));
        });
        let key_b = tracker.key_of("sidecar\nses_1").unwrap().to_owned();
        assert_ne!(key_a, key_b);
        assert_eq!(copies, vec![(key_a, key_b)]);
    }

    #[test]
    fn extension_attachment_panel_open_close_toggle_narrow_and_files_match_ts() {
        struct MockBackend {
            strips: Mutex<HashMap<String, AttachmentPanelStrip>>,
            side_open: Mutex<bool>,
            dock_open: Mutex<bool>,
            scrolls: Mutex<Vec<(String, String, ScrollOffset)>>,
        }
        impl MockBackend {
            fn new() -> Arc<Self> {
                Arc::new(Self {
                    strips: Mutex::new(HashMap::new()),
                    side_open: Mutex::new(false),
                    dock_open: Mutex::new(false),
                    scrolls: Mutex::new(Vec::new()),
                })
            }
        }
        impl AttachmentPanelBackend for MockBackend {
            fn state_key(&self, session: &ContextSessionRef) -> Option<String> {
                session
                    .location
                    .as_ref()
                    .map(|l| format!("{}:{}", session.key, l.directory.as_str()))
            }
            fn strip(&self, state_key: &str) -> AttachmentPanelStrip {
                self.strips
                    .lock()
                    .unwrap()
                    .get(state_key)
                    .cloned()
                    .unwrap_or_default()
            }
            fn append(&self, state_key: &str, key: &str) {
                let mut guard = self.strips.lock().unwrap();
                let entry = guard.entry(state_key.to_owned()).or_default();
                if !entry.all.iter().any(|k| k == key) {
                    entry.all.push(key.to_owned());
                }
            }
            fn focus(&self, state_key: &str, key: &str) {
                let mut guard = self.strips.lock().unwrap();
                let entry = guard.entry(state_key.to_owned()).or_default();
                entry.active = Some(key.to_owned());
            }
            fn preview(&self, state_key: &str, key: &str, transient: &HashSet<String>) {
                let mut guard = self.strips.lock().unwrap();
                let entry = guard.entry(state_key.to_owned()).or_default();
                entry.all.retain(|k| !transient.contains(k));
                if !entry.all.iter().any(|k| k == key) {
                    entry.all.push(key.to_owned());
                }
                entry.active = Some(key.to_owned());
            }
            fn open(&self, state_key: &str, key: &str, transient: &HashSet<String>, first: bool) {
                let mut guard = self.strips.lock().unwrap();
                let entry = guard.entry(state_key.to_owned()).or_default();
                entry.all.retain(|k| !transient.contains(k));
                if !entry.all.iter().any(|k| k == key) {
                    if first {
                        entry.all.insert(0, key.to_owned());
                    } else {
                        entry.all.push(key.to_owned());
                    }
                }
                entry.active = Some(key.to_owned());
            }
            fn close(&self, state_key: &str, key: &str) {
                let mut guard = self.strips.lock().unwrap();
                if let Some(entry) = guard.get_mut(state_key) {
                    entry.all.retain(|k| k != key);
                    if entry.active.as_deref() == Some(key) {
                        entry.active = entry.all.first().cloned();
                    }
                }
            }
            fn side_opened(&self, _session: &ContextSessionRef) -> bool {
                *self.side_open.lock().unwrap()
            }
            fn set_side(&self, _session: &ContextSessionRef, opened: bool) {
                *self.side_open.lock().unwrap() = opened;
            }
            fn dock_opened(&self, _session: &ContextSessionRef) -> bool {
                *self.dock_open.lock().unwrap()
            }
            fn set_dock(&self, _session: &ContextSessionRef, opened: bool) {
                *self.dock_open.lock().unwrap() = opened;
            }
            fn set_scroll(&self, state_key: &str, key: &str, value: ScrollOffset) {
                self.scrolls
                    .lock()
                    .unwrap()
                    .push((state_key.to_owned(), key.to_owned(), value));
            }
        }

        struct MockRegion {
            entries: Vec<AttachmentRegionEntry>,
            selected_idx: usize,
        }
        impl AttachmentRegion for MockRegion {
            fn entries(&self) -> Vec<AttachmentRegionEntry> {
                self.entries.clone()
            }
            fn showing(&self, key: &str) -> bool {
                self.entries
                    .get(self.selected_idx)
                    .is_some_and(|e| e.key == key)
            }
            fn active(&self) -> Option<String> {
                self.entries.get(self.selected_idx).map(|e| e.key.clone())
            }
            fn selected(&self) -> Option<AttachmentRegionEntry> {
                self.entries.get(self.selected_idx).cloned()
            }
        }

        let apis = create_host_apis(false);
        let closed_tabs = Arc::new(Mutex::new(Vec::<String>::new()));
        let closed_cb = Arc::clone(&closed_tabs);

        let host = create_host(HostInput {
            definitions: vec![
                HostDefinition::with_sync_setup(
                    Definition {
                        id: "files".to_owned(),
                        ..Default::default()
                    },
                    move |ctx| {
                        let cb = Arc::clone(&closed_cb);
                        let _ = ctx.add(
                            &PANEL_REGISTRY,
                            Panel {
                                id: "main".to_owned(),
                                region: PanelRegion::Side,
                                wide: false,
                                transient: false,
                                legacy: Default::default(),
                                normalize: None,
                                mobile: Some(MobileView {
                                    title: "Files".to_owned(),
                                    order: 1,
                                    kind: MobileViewKind::Tab,
                                    icon: None,
                                }),
                                list: Arc::new(|input| {
                                    input
                                        .open
                                        .iter()
                                        .map(|id| PanelTab {
                                            id: id.clone(),
                                            title: id.clone(),
                                            label: None,
                                            pinned: false,
                                            draggable: None,
                                            closable: None,
                                            transient: false,
                                            first: false,
                                            fallback: false,
                                            group: None,
                                            missing: false,
                                            hidden: false,
                                            file: Some(id.clone()),
                                            tabbable: false,
                                            dom: None,
                                        })
                                        .collect()
                                }),
                                render: Arc::new(|_| String::new()),
                                close: Some(Arc::new(move |props| {
                                    cb.lock().unwrap().push(props.tab.id.clone());
                                })),
                                focus: None,
                            },
                        );
                        Ok(())
                    },
                ),
                HostDefinition::with_sync_setup(
                    Definition {
                        id: "terminal".to_owned(),
                        ..Default::default()
                    },
                    |ctx| {
                        let _ = ctx.add(
                            &PANEL_REGISTRY,
                            Panel {
                                id: "dock".to_owned(),
                                region: PanelRegion::Dock,
                                wide: false,
                                transient: false,
                                legacy: Default::default(),
                                normalize: None,
                                mobile: None,
                                list: Arc::new(|_| Vec::new()),
                                render: Arc::new(|_| String::new()),
                                close: None,
                                focus: None,
                            },
                        );
                        Ok(())
                    },
                ),
            ],
            disabled: Arc::new(|| Some(HashSet::new())),
            apis: apis.factories(),
            when_mounted: apis.when_mounted_fn(),
            ipc: None,
            generation: None,
            failed: None,
            language: LanguageContext::default(),
            dialog: Arc::new(HeadlessDialogStack::new()),
        });

        let attachment = ExtensionAttachment::with_host(apis.clone(), host);
        let _mount = attachment.mount(MountedSession {
            key: "local\nses_1".to_owned(),
        });
        let _screen = attachment.set_screen(SessionScreen {});
        let backend = MockBackend::new();

        let session = ContextSessionRef {
            key: "local\nses_1".to_owned(),
            id: "ses_1".to_owned(),
            location: Some(LocationRef {
                directory: AbsolutePath::new("/repo"),
                workspace_id: None,
            }),
            ..Default::default()
        };

        // Dock panel toggle & state.
        assert_eq!(
            attachment.panel_state_with("terminal:main", &session, backend.as_ref()),
            PanelState::Closed
        );
        attachment.toggle_panel_with("terminal:main", session.clone(), Arc::clone(&backend) as Arc<dyn AttachmentPanelBackend>);
        assert_eq!(
            attachment.panel_state_with("terminal:main", &session, backend.as_ref()),
            PanelState::Visible
        );

        // Toggle open side panel -> owns side region -> toggle again closes both panel and side region!
        attachment.toggle_panel_with(
            "files:src/a.rs",
            session.clone(),
            Arc::clone(&backend) as Arc<dyn AttachmentPanelBackend>,
        );
        assert!(backend.side_opened(&session));
        assert_eq!(
            attachment.panel_state_with("files:src/a.rs", &session, backend.as_ref()),
            PanelState::Visible
        );
        attachment.toggle_panel_with(
            "files:src/a.rs",
            session.clone(),
            Arc::clone(&backend) as Arc<dyn AttachmentPanelBackend>,
        );
        assert!(!backend.side_opened(&session));
        assert_eq!(*closed_tabs.lock().unwrap(), vec!["src/a.rs".to_owned()]);

        // Narrow screen open closes dock and selects mobile view.
        apis.set_narrow(true);
        backend.set_dock(&session, true);
        attachment.open_panel_with(
            "files:src/b.rs",
            session.clone(),
            None,
            Arc::clone(&backend) as Arc<dyn AttachmentPanelBackend>,
        );
        assert!(!backend.dock_opened(&session));
        assert_eq!(attachment.mobile_current(), "files:main");

        // Region deduplicates opened files in strip order and reports active file.
        let make_tab = |id: &str| PanelTab {
            id: id.to_owned(),
            title: id.to_owned(),
            label: None,
            pinned: false,
            draggable: None,
            closable: None,
            transient: false,
            first: false,
            fallback: false,
            group: None,
            missing: false,
            hidden: false,
            file: Some(id.to_owned()),
            tabbable: false,
            dom: None,
        };
        let _reg = attachment.set_region(Arc::new(MockRegion {
            entries: vec![
                AttachmentRegionEntry {
                    key: "files:a.rs".to_owned(),
                    extension: "files".to_owned(),
                    tab: make_tab("a.rs"),
                },
                AttachmentRegionEntry {
                    key: "files:b.rs".to_owned(),
                    extension: "files".to_owned(),
                    tab: make_tab("b.rs"),
                },
                AttachmentRegionEntry {
                    key: "files:a.rs#dup".to_owned(),
                    extension: "files".to_owned(),
                    tab: make_tab("a.rs"),
                },
            ],
            selected_idx: 1,
        }));
        assert_eq!(
            attachment.files_opened(),
            vec!["a.rs".to_owned(), "b.rs".to_owned()]
        );
        assert_eq!(attachment.files_active().as_deref(), Some("b.rs"));
    }
}
