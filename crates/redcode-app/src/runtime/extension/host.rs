//! 1:1 port of `packages/app/src/runtime/extension/host.tsx`.
//!
//! Headless extension runtime host: extension manifest loading, reactive registry
//! contributions (`Item<T>`, `items`, `list`), in-process contract & main-process IPC
//! provider tracking, `requires` dependency gating & generation restarts, monotonic
//! startup `ready` gate, lazy `HostApi` factories, `Links` routing, `Dialogs` stack
//! lifecycle with error isolation, declared global/session store preparation & preload,
//! hot reload, and English-first i18n message catalogs (Rule 6: no DOM/JSX; Rule 8: English-only).

use crate::gui_extensions::sdk::context::{
    Appearance, Context, Desktop, DialogHandle, DialogOpenOptions, DialogRenderFn, Dialogs,
    Keybinds, Layout, LazyIpcAccessor, LinkExistsFuture, Links, Locale, Review, Router, Screen,
    Servers, SessionRef as ContextSessionRef, Sessions, SetupContext, Storage, StorageScope,
    StoreHandle, StoreOptions, System, UsedToken, Workspaces,
};
use crate::gui_extensions::sdk::core::{
    BaseContext, Build, Catalog, CatalogEntry, Cleanup, Contract, Definition, Extension,
    InactiveReason, Ipc, IpcClient, Live, LiveAccessor, Messages, OnceCleanup, ParamValue, Params,
    Persisted, Registry, StoreDeclaration, StoreEntry, StoreScope, Token,
};
use crate::gui_extensions::sdk::registries::{
    LINK_HANDLER_REGISTRY, Link, LinkHandler, MENU_ITEM_REGISTRY, MenuItem, PANEL_REGISTRY, Panel,
    SETTINGS_PAGE_REGISTRY, SettingsPage, select_link_handler,
};
use crate::gui_extensions::sdk::solid::{ExtensionContext, LifetimeContext};
use crate::gui_extensions::sdk::{
    AbortSignal, Embeds, MountedSession as SdkMountedSession, ReviewAnnotationLoadFn,
};
use crate::runtime::extension::host_apis::{
    ExtensionAbortController, ExtensionAbortSignal, OwnerDispose, OwnerHandle,
    ReviewActionPlacement, ReviewActionRunFn, ReviewActionWhenFn, ReviewContext,
    ReviewContribution, ReviewRegistryKind, create_root, current_owner_id, get_owner, on_cleanup,
    run_with_owner,
};
use crate::runtime::extension::ipc::IpcClientHandle;
use crate::runtime::extension::panel_keys::PanelProviderItem;
use crate::runtime::extension::projects::ProjectMenuHost;
use crate::runtime::extension::settings_pages::SettingsPageItem;
use crate::runtime::extension::stores::{
    LiveSessionRef, LiveSessionSnapshot, PersistedHandle, PersistedHandleInput, SessionStore,
    SessionStoreInput, SessionStoreSessions, create_session_store, persisted_handle, when_loaded,
};
use crate::runtime::i18n::language::LanguageContext;
use crate::ui::context::i18n::{
    UiI18nParamValue, UiI18nParams, plural_category, plural_category_name, resolve_template,
};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::any::Any;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, Weak};
use tokio::sync::Notify;

/// Error raised when a window setup entry returns a Promise / async handle instead of running synchronously.
pub const ASYNC_SETUP_ERROR: &str =
    "Window setup must be synchronous. Start async work with createKeyed or createLatest.";

const UNAVAILABLE_MESSAGE: &str = "Extension host is unavailable";

/// One contributed registry item paired with its host-assigned key and owning extension id (`Item<T>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item<T> {
    pub key: String,
    pub extension: String,
    pub value: T,
}

/// Lifecycle status of a renderer extension (`ExtensionStatus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExtensionStatus {
    Loading,
    Active,
    Failed,
    Disabled,
    Blocked,
}

/// Phase in which an extension raised an error (`ExtensionFailure["phase"]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExtensionFailurePhase {
    Setup,
    Render,
}

/// The last error an extension raised: in its setup or an effect, or while one of its contributions rendered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionFailure {
    pub phase: ExtensionFailurePhase,
    pub error: String,
}

/// Snapshot of the extension host's reactive state (`HostState`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostStateSnapshot {
    pub contracts: HashMap<String, u64>,
    pub status: HashMap<String, ExtensionStatus>,
    pub failures: HashMap<String, ExtensionFailure>,
}

/// Registers a teardown closure with the caller's owner (when distinct from the extension root),
/// else with the extension instance itself.
pub type RegisterCleanupFn = Arc<dyn Fn(Cleanup) -> Cleanup + Send + Sync>;

/// Arguments supplied to each lazy [`HostApiFactory`] on an instance's first read of an API.
pub struct HostApiFactoryArgs<'a> {
    pub extension: &'a str,
    pub owner: Option<&'a OwnerHandle>,
    pub context: Arc<ExtensionInstanceContext>,
    pub register: RegisterCleanupFn,
}

/// Creates one HostApi for an extension instance, on the instance's first read of it (`HostApiFactory<T>`).
pub type HostApiFactory<T> = Arc<dyn Fn(&HostApiFactoryArgs<'_>) -> T + Send + Sync>;

/// Opens a declared global window store as a [`PersistedHandle`] so `prepare()` can await [`when_loaded`].
pub type GlobalStoreOpener =
    Arc<dyn Fn(&str, &str, &StoreDeclaration) -> PersistedHandle<Value> + Send + Sync>;

/// Opens a declared session window store for a specific [`LiveSessionRef`].
pub type SessionStoreOpener = Arc<
    dyn Fn(&str, &str, &StoreDeclaration, &LiveSessionRef) -> PersistedHandle<Value> + Send + Sync,
>;

/// The HostApis a window provides, by context property. The host itself provides `links` and `dialogs`
/// (`HostApiFactories`).
#[derive(Clone)]
pub struct HostApiFactories {
    pub review: HostApiFactory<Arc<dyn Review>>,
    pub storage: HostApiFactory<Arc<dyn Storage>>,
    pub system: HostApiFactory<Arc<dyn System>>,
    pub desktop: HostApiFactory<Option<Arc<dyn Desktop>>>,
    pub build: HostApiFactory<Build>,
    pub locale: HostApiFactory<Arc<dyn Locale>>,
    pub appearance: HostApiFactory<Arc<dyn Appearance>>,
    pub router: HostApiFactory<Arc<dyn Router>>,
    pub keybinds: HostApiFactory<Arc<dyn Keybinds>>,
    pub servers: HostApiFactory<Arc<dyn Servers>>,
    pub workspaces: HostApiFactory<Arc<dyn Workspaces>>,
    pub sessions: HostApiFactory<Arc<dyn Sessions>>,
    pub screen: HostApiFactory<Arc<dyn Screen>>,
    pub layout: HostApiFactory<Arc<dyn Layout>>,
    pub embeds: HostApiFactory<Embeds>,
    /// Optional typed opener for declared `Store.global` declarations so `prepare()` awaits hydration.
    pub open_global_store: Option<GlobalStoreOpener>,
    /// Optional typed opener for declared `Store.session` declarations backed by `create_session_store`.
    pub open_session_store: Option<SessionStoreOpener>,
}

/// Callback invoked once the app interface mounts, or immediately when already mounted.
pub type WhenMountedFn = Arc<dyn Fn(Box<dyn FnOnce() + Send>) -> OnceCleanup + Send + Sync>;

/// Reactive accessor returning the disabled extension id set, or `None` before installed state loads.
pub type DisabledAccessor = Arc<dyn Fn() -> Option<HashSet<String>> + Send + Sync>;

/// Renderer client lookup for a main-process IPC token while available.
pub type IpcClientLookupFn = Arc<dyn Fn(&Ipc) -> Option<IpcClientHandle> + Send + Sync>;

/// How many times a main-process IPC became available.
pub type IpcGenerationFn = Arc<dyn Fn(&Ipc) -> usize + Send + Sync>;

/// Whether an extension's main-process entry failed.
pub type MainFailedFn = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// Synchronous renderer setup function for an extension.
pub type ExtensionSetupFn =
    Arc<dyn Fn(&ExtensionInstanceContext) -> std::result::Result<(), String> + Send + Sync>;

/// Future resolving to an extension's renderer setup entry.
pub type RendererLoadFuture =
    Pin<Box<dyn Future<Output = std::result::Result<ExtensionSetupFn, String>> + Send>>;

/// Asynchronous loader for an extension's renderer bundle.
pub type RendererLoader = Arc<dyn Fn() -> RendererLoadFuture + Send + Sync>;

/// Either a synchronous in-process setup closure or an async renderer module loader.
#[derive(Clone)]
pub enum RendererEntry {
    Sync(ExtensionSetupFn),
    Async(RendererLoader),
}

/// An extension manifest paired with its optional renderer entry loader.
#[derive(Clone)]
pub struct HostDefinition {
    pub definition: Definition,
    pub renderer: Option<RendererEntry>,
}

impl HostDefinition {
    /// Creates a host definition with no renderer entry (e.g. a main-only extension).
    pub fn new(mut definition: Definition) -> Self {
        definition.has_renderer = false;
        Self {
            definition,
            renderer: None,
        }
    }

    /// Creates a host definition with a synchronous renderer setup function.
    pub fn with_sync_setup<F>(mut definition: Definition, setup: F) -> Self
    where
        F: Fn(&ExtensionInstanceContext) -> std::result::Result<(), String> + Send + Sync + 'static,
    {
        definition.has_renderer = true;
        Self {
            definition,
            renderer: Some(RendererEntry::Sync(Arc::new(setup))),
        }
    }

    /// Creates a host definition with an asynchronous renderer bundle loader.
    pub fn with_async_loader(mut definition: Definition, loader: RendererLoader) -> Self {
        definition.has_renderer = true;
        Self {
            definition,
            renderer: Some(RendererEntry::Async(loader)),
        }
    }
}

// ---------------------------------------------------------------------------
// Headless Dialog Bridge (Send + Sync abstraction over the dialog stack)
// ---------------------------------------------------------------------------

/// One mounted dialog descriptor stored by [`HeadlessDialogStack`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeadlessDialogEntry {
    pub id: String,
    pub content: String,
}

/// Headless dialog stack surface consumed by the host's `dialogs` API.
pub trait HostDialogBridge: Send + Sync {
    /// Pushes a dialog layer onto the stack. Returns `false` if the stack is disposed.
    fn push(&self, id: String, content: String, on_dispose: Option<Cleanup>) -> bool;

    /// Replaces every open dialog with a single new dialog layer. Returns `false` if disposed.
    fn show(&self, id: String, content: String, on_dispose: Option<Cleanup>) -> bool;

    /// Updates a mounted dialog's rendered descriptor.
    fn set_content(&self, id: &str, content: String);

    /// Closes the dialog with `id` wherever it sits in the stack and runs its disposer.
    fn close(&self, id: &str);

    /// Returns `true` when at least one dialog is currently open.
    fn active(&self) -> bool;
}

struct DialogRecord {
    id: String,
    content: String,
    on_dispose: Option<Cleanup>,
}

#[derive(Default)]
struct HeadlessDialogStackInner {
    stack: Vec<DialogRecord>,
    disposed: bool,
}

/// Default headless `Send + Sync` dialog stack implementing [`HostDialogBridge`].
#[derive(Clone, Default)]
pub struct HeadlessDialogStack {
    inner: Arc<Mutex<HeadlessDialogStackInner>>,
}

impl HeadlessDialogStack {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns all currently open dialogs in bottom-to-top stack order.
    pub fn entries(&self) -> Vec<HeadlessDialogEntry> {
        self.inner
            .lock()
            .unwrap()
            .stack
            .iter()
            .map(|r| HeadlessDialogEntry {
                id: r.id.clone(),
                content: r.content.clone(),
            })
            .collect()
    }

    /// Returns the topmost dialog, if any.
    pub fn top(&self) -> Option<HeadlessDialogEntry> {
        self.inner
            .lock()
            .unwrap()
            .stack
            .last()
            .map(|r| HeadlessDialogEntry {
                id: r.id.clone(),
                content: r.content.clone(),
            })
    }

    /// Disposes all open dialogs and marks the stack closed.
    pub fn dispose_all(&self) {
        let records = {
            let mut guard = self.inner.lock().unwrap();
            guard.disposed = true;
            std::mem::take(&mut guard.stack)
        };
        for record in records {
            if let Some(dispose) = record.on_dispose {
                run_isolated(dispose);
            }
        }
    }
}

impl HostDialogBridge for HeadlessDialogStack {
    fn push(&self, id: String, content: String, on_dispose: Option<Cleanup>) -> bool {
        let mut guard = self.inner.lock().unwrap();
        if guard.disposed {
            return false;
        }
        guard.stack.push(DialogRecord {
            id,
            content,
            on_dispose,
        });
        true
    }

    fn show(&self, id: String, content: String, on_dispose: Option<Cleanup>) -> bool {
        let previous = {
            let mut guard = self.inner.lock().unwrap();
            if guard.disposed {
                return false;
            }
            let prev = std::mem::take(&mut guard.stack);
            guard.stack.push(DialogRecord {
                id,
                content,
                on_dispose,
            });
            prev
        };
        for record in previous {
            if let Some(dispose) = record.on_dispose {
                run_isolated(dispose);
            }
        }
        true
    }

    fn set_content(&self, id: &str, content: String) {
        let mut guard = self.inner.lock().unwrap();
        if let Some(record) = guard.stack.iter_mut().find(|r| r.id == id) {
            record.content = content;
        }
    }

    fn close(&self, id: &str) {
        let removed = {
            let mut guard = self.inner.lock().unwrap();
            guard
                .stack
                .iter()
                .position(|r| r.id == id)
                .map(|idx| guard.stack.remove(idx))
        };
        if let Some(record) = removed
            && let Some(dispose) = record.on_dispose
        {
            run_isolated(dispose);
        }
    }

    fn active(&self) -> bool {
        !self.inner.lock().unwrap().stack.is_empty()
    }
}

// ---------------------------------------------------------------------------
// Stored Review Contributions (Send + Sync mirror for host registries)
// ---------------------------------------------------------------------------

/// Host-stored `Send + Sync` representation of review contributions added via [`ReviewContext`].
pub enum StoredReviewContribution {
    Lens {
        id: String,
        title: String,
        owner: String,
        signal: AbortSignal,
        has_file: bool,
        has_hunk: bool,
    },
    Annotation {
        id: String,
        title: String,
        owner: String,
        signal: AbortSignal,
        load: ReviewAnnotationLoadFn,
    },
    Action {
        id: String,
        title: String,
        placement: ReviewActionPlacement,
        icon: Option<String>,
        when: Option<ReviewActionWhenFn>,
        run: ReviewActionRunFn,
        owner: String,
        signal: AbortSignal,
    },
}

// ---------------------------------------------------------------------------
// Owned IPC client helper
// ---------------------------------------------------------------------------

/// Wraps an [`IpcClientHandle`] with an instance's `register` callback so `.on(name, listener)`
/// automatically unsubscribes when the owning scope or extension goes away.
#[derive(Clone)]
pub struct OwnedIpcClient {
    client: IpcClientHandle,
    register: RegisterCleanupFn,
}

impl OwnedIpcClient {
    pub fn new(client: IpcClientHandle, register: RegisterCleanupFn) -> Self {
        Self { client, register }
    }

    pub fn client(&self) -> &IpcClientHandle {
        &self.client
    }

    pub fn state(&self) -> Option<Value> {
        self.client.state()
    }

    pub async fn call(
        &self,
        method: &str,
        input: Option<Value>,
        options: Option<crate::gui_extensions::sdk::IpcCallOptions>,
    ) -> std::result::Result<Option<Value>, String> {
        self.client.call(method, input, options).await
    }

    /// Subscribes to an IPC event and registers teardown with the current owner or extension.
    pub fn on<F>(&self, name: &str, listener: F) -> Cleanup
    where
        F: Fn(Value) + Send + Sync + 'static,
    {
        let unsub = self.client.on(name, listener);
        (self.register)(Box::new(unsub))
    }
}

// ---------------------------------------------------------------------------
// Internal provider & registry tracking types
// ---------------------------------------------------------------------------

type EntryValueAccessor = Arc<dyn Fn() -> Option<Arc<dyn Any + Send + Sync>> + Send + Sync>;

#[derive(Clone)]
struct RegistryEntry {
    key: String,
    extension: String,
    value: EntryValueAccessor,
}

#[derive(Clone)]
struct ProvidedEntry {
    entry_id: u64,
    value: Arc<dyn Any + Send + Sync>,
    generation: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProviderState {
    Active { generation: u64 },
    Pending,
    Inactive(InactiveReason),
}

/// A hard dependency that is not coming until its provider or configuration changes (`blocked`).
fn is_blocked(provider: ProviderState) -> bool {
    matches!(
        provider,
        ProviderState::Inactive(reason) if reason != InactiveReason::Restarting
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum RequirementKey {
    Active(Vec<u64>),
    Blocked,
    Pending,
}

/// Input to [`create_host`] and [`ExtensionHostProvider`] (`HostInput`).
pub struct HostInput {
    pub definitions: Vec<HostDefinition>,
    pub disabled: DisabledAccessor,
    pub apis: HostApiFactories,
    pub when_mounted: WhenMountedFn,
    pub ipc: Option<IpcClientLookupFn>,
    pub generation: Option<IpcGenerationFn>,
    pub failed: Option<MainFailedFn>,
    pub language: LanguageContext,
    pub dialog: Arc<dyn HostDialogBridge>,
}

// ---------------------------------------------------------------------------
// Pure helpers (`windowStores`, `loadMessages`, `params_to_ui`)
// ---------------------------------------------------------------------------

/// The window's declared stores; a `Store.main` store belongs to the main process (`windowStores`).
pub fn window_stores(definition: &Definition) -> Vec<(String, StoreDeclaration)> {
    definition
        .stores
        .iter()
        .filter_map(|(name, entry)| match entry {
            StoreEntry::Window(declaration) => Some((name.clone(), declaration.clone())),
            StoreEntry::Main(_) => None,
        })
        .collect()
}

fn catalog_is_sync(catalog: Option<&Catalog>, locale: &str) -> bool {
    if locale == "en" {
        return true;
    }
    let Some(catalog) = catalog else {
        return true;
    };
    !matches!(catalog.locales.get(locale), Some(CatalogEntry::Lazy(_)))
}

fn load_messages_sync(catalog: Option<&Catalog>, locale: &str) -> Messages {
    let mut english = catalog.map(|c| c.en.clone()).unwrap_or_default();
    if locale == "en" {
        return english;
    }
    if let Some(CatalogEntry::Inline(extra)) = catalog.and_then(|c| c.locales.get(locale)) {
        for (k, v) in extra {
            english.insert(k.clone(), v.clone());
        }
    }
    english
}

/// English merged under the locale's messages. A catalog that fails to load leaves English (`loadMessages`).
pub async fn load_messages(catalog: Option<&Catalog>, locale: &str) -> Messages {
    let mut english = catalog.map(|c| c.en.clone()).unwrap_or_default();
    if locale == "en" {
        return english;
    }
    let Some(source) = catalog.and_then(|c| c.locales.get(locale)) else {
        return english;
    };
    let loaded = match source {
        CatalogEntry::Inline(map) => map.clone(),
        CatalogEntry::Lazy(loader) => loader().await.unwrap_or_default(),
    };
    for (k, v) in loaded {
        english.insert(k, v);
    }
    english
}

fn params_to_ui(params: Option<&Params>) -> Option<UiI18nParams> {
    let params = params?;
    let mut out = UiI18nParams::new();
    for (key, value) in params {
        let converted = match value {
            ParamValue::String(s) => UiI18nParamValue::String(s.clone()),
            ParamValue::Number(n) => UiI18nParamValue::Number(*n),
            ParamValue::Bool(b) => UiI18nParamValue::Bool(*b),
        };
        out.insert(key.clone(), converted);
    }
    Some(out)
}

fn run_isolated(cleanup: Cleanup) {
    let _ = catch_unwind(AssertUnwindSafe(cleanup));
}

fn panic_message(payload: Box<dyn Any + Send>) -> String {
    if let Some(msg) = payload.downcast_ref::<&str>() {
        (*msg).to_owned()
    } else if let Some(msg) = payload.downcast_ref::<String>() {
        msg.clone()
    } else {
        "panic".to_owned()
    }
}

fn context_session_to_live(session: &ContextSessionRef) -> LiveSessionRef {
    LiveSessionRef::from_static(LiveSessionSnapshot {
        key: session.key.clone(),
        id: session.id.clone(),
        tab: session.tab.clone(),
        server_id: session.server.id.clone(),
        pending: session.pending,
        location: session.location.clone(),
    })
}

fn mounted_session_to_live(session: &SdkMountedSession) -> LiveSessionRef {
    let mut parts = session.key.splitn(2, '\n');
    let server_id = parts.next().unwrap_or_default().to_owned();
    let id = parts.next().unwrap_or(session.key.as_str()).to_owned();
    LiveSessionRef::from_static(LiveSessionSnapshot {
        key: session.key.clone(),
        id,
        tab: String::new(),
        server_id,
        pending: false,
        location: None,
    })
}

// ---------------------------------------------------------------------------
// Host Links & Host Dialogs implementations
// ---------------------------------------------------------------------------

struct HostLinks {
    host: Weak<HostInner>,
}

impl HostLinks {
    fn pick(&self, link: &Link) -> Option<LinkHandler> {
        let inner = self.host.upgrade()?;
        let host = ExtensionHost { inner };
        let handlers = host.list(&LINK_HANDLER_REGISTRY);
        select_link_handler(&handlers, link).cloned()
    }
}

impl Links for HostLinks {
    fn open(&self, link: &Link) -> bool {
        let Some(handler) = self.pick(link) else {
            return false;
        };
        handler.open_link(link);
        true
    }

    fn exists(&self, link: &Link) -> LinkExistsFuture {
        let Some(handler) = self.pick(link) else {
            return Box::pin(async { false });
        };
        match handler.exists {
            Some(ref exists) => exists(link),
            None => Box::pin(async { false }),
        }
    }
}

struct ExtensionDialogHandle {
    close_fn: Arc<dyn Fn() + Send + Sync>,
}

impl DialogHandle for ExtensionDialogHandle {
    fn close(&self) {
        (self.close_fn)();
    }
}

struct HostDialogs {
    extension: String,
    host: Weak<HostInner>,
    context: Weak<ExtensionInstanceContext>,
    register: RegisterCleanupFn,
}

impl Dialogs for HostDialogs {
    fn open(
        &self,
        render: DialogRenderFn,
        options: Option<DialogOpenOptions>,
    ) -> Arc<dyn DialogHandle> {
        let Some(host_inner) = self.host.upgrade() else {
            return Arc::new(ExtensionDialogHandle {
                close_fn: Arc::new(|| {}),
            });
        };
        let Some(context) = self.context.upgrade() else {
            return Arc::new(ExtensionDialogHandle {
                close_fn: Arc::new(|| {}),
            });
        };

        let seq = host_inner.dialog_sequence.fetch_add(1, Ordering::SeqCst);
        let id = format!("extension:{}:{seq}", self.extension);
        let opening = AbortSignal::new();
        let waiting: Arc<Mutex<Option<OnceCleanup>>> = Arc::new(Mutex::new(None));

        let dialog_for_close = Arc::clone(&host_inner.dialog);
        let opening_for_close = opening.clone();
        let waiting_for_close = Arc::clone(&waiting);
        let id_for_close = id.clone();
        let close_action: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            opening_for_close.abort();
            if let Some(cancel) = waiting_for_close.lock().unwrap().take() {
                cancel.call();
            }
            dialog_for_close.close(&id_for_close);
        });

        let handle: Arc<dyn DialogHandle> = Arc::new(ExtensionDialogHandle {
            close_fn: Arc::clone(&close_action),
        });

        if crate::gui_extensions::sdk::context::Context::signal(context.as_ref()).is_aborted() {
            return handle;
        }

        let close_for_register = Arc::clone(&close_action);
        let release = OnceCleanup::new((self.register)(Box::new(move || close_for_register())));

        let replace = options.is_some_and(|opts| opts.replace);
        let dialog_bridge = Arc::clone(&host_inner.dialog);
        let host_for_mount = Arc::clone(&host_inner);
        let extension = self.extension.clone();
        let handle_for_render = Arc::clone(&handle);
        let context_for_mount = Arc::clone(&context);
        let id_for_mount = id;
        let opening_for_mount = opening;

        let cancel = (host_inner.when_mounted)(Box::new(move || {
            if opening_for_mount.is_aborted()
                || crate::gui_extensions::sdk::context::Context::signal(context_for_mount.as_ref())
                    .is_aborted()
            {
                release.call();
                return;
            }

            let release_for_dispose = release.clone();
            let on_dispose: Cleanup = Box::new(move || release_for_dispose.call());
            let mounted = if replace {
                dialog_bridge.show(id_for_mount.clone(), String::new(), Some(on_dispose))
            } else {
                dialog_bridge.push(id_for_mount.clone(), String::new(), Some(on_dispose))
            };
            if !mounted {
                release.call();
                return;
            }

            let ctx_trait: Arc<dyn Context> = context_for_mount;
            let rendered = ExtensionContext::provide(ctx_trait, || {
                catch_unwind(AssertUnwindSafe(|| render(handle_for_render)))
            });

            match rendered {
                Ok(content) => dialog_bridge.set_content(&id_for_mount, content),
                Err(panic_payload) => {
                    dialog_bridge.close(&id_for_mount);
                    let host = ExtensionHost {
                        inner: host_for_mount,
                    };
                    host.fail(
                        &extension,
                        panic_message(panic_payload),
                        ExtensionFailurePhase::Render,
                    );
                }
            }
        }));

        *waiting.lock().unwrap() = Some(cancel);
        handle
    }

    fn active(&self) -> bool {
        self.host
            .upgrade()
            .is_some_and(|inner| inner.dialog.active())
    }
}

// ---------------------------------------------------------------------------
// ExtensionInstanceContext (implements Context, SetupContext, ReviewContext)
// ---------------------------------------------------------------------------

static EMPTY_STORES: LazyLock<BTreeMap<String, StoreHandle>> = LazyLock::new(BTreeMap::new);

struct InstanceCleanupEntry {
    id: u64,
    action: Cleanup,
}

/// The context the host builds for one extension instance: every setup receives it,
/// and contributions read it as [`Context`] (`InstanceContext`).
pub struct ExtensionInstanceContext {
    self_weak: Weak<Self>,
    host: Weak<HostInner>,
    definition: Definition,
    root_owner: Option<OwnerHandle>,
    root_owner_id: Option<u64>,
    controller: ExtensionAbortController,
    abort_signal: AbortSignal,
    cleanups: Mutex<Vec<InstanceCleanupEntry>>,
    next_cleanup_id: AtomicU64,
    messages: Mutex<Messages>,
    uses: BTreeMap<String, UsedToken>,
    requires: BTreeMap<String, Arc<dyn Any + Send + Sync>>,
    stores: OnceLock<BTreeMap<String, StoreHandle>>,
    session_stores: Mutex<Vec<SessionStore<Value>>>,
    register_fn: OnceLock<RegisterCleanupFn>,
    // Lazy HostApi slots (created on the instance's first read of each API).
    review_slot: OnceLock<Arc<dyn Review>>,
    storage_slot: OnceLock<Arc<dyn Storage>>,
    system_slot: OnceLock<Arc<dyn System>>,
    desktop_slot: OnceLock<Option<Arc<dyn Desktop>>>,
    build_slot: OnceLock<Build>,
    locale_slot: OnceLock<Arc<dyn Locale>>,
    appearance_slot: OnceLock<Arc<dyn Appearance>>,
    router_slot: OnceLock<Arc<dyn Router>>,
    keybinds_slot: OnceLock<Arc<dyn Keybinds>>,
    servers_slot: OnceLock<Arc<dyn Servers>>,
    workspaces_slot: OnceLock<Arc<dyn Workspaces>>,
    sessions_slot: OnceLock<Arc<dyn Sessions>>,
    screen_slot: OnceLock<Arc<dyn Screen>>,
    layout_slot: OnceLock<Arc<dyn Layout>>,
    embeds_slot: OnceLock<Embeds>,
    links_slot: OnceLock<Arc<dyn Links>>,
    dialogs_slot: OnceLock<Arc<dyn Dialogs>>,
}

impl ExtensionInstanceContext {
    fn upgrade_self(&self) -> Arc<Self> {
        self.self_weak
            .upgrade()
            .expect("ExtensionInstanceContext self reference is live while &self is borrowed")
    }

    fn host_inner(&self) -> Option<Arc<HostInner>> {
        self.host.upgrade()
    }

    fn is_late(&self) -> bool {
        self.controller.signal().is_aborted()
            || LifetimeContext::current().is_some_and(|lifetime| lifetime.ended())
    }

    /// Owns a cleanup for the lifetime of this extension instance (`own`).
    pub fn own(&self, cleanup: Cleanup) -> Cleanup {
        if self.controller.signal().is_aborted() {
            run_isolated(cleanup);
            return Box::new(|| {});
        }
        let id = self.next_cleanup_id.fetch_add(1, Ordering::SeqCst) + 1;
        self.cleanups
            .lock()
            .unwrap()
            .push(InstanceCleanupEntry { id, action: cleanup });

        let weak = self.self_weak.clone();
        Box::new(move || {
            let Some(this) = weak.upgrade() else {
                return;
            };
            let removed = {
                let mut guard = this.cleanups.lock().unwrap();
                guard
                    .iter()
                    .position(|entry| entry.id == id)
                    .map(|idx| guard.remove(idx))
            };
            if let Some(entry) = removed {
                (entry.action)();
            }
        })
    }

    /// Withdrawn with the current owner (when distinct from the extension root),
    /// or with the extension when there is none (`register`).
    pub fn register_cleanup(&self, cleanup: Cleanup) -> Cleanup {
        if self.is_late() {
            run_isolated(cleanup);
            return Box::new(|| {});
        }
        let owned = OnceCleanup::new(self.own(cleanup));
        let scope_id = current_owner_id();
        if scope_id.is_some() && scope_id != self.root_owner_id {
            let owned_for_scope = owned.clone();
            on_cleanup(move || owned_for_scope.call());
        }
        Box::new(move || owned.call())
    }

    fn register_fn(&self) -> RegisterCleanupFn {
        self.register_fn
            .get_or_init(|| {
                let weak = self.self_weak.clone();
                Arc::new(move |cleanup: Cleanup| match weak.upgrade() {
                    Some(this) => this.register_cleanup(cleanup),
                    None => {
                        run_isolated(cleanup);
                        Box::new(|| {})
                    }
                })
            })
            .clone()
    }

    fn factory_args(&self) -> HostApiFactoryArgs<'_> {
        HostApiFactoryArgs {
            extension: &self.definition.id,
            owner: self.root_owner.as_ref(),
            context: self.upgrade_self(),
            register: self.register_fn(),
        }
    }

    /// Contributes a static value to a typed [`Registry`] (`ctx.add(registry, item)`).
    pub fn add<T: Clone + Send + Sync + 'static>(&self, registry: &Registry<T>, item: T) -> Cleanup {
        let erased: Arc<dyn Any + Send + Sync> = Arc::new(item);
        self.add_erased_accessor(&registry.id, Arc::new(move || Some(Arc::clone(&erased))))
    }

    /// Contributes a reactive accessor to a typed [`Registry`] (`ctx.add(registry, () => item)`).
    pub fn add_reactive<T, F>(&self, registry: &Registry<T>, accessor: F) -> Cleanup
    where
        T: Clone + Send + Sync + 'static,
        F: Fn() -> Option<T> + Send + Sync + 'static,
    {
        self.add_erased_accessor(
            &registry.id,
            Arc::new(move || accessor().map(|val| Arc::new(val) as Arc<dyn Any + Send + Sync>)),
        )
    }

    fn add_erased_accessor(&self, registry_id: &str, value: EntryValueAccessor) -> Cleanup {
        if self.is_late() {
            return Box::new(|| {});
        }
        let Some(host_inner) = self.host_inner() else {
            return Box::new(|| {});
        };

        let seq = host_inner.entry_sequence.fetch_add(1, Ordering::SeqCst) + 1;
        let key = format!("{}/{seq}", self.definition.id);
        let reg_id = registry_id.to_owned();
        {
            let mut state = host_inner.state.lock().unwrap();
            state
                .entries
                .entry(reg_id.clone())
                .or_default()
                .push(RegistryEntry {
                    key: key.clone(),
                    extension: self.definition.id.clone(),
                    value,
                });
        }

        let host_weak = self.host.clone();
        self.register_cleanup(Box::new(move || {
            let Some(host_inner) = host_weak.upgrade() else {
                return;
            };
            let mut state = host_inner.state.lock().unwrap();
            if let Some(entries) = state.entries.get_mut(&reg_id) {
                entries.retain(|entry| entry.key != key);
            }
        }))
    }

    /// Reads all active items from a typed [`Registry`] (`ctx.list(registry)`).
    pub fn list<T: Clone + Send + Sync + 'static>(&self, registry: &Registry<T>) -> Vec<T> {
        let Some(inner) = self.host_inner() else {
            return Vec::new();
        };
        ExtensionHost { inner }.list(registry)
    }

    /// Reads all active items with host keys and extension ids from a typed [`Registry`].
    pub fn items<T: Clone + Send + Sync + 'static>(&self, registry: &Registry<T>) -> Vec<Item<T>> {
        let Some(inner) = self.host_inner() else {
            return Vec::new();
        };
        ExtensionHost { inner }.items(registry)
    }

    /// Typed convenience wrapper over `provide_erased` for a [`Contract<T>`].
    pub fn provide<T: Send + Sync + 'static>(
        &self,
        token: &Contract<T>,
        implementation: T,
    ) -> std::result::Result<Cleanup, String> {
        self.provide_erased(&token.clone().into_token(), Arc::new(implementation))
    }

    /// Subscribes to an IPC client's event and withdraws the listener with the current owner or extension.
    pub fn ipc_on<F>(&self, client: &IpcClientHandle, name: &str, listener: F) -> Cleanup
    where
        F: Fn(Value) + Send + Sync + 'static,
    {
        let unsub = client.on(name, listener);
        self.register_cleanup(Box::new(unsub))
    }

    /// Returns an [`OwnedIpcClient`] bound to this instance's cleanup lifecycle.
    pub fn wrap_ipc(&self, client: IpcClientHandle) -> OwnedIpcClient {
        OwnedIpcClient::new(client, self.register_fn())
    }

    /// Updates this instance's message catalog for a new locale.
    pub fn set_messages(&self, messages: Messages) {
        *self.messages.lock().unwrap() = messages;
    }

    /// Opens declared window stores (`Store.global` and `Store.session`), returning pending
    /// hydration handles for global stores (`Instance::prepare`).
    fn prepare(&self) -> Vec<PersistedHandle<Value>> {
        let declared = window_stores(&self.definition);
        if declared.is_empty() {
            let _ = self.stores.set(BTreeMap::new());
            return Vec::new();
        }

        let Some(host_inner) = self.host_inner() else {
            let _ = self.stores.set(BTreeMap::new());
            return Vec::new();
        };

        let mut store_map = BTreeMap::new();
        let mut global_handles = Vec::new();
        let mut created_sessions: Vec<SessionStore<Value>> = Vec::new();

        for (name, declaration) in declared {
            match declaration.scope {
                StoreScope::Global => {
                    if let Some(ref opener) = host_inner.apis.open_global_store {
                        let handle = opener(&self.definition.id, &name, &declaration);
                        store_map.insert(name, StoreHandle::Global(Arc::new(handle.clone())));
                        global_handles.push(handle);
                    } else {
                        let handle = self.storage().store(
                            &name,
                            StoreOptions {
                                schema: declaration.schema,
                                initial: declaration.initial,
                                scope: Some(StorageScope::Global),
                                from: declaration.from,
                            },
                        );
                        store_map.insert(name, StoreHandle::Global(handle));
                    }
                }
                StoreScope::Session => {
                    let ext_id = self.definition.id.clone();
                    let store_key = name.clone();
                    let decl = declaration.clone();
                    let self_arc = self.upgrade_self();
                    let host_for_open = Arc::clone(&host_inner);

                    let open_fn = Arc::new(move |session: &LiveSessionRef| {
                        if let Some(ref opener) = host_for_open.apis.open_session_store {
                            return opener(&ext_id, &store_key, &decl, session);
                        }
                        let snap = session.snapshot();
                        let ctx_session = ContextSessionRef {
                            key: snap.key,
                            id: snap.id,
                            tab: snap.tab,
                            server: crate::gui_extensions::sdk::context::ServerRef {
                                id: snap.server_id,
                                ..Default::default()
                            },
                            pending: snap.pending,
                            location: snap.location,
                        };
                        let opened = self_arc.storage().store(
                            &store_key,
                            StoreOptions {
                                schema: decl.schema.clone(),
                                initial: decl.initial.clone(),
                                scope: Some(StorageScope::Session {
                                    session: ctx_session,
                                }),
                                from: decl.from.clone(),
                            },
                        );
                        let initial_val = opened.value().unwrap_or_else(|| decl.initial.clone());
                        let opened_for_set = Arc::clone(&opened);
                        persisted_handle(PersistedHandleInput {
                            store: Arc::new(Mutex::new(initial_val)),
                            set: Some(Arc::new(move |val: &Value| opened_for_set.set(val.clone()))),
                            init: None,
                        })
                    });

                    let self_for_list = self.upgrade_self();
                    let self_for_current = self.upgrade_self();
                    let session_store = run_with_owner(self.root_owner.as_ref(), || {
                        create_session_store(SessionStoreInput {
                            open: open_fn,
                            sessions: SessionStoreSessions {
                                list: Arc::new(move || {
                                    self_for_list
                                        .sessions()
                                        .list()
                                        .iter()
                                        .map(context_session_to_live)
                                        .collect()
                                }),
                                current: Arc::new(move || {
                                    self_for_current
                                        .sessions()
                                        .current()
                                        .as_ref()
                                        .map(mounted_session_to_live)
                                }),
                            },
                        })
                    });

                    let store_for_factory = session_store.clone();
                    let factory = Arc::new(move |session: &ContextSessionRef| {
                        let live = context_session_to_live(session);
                        store_for_factory.get(live) as Arc<dyn Persisted<Value> + Send + Sync>
                    });
                    store_map.insert(name, StoreHandle::Session(factory));
                    created_sessions.push(session_store);
                }
            }
        }

        if !created_sessions.is_empty() {
            let to_dispose = created_sessions.clone();
            let _ = self.own(Box::new(move || {
                for store in to_dispose {
                    store.dispose();
                }
            }));
            *self.session_stores.lock().unwrap() = created_sessions;
        }

        let _ = self.stores.set(store_map);
        global_handles
    }

    fn preload_live(&self, session: &LiveSessionRef) {
        let stores = self.session_stores.lock().unwrap().clone();
        for store in stores {
            let _ = store.get(session.clone());
        }
    }

    fn dispose_cleanups(&self) {
        self.controller.abort();
        let pending = {
            let mut guard = self.cleanups.lock().unwrap();
            let mut drained = std::mem::take(&mut *guard);
            drained.reverse();
            drained
        };
        for entry in pending {
            run_isolated(entry.action);
        }
        if let Some(host_inner) = self.host_inner() {
            let mut state = host_inner.state.lock().unwrap();
            for entries in state.entries.values_mut() {
                entries.retain(|entry| entry.extension != self.definition.id);
            }
        }
    }
}

impl BaseContext for ExtensionInstanceContext {
    fn id(&self) -> &str {
        &self.definition.id
    }

    fn t(&self, key: &str, params: Option<&Params>) -> String {
        let ui_params = params_to_ui(params);
        if let Some(template) = self.messages.lock().unwrap().get(key).cloned() {
            return resolve_template(&template, ui_params.as_ref());
        }
        match self.host_inner() {
            Some(inner) => inner.language.t(key, ui_params.as_ref()),
            None => resolve_template(key, ui_params.as_ref()),
        }
    }

    fn plural(&self, key: &str, count: u64, params: Option<&Params>) -> String {
        let ui_params = params_to_ui(params);
        let intl = self
            .host_inner()
            .map_or("en", |inner| inner.language.intl());
        let category = plural_category(intl, count);
        let primary_key = format!("{key}.{}", plural_category_name(category));
        let fallback_key = format!("{key}.other");

        let template = {
            let messages = self.messages.lock().unwrap();
            messages
                .get(&primary_key)
                .or_else(|| messages.get(&fallback_key))
                .cloned()
        };
        if let Some(template) = template {
            let mut merged = ui_params.unwrap_or_default();
            merged.insert("count".to_owned(), UiI18nParamValue::Number(count as f64));
            return resolve_template(&template, Some(&merged));
        }

        match self.host_inner() {
            Some(inner) => inner.language.plural(key, count, ui_params.as_ref()),
            None => fallback_key,
        }
    }
}

impl ReviewContext for ExtensionInstanceContext {
    fn signal(&self) -> ExtensionAbortSignal {
        self.controller.signal()
    }

    fn add(&self, registry: ReviewRegistryKind, item: ReviewContribution) -> Cleanup {
        let registry_id = match registry {
            ReviewRegistryKind::Lens => "review.lens",
            ReviewRegistryKind::Annotation => "review.annotation",
            ReviewRegistryKind::Action => "review.action",
        };
        let stored = match item {
            ReviewContribution::Lens(lens) => StoredReviewContribution::Lens {
                id: lens.id,
                title: lens.title,
                owner: lens.owner,
                signal: lens.signal,
                has_file: lens.file.is_some(),
                has_hunk: lens.hunk.is_some(),
            },
            ReviewContribution::Annotation(ann) => StoredReviewContribution::Annotation {
                id: ann.id,
                title: ann.title,
                owner: ann.owner,
                signal: ann.signal,
                load: ann.load,
            },
            ReviewContribution::Action(action) => StoredReviewContribution::Action {
                id: action.id,
                title: action.title,
                placement: action.placement,
                icon: action.icon,
                when: action.when,
                run: action.run,
                owner: action.owner,
                signal: action.signal,
            },
        };
        let erased: Arc<dyn Any + Send + Sync> = Arc::new(stored);
        self.add_erased_accessor(registry_id, Arc::new(move || Some(Arc::clone(&erased))))
    }
}

impl Context for ExtensionInstanceContext {
    fn signal(&self) -> &AbortSignal {
        &self.abort_signal
    }

    fn provide_erased(
        &self,
        token: &Token,
        implementation: Arc<dyn Any + Send + Sync>,
    ) -> std::result::Result<Cleanup, String> {
        if token.is_ipc() {
            return Err("Ipcs are provided by an extension's main entry".to_owned());
        }
        if self.is_late() {
            return Ok(Box::new(|| {}));
        }
        let Some(host_inner) = self.host_inner() else {
            return Ok(Box::new(|| {}));
        };

        let token_id = token.id().to_owned();
        let entry_id = host_inner.entry_sequence.fetch_add(1, Ordering::SeqCst) + 1;
        {
            let mut state = host_inner.state.lock().unwrap();
            let generation = *state.generations.get(&token_id).unwrap_or(&0) + 1;
            state.generations.insert(token_id.clone(), generation);
            state.provided.insert(
                token_id.clone(),
                ProvidedEntry {
                    entry_id,
                    value: implementation,
                    generation,
                },
            );
            let version = state.contracts.entry(token_id.clone()).or_insert(0);
            *version += 1;
        }

        // Reconcile dependents waiting on this contract unless currently mid-reconcile
        // (reconcile runs a fixed-point loop after setup returns as well).
        let host = ExtensionHost {
            inner: Arc::clone(&host_inner),
        };
        host.reconcile();

        let host_weak = self.host.clone();
        Ok(self.register_cleanup(Box::new(move || {
            let Some(host_inner) = host_weak.upgrade() else {
                return;
            };
            let removed = {
                let mut state = host_inner.state.lock().unwrap();
                if state
                    .provided
                    .get(&token_id)
                    .is_some_and(|entry| entry.entry_id == entry_id)
                {
                    state.provided.remove(&token_id);
                    let version = state.contracts.entry(token_id.clone()).or_insert(0);
                    *version += 1;
                    true
                } else {
                    false
                }
            };
            if removed {
                let host = ExtensionHost { inner: host_inner };
                host.reconcile();
            }
        })))
    }

    fn layout(&self) -> &dyn Layout {
        self.layout_slot
            .get_or_init(|| {
                let host = self.host_inner().expect("host alive");
                (host.apis.layout)(&self.factory_args())
            })
            .as_ref()
    }

    fn sessions(&self) -> &dyn Sessions {
        self.sessions_slot
            .get_or_init(|| {
                let host = self.host_inner().expect("host alive");
                (host.apis.sessions)(&self.factory_args())
            })
            .as_ref()
    }

    fn screen(&self) -> &dyn Screen {
        self.screen_slot
            .get_or_init(|| {
                let host = self.host_inner().expect("host alive");
                (host.apis.screen)(&self.factory_args())
            })
            .as_ref()
    }

    fn storage(&self) -> &dyn Storage {
        self.storage_slot
            .get_or_init(|| {
                let host = self.host_inner().expect("host alive");
                (host.apis.storage)(&self.factory_args())
            })
            .as_ref()
    }

    fn system(&self) -> &dyn System {
        self.system_slot
            .get_or_init(|| {
                let host = self.host_inner().expect("host alive");
                (host.apis.system)(&self.factory_args())
            })
            .as_ref()
    }

    fn desktop(&self) -> Option<&dyn Desktop> {
        self.desktop_slot
            .get_or_init(|| {
                let host = self.host_inner().expect("host alive");
                (host.apis.desktop)(&self.factory_args())
            })
            .as_deref()
    }

    fn dialogs(&self) -> &dyn Dialogs {
        self.dialogs_slot
            .get_or_init(|| {
                Arc::new(HostDialogs {
                    extension: self.definition.id.clone(),
                    host: self.host.clone(),
                    context: self.self_weak.clone(),
                    register: self.register_fn(),
                })
            })
            .as_ref()
    }

    fn links(&self) -> &dyn Links {
        self.links_slot
            .get_or_init(|| {
                Arc::new(HostLinks {
                    host: self.host.clone(),
                })
            })
            .as_ref()
    }

    fn embeds(&self) -> &Embeds {
        self.embeds_slot.get_or_init(|| {
            let host = self.host_inner().expect("host alive");
            (host.apis.embeds)(&self.factory_args())
        })
    }

    fn build(&self) -> &Build {
        self.build_slot.get_or_init(|| {
            let host = self.host_inner().expect("host alive");
            (host.apis.build)(&self.factory_args())
        })
    }

    fn locale(&self) -> &dyn Locale {
        self.locale_slot
            .get_or_init(|| {
                let host = self.host_inner().expect("host alive");
                (host.apis.locale)(&self.factory_args())
            })
            .as_ref()
    }

    fn appearance(&self) -> &dyn Appearance {
        self.appearance_slot
            .get_or_init(|| {
                let host = self.host_inner().expect("host alive");
                (host.apis.appearance)(&self.factory_args())
            })
            .as_ref()
    }

    fn router(&self) -> &dyn Router {
        self.router_slot
            .get_or_init(|| {
                let host = self.host_inner().expect("host alive");
                (host.apis.router)(&self.factory_args())
            })
            .as_ref()
    }

    fn keybinds(&self) -> &dyn Keybinds {
        self.keybinds_slot
            .get_or_init(|| {
                let host = self.host_inner().expect("host alive");
                (host.apis.keybinds)(&self.factory_args())
            })
            .as_ref()
    }

    fn servers(&self) -> &dyn Servers {
        self.servers_slot
            .get_or_init(|| {
                let host = self.host_inner().expect("host alive");
                (host.apis.servers)(&self.factory_args())
            })
            .as_ref()
    }

    fn workspaces(&self) -> &dyn Workspaces {
        self.workspaces_slot
            .get_or_init(|| {
                let host = self.host_inner().expect("host alive");
                (host.apis.workspaces)(&self.factory_args())
            })
            .as_ref()
    }

    fn review(&self) -> &dyn Review {
        self.review_slot
            .get_or_init(|| {
                let host = self.host_inner().expect("host alive");
                (host.apis.review)(&self.factory_args())
            })
            .as_ref()
    }

    fn as_setup(&self) -> Option<&dyn SetupContext> {
        Some(self)
    }
}

impl SetupContext for ExtensionInstanceContext {
    fn definition(&self) -> &Definition {
        &self.definition
    }

    fn uses(&self) -> &BTreeMap<String, UsedToken> {
        &self.uses
    }

    fn requires(&self) -> &BTreeMap<String, Arc<dyn Any + Send + Sync>> {
        &self.requires
    }

    fn stores(&self) -> &BTreeMap<String, StoreHandle> {
        self.stores.get().unwrap_or(&EMPTY_STORES)
    }
}

// ---------------------------------------------------------------------------
// ExtensionHost core state & engine (`createHost`)
// ---------------------------------------------------------------------------

struct ExtensionInstance {
    instance_id: u64,
    context: Arc<ExtensionInstanceContext>,
    dispose_root: OwnerDispose,
}

impl ExtensionInstance {
    fn dispose(&self) {
        self.context.dispose_cleanups();
        let root = self.dispose_root.clone();
        run_isolated(Box::new(move || root.dispose()));
    }
}

struct HostStateInner {
    entries: HashMap<String, Vec<RegistryEntry>>,
    contracts: HashMap<String, u64>,
    status: HashMap<String, ExtensionStatus>,
    failures: HashMap<String, ExtensionFailure>,
    provided: HashMap<String, ProvidedEntry>,
    generations: HashMap<String, u64>,
    known_ipcs: HashMap<String, Ipc>,
    providers_cache: HashMap<String, Option<String>>,
    replaced: HashMap<String, HostDefinition>,
    loads: HashMap<String, u64>,
    instances: HashMap<String, Arc<ExtensionInstance>>,
    last_req_keys: HashMap<String, RequirementKey>,
    settled_ready: bool,
    disposed: bool,
}

struct HostInner {
    definitions: Vec<HostDefinition>,
    disabled: DisabledAccessor,
    apis: HostApiFactories,
    when_mounted: WhenMountedFn,
    ipc: Option<IpcClientLookupFn>,
    generation: Option<IpcGenerationFn>,
    failed: Option<MainFailedFn>,
    language: LanguageContext,
    dialog: Arc<dyn HostDialogBridge>,
    state: Mutex<HostStateInner>,
    entry_sequence: AtomicU64,
    dialog_sequence: AtomicU64,
    load_sequence: AtomicU64,
    instance_sequence: AtomicU64,
    reconciling: AtomicBool,
    reconcile_needed: AtomicBool,
    in_flight: AtomicUsize,
    idle_notify: Notify,
}

impl HostInner {
    fn latest_locked(&self, state: &HostStateInner, id: &str) -> Option<HostDefinition> {
        state
            .replaced
            .get(id)
            .cloned()
            .or_else(|| {
                self.definitions
                    .iter()
                    .find(|item| item.definition.id == id)
                    .cloned()
            })
    }

    fn provider_of_locked(&self, state: &mut HostStateInner, token_id: &str) -> Option<String> {
        if let Some(cached) = state.providers_cache.get(token_id) {
            return cached.clone();
        }

        let found = self
            .definitions
            .iter()
            .map(|d| state.replaced.get(&d.definition.id).unwrap_or(d))
            .find(|item| {
                item.definition
                    .provides
                    .values()
                    .any(|token| token.id() == token_id)
            })
            .or_else(|| {
                self.definitions
                    .iter()
                    .map(|d| state.replaced.get(&d.definition.id).unwrap_or(d))
                    .find(|item| {
                        let id = &item.definition.id;
                        id == token_id || token_id.starts_with(&format!("{id}."))
                    })
            })
            .map(|item| item.definition.id.clone());

        state
            .providers_cache
            .insert(token_id.to_owned(), found.clone());
        found
    }

    fn absent_locked(
        &self,
        state: &mut HostStateInner,
        token_id: &str,
        generation: u64,
        main: bool,
    ) -> ProviderState {
        let Some(extension) = self.provider_of_locked(state, token_id) else {
            return ProviderState::Inactive(InactiveReason::Disabled);
        };

        if main {
            if (self.disabled)().is_some_and(|set| set.contains(&extension)) {
                return ProviderState::Inactive(InactiveReason::Disabled);
            }
            if self.failed.as_ref().is_some_and(|f| f(&extension)) {
                return ProviderState::Inactive(InactiveReason::Failed);
            }
        } else {
            match state.status.get(&extension).copied() {
                Some(ExtensionStatus::Disabled) => {
                    return ProviderState::Inactive(InactiveReason::Disabled);
                }
                Some(ExtensionStatus::Failed) => {
                    return ProviderState::Inactive(InactiveReason::Failed);
                }
                Some(ExtensionStatus::Blocked) => {
                    return ProviderState::Inactive(InactiveReason::Blocked);
                }
                // A renderer provider that is up but does not provide the token (e.g. on this platform) is not coming.
                Some(ExtensionStatus::Active) => {
                    return ProviderState::Inactive(InactiveReason::Disabled);
                }
                Some(ExtensionStatus::Loading) | None => {}
            }
        }

        if generation > 0 {
            ProviderState::Inactive(InactiveReason::Restarting)
        } else {
            ProviderState::Pending
        }
    }

    fn resolve_ipc_locked(&self, state: &HostStateInner, token: &Token) -> Option<Ipc> {
        match token {
            Token::Ipc(ipc) => Some(ipc.clone()),
            Token::IpcRef(r) => state.known_ipcs.get(&r.id).cloned(),
            Token::Contract { .. } => None,
        }
    }

    fn provider_state_locked(&self, state: &mut HostStateInner, token: &Token) -> ProviderState {
        match token {
            Token::Contract { id } => {
                if let Some(entry) = state.provided.get(id) {
                    return ProviderState::Active {
                        generation: entry.generation,
                    };
                }
                let generation = state.generations.get(id).copied().unwrap_or(0);
                self.absent_locked(state, id, generation, false)
            }
            Token::Ipc(_) | Token::IpcRef(_) => {
                let Some(ref ipc_lookup) = self.ipc else {
                    return ProviderState::Inactive(InactiveReason::Disabled);
                };
                let full = self.resolve_ipc_locked(state, token);
                let client = full.as_ref().and_then(|f| ipc_lookup(f));
                if full.is_none() || client.is_none() {
                    let generation = full
                        .as_ref()
                        .and_then(|f| self.generation.as_ref().map(|g| g(f) as u64))
                        .unwrap_or(0);
                    return self.absent_locked(state, token.id(), generation, true);
                }
                let generation = full
                    .as_ref()
                    .and_then(|f| self.generation.as_ref().map(|g| g(f) as u64))
                    .unwrap_or(1);
                ProviderState::Active { generation }
            }
        }
    }

    fn contract_live(&self, token_id: &str) -> Live<Arc<dyn Any + Send + Sync>> {
        let mut state = self.state.lock().unwrap();
        if let Some(entry) = state.provided.get(token_id) {
            return Live::Active {
                value: Arc::clone(&entry.value),
                generation: entry.generation,
            };
        }
        let generation = state.generations.get(token_id).copied().unwrap_or(0);
        match self.absent_locked(&mut state, token_id, generation, false) {
            ProviderState::Pending => Live::Pending,
            ProviderState::Inactive(reason) => Live::inactive(reason),
            ProviderState::Active { .. } => Live::Pending,
        }
    }

    fn ipc_live(&self, token: &Token) -> Live<IpcClientHandle> {
        let Some(ref ipc_lookup) = self.ipc else {
            return Live::inactive(InactiveReason::Disabled);
        };
        let mut state = self.state.lock().unwrap();
        let full = self.resolve_ipc_locked(&state, token);
        let client = full.as_ref().and_then(|f| ipc_lookup(f));
        match (full, client) {
            (Some(full), Some(client)) => {
                let generation = self
                    .generation
                    .as_ref()
                    .map_or(1, |gen_fn| gen_fn(&full) as u64);
                Live::Active {
                    value: client,
                    generation,
                }
            }
            (full, _) => {
                let generation = full
                    .as_ref()
                    .and_then(|f| self.generation.as_ref().map(|g| g(f) as u64))
                    .unwrap_or(0);
                match self.absent_locked(&mut state, token.id(), generation, true) {
                    ProviderState::Pending => Live::Pending,
                    ProviderState::Inactive(reason) => Live::inactive(reason),
                    ProviderState::Active { .. } => Live::Pending,
                }
            }
        }
    }

    fn learn_token_locked(state: &mut HostStateInner, token: &Token) -> bool {
        if let Token::Ipc(ipc) = token
            && !state.known_ipcs.contains_key(&ipc.id)
        {
            state.known_ipcs.insert(ipc.id.clone(), ipc.clone());
            return true;
        }
        false
    }

    fn requirement_key_locked(
        &self,
        state: &mut HostStateInner,
        definition: &Definition,
    ) -> RequirementKey {
        let mut generations = Vec::with_capacity(definition.requires.len());
        let mut any_blocked = false;
        let mut all_active = true;
        for token in definition.requires.values() {
            let provider = self.provider_state_locked(state, token);
            match provider {
                ProviderState::Active { generation } => generations.push(generation),
                other => {
                    all_active = false;
                    if is_blocked(other) {
                        any_blocked = true;
                    }
                }
            }
        }
        if all_active {
            RequirementKey::Active(generations)
        } else if any_blocked {
            RequirementKey::Blocked
        } else {
            RequirementKey::Pending
        }
    }
}

/// Extension runtime host returned by [`create_host`] and exposed by [`ExtensionHostProvider`].
#[derive(Clone)]
pub struct ExtensionHost {
    inner: Arc<HostInner>,
}

impl ExtensionHost {
    /// Returns the monotonic startup gate: once every renderer extension has settled
    /// (active, failed, disabled, or blocked on an unavailable hard dependency), stays `true`.
    pub fn ready(&self) -> bool {
        let mut state = self.inner.state.lock().unwrap();
        if state.settled_ready {
            return true;
        }
        if (self.inner.disabled)().is_none() {
            return false;
        }

        let all_settled = self.inner.definitions.iter().all(|base| {
            let def = state
                .replaced
                .get(&base.definition.id)
                .unwrap_or(base)
                .clone();
            if def.renderer.is_none() {
                return true;
            }
            if matches!(
                state.status.get(&def.definition.id),
                Some(
                    ExtensionStatus::Active
                        | ExtensionStatus::Failed
                        | ExtensionStatus::Disabled
                        | ExtensionStatus::Blocked
                )
            ) {
                return true;
            }
            def.definition
                .requires
                .values()
                .any(|token| is_blocked(self.inner.provider_state_locked(&mut state, token)))
        });

        if all_settled {
            state.settled_ready = true;
        }
        all_settled
    }

    /// Returns a snapshot of `status`, `failures`, and `contracts` versions (`host.state`).
    pub fn state(&self) -> HostStateSnapshot {
        let state = self.inner.state.lock().unwrap();
        HostStateSnapshot {
            contracts: state.contracts.clone(),
            status: state.status.clone(),
            failures: state.failures.clone(),
        }
    }

    /// Returns the current [`ExtensionStatus`] of extension `id`.
    pub fn status(&self, id: &str) -> Option<ExtensionStatus> {
        self.inner.state.lock().unwrap().status.get(id).copied()
    }

    /// Returns the last [`ExtensionFailure`] recorded for extension `id`.
    pub fn failure(&self, id: &str) -> Option<ExtensionFailure> {
        self.inner.state.lock().unwrap().failures.get(id).cloned()
    }

    /// Returns the current version counter of contract `token_id`.
    pub fn contract_version(&self, token_id: &str) -> u64 {
        self.inner
            .state
            .lock()
            .unwrap()
            .contracts
            .get(token_id)
            .copied()
            .unwrap_or(0)
    }

    /// Returns all active contributed items for `registry`, preserving contribution order (`host.items`).
    pub fn items<T: Clone + Send + Sync + 'static>(&self, registry: &Registry<T>) -> Vec<Item<T>> {
        let entries = {
            let state = self.inner.state.lock().unwrap();
            state.entries.get(&registry.id).cloned().unwrap_or_default()
        };
        entries
            .into_iter()
            .filter_map(|entry| {
                let raw = (entry.value)()?;
                let value = raw.downcast_ref::<T>()?.clone();
                Some(Item {
                    key: entry.key,
                    extension: entry.extension,
                    value,
                })
            })
            .collect()
    }

    /// Returns all active contributed values for `registry` (`host.list`).
    pub fn list<T: Clone + Send + Sync + 'static>(&self, registry: &Registry<T>) -> Vec<T> {
        self.items(registry)
            .into_iter()
            .map(|item| item.value)
            .collect()
    }

    /// Returns the host's [`Links`] router.
    pub fn links(&self) -> Arc<dyn Links> {
        Arc::new(HostLinks {
            host: Arc::downgrade(&self.inner),
        })
    }

    /// Returns the latest manifest definitions (`host.definitions()`).
    pub fn definitions(&self) -> Vec<Definition> {
        let state = self.inner.state.lock().unwrap();
        self.inner
            .definitions
            .iter()
            .map(|item| {
                state
                    .replaced
                    .get(&item.definition.id)
                    .unwrap_or(item)
                    .definition
                    .clone()
            })
            .collect()
    }

    /// Returns the active [`ExtensionInstanceContext`] for extension `id`, if running (`host.context(id)`).
    pub fn context(&self, id: &str) -> Option<Arc<ExtensionInstanceContext>> {
        self.inner
            .state
            .lock()
            .unwrap()
            .instances
            .get(id)
            .map(|inst| Arc::clone(&inst.context))
    }

    /// Returns contributed [`SettingsPageItem`] rows compatible with `settings_pages.rs`.
    pub fn settings_page_items(&self) -> Vec<SettingsPageItem> {
        self.items(&SETTINGS_PAGE_REGISTRY)
            .into_iter()
            .map(|item: Item<SettingsPage>| SettingsPageItem {
                key: item.key,
                extension: item.extension,
                value: item.value,
            })
            .collect()
    }

    /// Returns contributed [`PanelProviderItem`] rows compatible with `panel_keys.rs`.
    pub fn panel_provider_items(&self) -> Vec<PanelProviderItem> {
        self.items(&PANEL_REGISTRY)
            .into_iter()
            .map(|item: Item<Panel>| PanelProviderItem {
                extension: item.extension,
                value: item.value,
            })
            .collect()
    }

    /// Records a failure for extension `id`. A `"setup"` failure sets status to [`ExtensionStatus::Failed`];
    /// a `"render"` failure keeps the extension and its other contributions active (`host.fail`).
    pub fn fail(&self, id: &str, error: impl Into<String>, phase: ExtensionFailurePhase) {
        let error = error.into();
        {
            let mut state = self.inner.state.lock().unwrap();
            if phase == ExtensionFailurePhase::Setup {
                state.status.insert(id.to_owned(), ExtensionStatus::Failed);
            }
            state
                .failures
                .insert(id.to_owned(), ExtensionFailure { phase, error });
        }
        if phase == ExtensionFailurePhase::Setup {
            self.reconcile();
        }
    }

    /// Starts loading every active extension's declared session stores for a mounted session (`host.preload`).
    pub fn preload(&self, session: &ContextSessionRef) {
        let live = context_session_to_live(session);
        self.preload_live(&live);
    }

    /// Preloads declared session stores using an SDK [`SdkMountedSession`] handle.
    pub fn preload_mounted(&self, session: &SdkMountedSession) {
        let live = mounted_session_to_live(session);
        self.preload_live(&live);
    }

    /// Preloads declared session stores using a [`LiveSessionRef`].
    pub fn preload_live(&self, session: &LiveSessionRef) {
        let instances: Vec<Arc<ExtensionInstance>> = self
            .inner
            .state
            .lock()
            .unwrap()
            .instances
            .values()
            .cloned()
            .collect();
        for instance in instances {
            instance.context.preload_live(session);
        }
    }

    /// Replaces (optionally) and reloads extension `id`, clearing its previous failure (`host.reload`).
    pub fn reload(&self, id: &str, next: Option<HostDefinition>) {
        let definition = {
            let mut state = self.inner.state.lock().unwrap();
            match next {
                Some(replacement) => {
                    state.replaced.insert(id.to_owned(), replacement.clone());
                    state.providers_cache.clear();
                    Some(replacement)
                }
                None => self.inner.latest_locked(&state, id),
            }
        };

        let Some(definition) = definition else {
            return;
        };

        self.deactivate(id);
        self.inner.state.lock().unwrap().failures.remove(id);
        self.activate(definition);
        self.reconcile();
    }

    /// Teaches the host a full [`Ipc`] token (resolving any `Ipc.ref` with the same id).
    pub fn learn_ipc(&self, ipc: Ipc) {
        let learned = {
            let mut state = self.inner.state.lock().unwrap();
            HostInner::learn_token_locked(&mut state, &Token::Ipc(ipc))
        };
        if learned {
            self.reconcile();
        }
    }

    /// Checked helper resolving an `Ipc.ref` id with its full [`Ipc`] token.
    pub fn resolve_ipc_ref(&self, ref_id: &str, full: Ipc) -> std::result::Result<(), String> {
        if full.id != ref_id {
            return Err(format!(
                "Ipc \"{}\" does not resolve the reference \"{ref_id}\"",
                full.id
            ));
        }
        self.learn_ipc(full);
        Ok(())
    }

    /// Notifies the host that external reactive inputs (`disabled`, main-process `ipc`, `generation`,
    /// or `failed`) changed and drives extension lifecycle transitions to a fixed point.
    pub fn notify_ipc_changed(&self) {
        self.reconcile();
    }

    /// Reloads message catalogs for all currently active instances for the current language locale.
    pub async fn refresh_locale(&self) {
        let locale = self.inner.language.locale();
        let instances: Vec<Arc<ExtensionInstance>> = self
            .inner
            .state
            .lock()
            .unwrap()
            .instances
            .values()
            .cloned()
            .collect();
        for instance in instances {
            let loaded = load_messages(instance.context.definition.i18n.as_ref(), locale).await;
            instance.context.set_messages(loaded);
        }
    }

    /// Waits until all in-flight asynchronous extension activations (and any cascading
    /// dependent activations they trigger) have finished.
    pub async fn flush(&self) {
        loop {
            let notified = self.inner.idle_notify.notified();
            if self.inner.in_flight.load(Ordering::SeqCst) == 0 {
                return;
            }
            notified.await;
        }
    }

    /// Disposes the host: prevents any in-flight loads from creating roots and deactivates all instances.
    pub fn dispose(&self) {
        let ids: Vec<String> = {
            let mut state = self.inner.state.lock().unwrap();
            state.disposed = true;
            state.loads.clear();
            state.instances.keys().cloned().collect()
        };
        for id in ids {
            self.deactivate(&id);
        }
    }

    /// Evaluates disabled preferences and `requires` dependency watchers until stable.
    pub fn reconcile(&self) {
        if self
            .inner
            .reconciling
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            self.inner.reconcile_needed.store(true, Ordering::SeqCst);
            return;
        }

        loop {
            self.inner.reconcile_needed.store(false, Ordering::SeqCst);
            self.reconcile_pass();
            if !self.inner.reconcile_needed.load(Ordering::SeqCst) {
                break;
            }
        }

        self.inner.reconciling.store(false, Ordering::SeqCst);
    }

    fn reconcile_pass(&self) {
        let disabled = (self.inner.disabled)();
        let Some(disabled_set) = disabled else {
            return;
        };

        // 1. Publish every disabled status before starting enabled entries, so declaration order
        // cannot leave a hard-dependency chain loading forever.
        let mut to_disable = Vec::new();
        {
            let mut state = self.inner.state.lock().unwrap();
            if state.disposed {
                return;
            }
            for base in &self.inner.definitions {
                let id = &base.definition.id;
                if disabled_set.contains(id) {
                    if state.instances.contains_key(id) || state.loads.contains_key(id) {
                        to_disable.push(id.clone());
                    }
                    state.status.insert(id.clone(), ExtensionStatus::Disabled);
                }
            }
        }
        for id in to_disable {
            self.deactivate_without_reconcile(&id);
        }

        // 2. Run requirement watchers for definitions that declare `requires`.
        #[allow(clippy::large_enum_variant)]
        enum ReqAction {
            SetStatus(String, ExtensionStatus),
            Activate(String, HostDefinition),
        }
        let mut req_actions: Vec<ReqAction> = Vec::new();
        {
            let mut state = self.inner.state.lock().unwrap();
            if state.disposed {
                return;
            }
            for base in &self.inner.definitions {
                let def = state
                    .replaced
                    .get(&base.definition.id)
                    .unwrap_or(base)
                    .clone();
                if def.definition.requires.is_empty() {
                    continue;
                }
                let id = def.definition.id.clone();
                let next_key = self
                    .inner
                    .requirement_key_locked(&mut state, &def.definition);
                let changed = state.last_req_keys.get(&id) != Some(&next_key);
                if !changed {
                    continue;
                }
                state.last_req_keys.insert(id.clone(), next_key.clone());

                if disabled_set.contains(&id) {
                    continue;
                }
                match next_key {
                    RequirementKey::Pending => {
                        req_actions.push(ReqAction::SetStatus(id, ExtensionStatus::Loading));
                    }
                    RequirementKey::Blocked => {
                        req_actions.push(ReqAction::SetStatus(id, ExtensionStatus::Blocked));
                    }
                    RequirementKey::Active(_) => {
                        req_actions.push(ReqAction::Activate(id, def));
                    }
                }
            }
        }

        if !req_actions.is_empty() {
            self.inner.reconcile_needed.store(true, Ordering::SeqCst);
        }
        for action in req_actions {
            match action {
                ReqAction::SetStatus(id, status) => {
                    self.deactivate_without_reconcile(&id);
                    self.inner.state.lock().unwrap().status.insert(id, status);
                }
                ReqAction::Activate(id, def) => {
                    self.deactivate_without_reconcile(&id);
                    self.activate(def);
                }
            }
        }

        // 3. Activate any enabled definitions that are neither active nor loading (and not already failed/blocked).
        let mut to_activate = Vec::new();
        {
            let mut state = self.inner.state.lock().unwrap();
            if state.disposed {
                return;
            }
            for base in &self.inner.definitions {
                let def = state
                    .replaced
                    .get(&base.definition.id)
                    .unwrap_or(base)
                    .clone();
                let id = &def.definition.id;
                if disabled_set.contains(id) {
                    continue;
                }
                let status = state.status.get(id).copied();
                if state.instances.contains_key(id)
                    || state.loads.contains_key(id)
                    || matches!(
                        status,
                        Some(
                            ExtensionStatus::Loading
                                | ExtensionStatus::Active
                                | ExtensionStatus::Failed
                        )
                    )
                {
                    continue;
                }
                // For blocked extensions, only re-attempt when requirements are now satisfied
                // (or when transitioning from Disabled -> enabled).
                if status == Some(ExtensionStatus::Blocked) {
                    let key = self
                        .inner
                        .requirement_key_locked(&mut state, &def.definition);
                    if !matches!(key, RequirementKey::Active(_)) {
                        continue;
                    }
                }
                to_activate.push(def);
            }
        }

        for def in to_activate {
            self.activate(def);
        }
    }

    fn deactivate(&self, id: &str) {
        self.deactivate_without_reconcile(id);
        self.reconcile();
    }

    fn deactivate_without_reconcile(&self, id: &str) {
        let instance = {
            let mut state = self.inner.state.lock().unwrap();
            state.loads.remove(id);
            state.instances.remove(id)
        };
        if let Some(instance) = instance {
            instance.dispose();
            self.inner.reconcile_needed.store(true, Ordering::SeqCst);
        }
    }

    fn activate(&self, host_def: HostDefinition) {
        let Some(renderer) = host_def.renderer.clone() else {
            return;
        };
        let id = host_def.definition.id.clone();

        // A disabled extension stays disabled; before the list loads nothing activates.
        let disabled = (self.inner.disabled)();
        if disabled.is_none_or(|set| set.contains(&id)) {
            return;
        }

        let attempt_id = {
            let mut state = self.inner.state.lock().unwrap();
            if state.disposed {
                return;
            }
            let req_key = self
                .inner
                .requirement_key_locked(&mut state, &host_def.definition);
            state.last_req_keys.insert(id.clone(), req_key.clone());
            match req_key {
                RequirementKey::Blocked => {
                    state.status.insert(id, ExtensionStatus::Blocked);
                    self.inner.reconcile_needed.store(true, Ordering::SeqCst);
                    return;
                }
                RequirementKey::Pending => {
                    state.status.insert(id, ExtensionStatus::Loading);
                    return;
                }
                RequirementKey::Active(_) => {
                    state.status.insert(id.clone(), ExtensionStatus::Loading);
                }
            }
            let attempt = self.inner.load_sequence.fetch_add(1, Ordering::SeqCst) + 1;
            state.loads.insert(id.clone(), attempt);
            attempt
        };

        let locale = self.inner.language.locale();
        let sync_catalog = catalog_is_sync(host_def.definition.i18n.as_ref(), locale);

        if let RendererEntry::Sync(ref setup_fn) = renderer
            && sync_catalog
        {
            let messages = load_messages_sync(host_def.definition.i18n.as_ref(), locale);
            self.finish_load(host_def.definition, attempt_id, Ok(Arc::clone(setup_fn)), messages);
            return;
        }

        // Async load path (async renderer bundle or lazy locale catalog).
        let host = self.clone();
        let def = host_def.definition;
        let locale_owned = locale.to_owned();
        self.inner.in_flight.fetch_add(1, Ordering::SeqCst);

        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            rt.spawn(async move {
                let load_result = match renderer {
                    RendererEntry::Sync(setup) => Ok(setup),
                    RendererEntry::Async(loader) => loader().await,
                };
                let messages = load_messages(def.i18n.as_ref(), &locale_owned).await;
                host.finish_load(def, attempt_id, load_result, messages);
                if host.inner.in_flight.fetch_sub(1, Ordering::SeqCst) == 1 {
                    host.inner.idle_notify.notify_waiters();
                }
            });
        } else {
            // No Tokio runtime active: fail gracefully if async loader cannot be polled.
            if let RendererEntry::Sync(setup) = renderer {
                let messages = load_messages_sync(def.i18n.as_ref(), &locale_owned);
                self.finish_load(def, attempt_id, Ok(setup), messages);
            }
            if self.inner.in_flight.fetch_sub(1, Ordering::SeqCst) == 1 {
                self.inner.idle_notify.notify_waiters();
            }
        }
    }

    fn finish_load(
        &self,
        definition: Definition,
        attempt_id: u64,
        load_result: std::result::Result<ExtensionSetupFn, String>,
        messages: Messages,
    ) {
        let id = definition.id.clone();

        {
            let mut state = self.inner.state.lock().unwrap();
            if state.loads.get(&id).copied() != Some(attempt_id) {
                return;
            }
            state.loads.remove(&id);
            if state.disposed || state.instances.contains_key(&id) {
                return;
            }
        }

        let setup_fn = match load_result {
            Ok(setup) => setup,
            Err(cause) => {
                self.fail(&id, cause, ExtensionFailurePhase::Setup);
                return;
            }
        };

        let instance = self.create_instance(definition, messages);
        let instance_id = instance.instance_id;

        {
            let mut state = self.inner.state.lock().unwrap();
            if state.disposed || state.instances.contains_key(&id) {
                drop(state);
                instance.dispose();
                return;
            }
            state.instances.insert(id.clone(), Arc::clone(&instance));
        }

        let pending_globals = instance.context.prepare();
        let all_ready = pending_globals.iter().all(PersistedHandle::ready);
        if all_ready {
            self.run_setup(&id, &instance, instance_id, setup_fn);
            return;
        }

        // Wait for async global stores to hydrate before running setup.
        let host = self.clone();
        let id_owned = id;
        self.inner.in_flight.fetch_add(1, Ordering::SeqCst);
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            rt.spawn(async move {
                let mut err: Option<String> = None;
                for handle in &pending_globals {
                    if let Err(cause) = when_loaded(handle).await {
                        err = Some(cause);
                        break;
                    }
                }
                match err {
                    Some(cause) => host.crash_instance(&id_owned, instance_id, cause),
                    None => host.run_setup(&id_owned, &instance, instance_id, setup_fn),
                }
                if host.inner.in_flight.fetch_sub(1, Ordering::SeqCst) == 1 {
                    host.inner.idle_notify.notify_waiters();
                }
            });
        } else {
            self.run_setup(&id_owned, &instance, instance_id, setup_fn);
            if self.inner.in_flight.fetch_sub(1, Ordering::SeqCst) == 1 {
                self.inner.idle_notify.notify_waiters();
            }
        }
    }

    fn run_setup(
        &self,
        id: &str,
        instance: &Arc<ExtensionInstance>,
        instance_id: u64,
        setup_fn: ExtensionSetupFn,
    ) {
        let is_current = self
            .inner
            .state
            .lock()
            .unwrap()
            .instances
            .get(id)
            .is_some_and(|inst| inst.instance_id == instance_id);
        if !is_current {
            return;
        }

        let ctx = Arc::clone(&instance.context);
        let ctx_for_provider: Arc<dyn Context> = Arc::clone(&ctx) as Arc<dyn Context>;
        let outcome = run_with_owner(ctx.root_owner.as_ref(), || {
            ExtensionContext::provide(ctx_for_provider, || {
                catch_unwind(AssertUnwindSafe(|| setup_fn(&ctx)))
            })
        });

        match outcome {
            Ok(Ok(())) => {
                let still_current = {
                    let mut state = self.inner.state.lock().unwrap();
                    if state
                        .instances
                        .get(id)
                        .is_some_and(|inst| inst.instance_id == instance_id)
                    {
                        state.status.insert(id.to_owned(), ExtensionStatus::Active);
                        true
                    } else {
                        false
                    }
                };
                if still_current {
                    self.reconcile();
                }
            }
            Ok(Err(cause)) => self.crash_instance(id, instance_id, cause),
            Err(payload) => self.crash_instance(id, instance_id, panic_message(payload)),
        }
    }

    fn crash_instance(&self, id: &str, instance_id: u64, cause: String) {
        let is_current = self
            .inner
            .state
            .lock()
            .unwrap()
            .instances
            .get(id)
            .is_some_and(|inst| inst.instance_id == instance_id);
        if !is_current {
            return;
        }
        self.deactivate_without_reconcile(id);
        self.fail(id, cause, ExtensionFailurePhase::Setup);
    }

    fn create_instance(&self, definition: Definition, messages: Messages) -> Arc<ExtensionInstance> {
        let usable = Extension::usable(&definition);
        {
            let mut state = self.inner.state.lock().unwrap();
            for token in usable.values().chain(definition.requires.values()) {
                HostInner::learn_token_locked(&mut state, token);
            }
        }

        // Build `uses` map (provides merged with uses; IpcRef gets LazyIpcAccessor).
        let mut uses_map = BTreeMap::new();
        for (name, token) in usable {
            let used = self.build_used_token(token);
            uses_map.insert(name, used);
        }

        // Capture active `requires` values right before setup runs.
        let mut requires_map = BTreeMap::new();
        for (name, token) in &definition.requires {
            let active_val: Option<Arc<dyn Any + Send + Sync>> = match token {
                Token::Contract { id } => match self.inner.contract_live(id) {
                    Live::Active { value, .. } => Some(value),
                    _ => None,
                },
                Token::Ipc(_) | Token::IpcRef(_) => match self.inner.ipc_live(token) {
                    Live::Active { value, .. } => Some(Arc::new(value)),
                    _ => None,
                },
            };
            if let Some(val) = active_val {
                requires_map.insert(name.clone(), val);
            }
        }

        let host_weak = Arc::downgrade(&self.inner);
        let instance_id = self
            .inner
            .instance_sequence
            .fetch_add(1, Ordering::SeqCst)
            + 1;

        let (context, dispose_root) = create_root(|dispose| {
            let root_owner = get_owner();
            let root_owner_id = current_owner_id();
            let controller = ExtensionAbortController::new();
            let abort_signal = controller.signal().abort_signal();

            let ctx = Arc::new_cyclic(|self_weak| ExtensionInstanceContext {
                self_weak: self_weak.clone(),
                host: host_weak,
                definition,
                root_owner,
                root_owner_id,
                controller,
                abort_signal,
                cleanups: Mutex::new(Vec::new()),
                next_cleanup_id: AtomicU64::new(0),
                messages: Mutex::new(messages),
                uses: uses_map,
                requires: requires_map,
                stores: OnceLock::new(),
                session_stores: Mutex::new(Vec::new()),
                register_fn: OnceLock::new(),
                review_slot: OnceLock::new(),
                storage_slot: OnceLock::new(),
                system_slot: OnceLock::new(),
                desktop_slot: OnceLock::new(),
                build_slot: OnceLock::new(),
                locale_slot: OnceLock::new(),
                appearance_slot: OnceLock::new(),
                router_slot: OnceLock::new(),
                keybinds_slot: OnceLock::new(),
                servers_slot: OnceLock::new(),
                workspaces_slot: OnceLock::new(),
                sessions_slot: OnceLock::new(),
                screen_slot: OnceLock::new(),
                layout_slot: OnceLock::new(),
                embeds_slot: OnceLock::new(),
                links_slot: OnceLock::new(),
                dialogs_slot: OnceLock::new(),
            });

            (ctx, dispose)
        });

        Arc::new(ExtensionInstance {
            instance_id,
            context,
            dispose_root,
        })
    }

    fn build_used_token(&self, token: Token) -> UsedToken {
        match token {
            Token::Contract { id } => {
                let host_weak = Arc::downgrade(&self.inner);
                UsedToken::Live(Live::accessor(move || match host_weak.upgrade() {
                    Some(inner) => inner.contract_live(&id),
                    None => Live::inactive(InactiveReason::Disabled),
                }))
            }
            Token::Ipc(ipc) => {
                let host_weak = Arc::downgrade(&self.inner);
                let tok = Token::Ipc(ipc);
                UsedToken::Live(Live::accessor(move || match host_weak.upgrade() {
                    Some(inner) => match inner.ipc_live(&tok) {
                        Live::Active { value, generation } => Live::Active {
                            value: Arc::new(value) as Arc<dyn Any + Send + Sync>,
                            generation,
                        },
                        Live::Pending => Live::Pending,
                        Live::Inactive { reason } => Live::Inactive { reason },
                    },
                    None => Live::inactive(InactiveReason::Disabled),
                }))
            }
            Token::IpcRef(ipc_ref) => {
                let expected_id = ipc_ref.id.clone();
                let tok = Token::IpcRef(ipc_ref);
                let host_weak = Arc::downgrade(&self.inner);
                let accessor: LiveAccessor<IpcClient> =
                    Live::accessor(move || match host_weak.upgrade() {
                        Some(inner) => inner.ipc_live(&tok),
                        None => Live::inactive(InactiveReason::Disabled),
                    });

                let accessor_for_load = accessor.clone();
                let host_weak_load = Arc::downgrade(&self.inner);
                let loader = Arc::new(move |full: Ipc| {
                    assert!(
                        full.id == expected_id,
                        "Ipc \"{}\" does not resolve the reference \"{expected_id}\"",
                        full.id
                    );
                    if let Some(inner) = host_weak_load.upgrade() {
                        ExtensionHost { inner }.learn_ipc(full);
                    }
                    accessor_for_load.clone()
                });
                UsedToken::IpcRef(LazyIpcAccessor::new(accessor, loader))
            }
        }
    }
}

impl ProjectMenuHost for ExtensionHost {
    fn list_menu_items(&self) -> Vec<MenuItem> {
        self.list(&MENU_ITEM_REGISTRY)
    }
}

/// Creates and starts the window's extension host (`createHost`).
/// When called inside [`crate::runtime::extension::host_apis::create_root`], disposes with the owner.
pub fn create_host(input: HostInput) -> ExtensionHost {
    let inner = Arc::new(HostInner {
        definitions: input.definitions,
        disabled: input.disabled,
        apis: input.apis,
        when_mounted: input.when_mounted,
        ipc: input.ipc,
        generation: input.generation,
        failed: input.failed,
        language: input.language,
        dialog: input.dialog,
        state: Mutex::new(HostStateInner {
            entries: HashMap::new(),
            contracts: HashMap::new(),
            status: HashMap::new(),
            failures: HashMap::new(),
            provided: HashMap::new(),
            generations: HashMap::new(),
            known_ipcs: HashMap::new(),
            providers_cache: HashMap::new(),
            replaced: HashMap::new(),
            loads: HashMap::new(),
            instances: HashMap::new(),
            last_req_keys: HashMap::new(),
            settled_ready: false,
            disposed: false,
        }),
        entry_sequence: AtomicU64::new(0),
        dialog_sequence: AtomicU64::new(0),
        load_sequence: AtomicU64::new(0),
        instance_sequence: AtomicU64::new(0),
        reconciling: AtomicBool::new(false),
        reconcile_needed: AtomicBool::new(false),
        in_flight: AtomicUsize::new(0),
        idle_notify: Notify::new(),
    });

    let host = ExtensionHost { inner };
    host.reconcile();

    if crate::runtime::extension::host_apis::has_owner() {
        let cleanup_host = host.clone();
        on_cleanup(move || cleanup_host.dispose());
    }

    host
}

// ---------------------------------------------------------------------------
// ExtensionHostProvider & useExtensionHost context
// ---------------------------------------------------------------------------

thread_local! {
    static CURRENT_HOST: RefCell<Option<ExtensionHost>> = const { RefCell::new(None) };
}

struct HostScopeGuard {
    previous: Option<ExtensionHost>,
}

impl Drop for HostScopeGuard {
    fn drop(&mut self) {
        CURRENT_HOST.with(|slot| {
            *slot.borrow_mut() = self.previous.take();
        });
    }
}

/// Headless provider carrying an optional [`ExtensionHost`] (`ExtensionHostProvider`).
#[derive(Clone, Default)]
pub struct ExtensionHostProvider {
    value: Option<ExtensionHost>,
}

impl ExtensionHostProvider {
    pub fn new(input: HostInput) -> Self {
        Self {
            value: Some(create_host(input)),
        }
    }

    pub fn from_host(host: ExtensionHost) -> Self {
        Self { value: Some(host) }
    }

    pub fn host(&self) -> Option<&ExtensionHost> {
        self.value.as_ref()
    }
}

/// Reads the host from [`ExtensionHostProvider`], failing with
/// `"Extension host is unavailable"` when absent (`useExtensionHost`).
pub fn use_extension_host(provider: &ExtensionHostProvider) -> Result<ExtensionHost> {
    match &provider.value {
        Some(host) => Ok(host.clone()),
        None => bail!("{UNAVAILABLE_MESSAGE}"),
    }
}

/// Runs `body` with `host` installed as the ambient extension host provider, restoring
/// any outer host on exit.
pub fn with_extension_host<R>(host: Option<ExtensionHost>, body: impl FnOnce() -> R) -> R {
    let previous = CURRENT_HOST.with(|slot| std::mem::replace(&mut *slot.borrow_mut(), host));
    let _guard = HostScopeGuard { previous };
    body()
}

/// Reads the ambient [`ExtensionHost`] installed by [`with_extension_host`],
/// failing with `"Extension host is unavailable"` when none is active.
pub fn current_extension_host() -> Result<ExtensionHost> {
    CURRENT_HOST.with(|slot| match slot.borrow().as_ref() {
        Some(value) => Ok(value.clone()),
        None => bail!("{UNAVAILABLE_MESSAGE}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::bridge::{
        BoxFuture, Bridge, BridgeCallRequest, BridgeListener, BridgeMessage, BridgeUnsubscribe,
        SubscribeReply,
    };
    use crate::gui_extensions::sdk::core::{MainStoreFrom, Store};
    use crate::gui_extensions::sdk::registries::{ProjectMenuItem, SettingsAvailability};
    use crate::gui_extensions::sdk::solid::{LifetimeState, use_extension};
    use crate::gui_extensions::sdk::{IpcSpec, context::require_as};
    use crate::runtime::extension::host_apis::{
        HostApisEnv, create_host_apis, create_host_apis_with_env,
    };
    use crate::runtime::extension::ipc::create_ipc_clients;
    use crate::runtime::extension::projects::use_project_menu_items;
    use crate::runtime::extension::settings_pages::create_settings_pages;
    use crate::runtime::persistence::storage::{MemoryKvStorage, PersistencePlatformHost};
    use crate::runtime::platform::platform::PlatformKind;
    use crate::schema::location::Ref as LocationRef;
    use crate::schema::schema::AbsolutePath;
    use serde_json::json;
    use std::sync::atomic::AtomicUsize;
    use tokio::sync::oneshot;

    fn make_host_input(
        definitions: Vec<HostDefinition>,
        disabled: DisabledAccessor,
        apis: &crate::runtime::extension::host_apis::HostApis,
        dialog: Arc<HeadlessDialogStack>,
    ) -> HostInput {
        HostInput {
            definitions,
            disabled,
            apis: apis.factories(),
            when_mounted: apis.when_mounted_fn(),
            ipc: None,
            generation: None,
            failed: None,
            language: LanguageContext::default(),
            dialog,
        }
    }

    fn disabled_signal(
        initial: Option<HashSet<String>>,
    ) -> (Arc<Mutex<Option<HashSet<String>>>>, DisabledAccessor) {
        let cell = Arc::new(Mutex::new(initial));
        let cell_ref = Arc::clone(&cell);
        let accessor: DisabledAccessor = Arc::new(move || cell_ref.lock().unwrap().clone());
        (cell, accessor)
    }

    #[test]
    fn activates_extensions_provides_contracts_and_cleans_up_in_reverse_order() {
        let apis = create_host_apis(false);
        let dialog = Arc::new(HeadlessDialogStack::new());
        let (disabled_cell, disabled) = disabled_signal(None);

        let badge_reg: Registry<String> = Registry::define("test.badge");
        let badge_reg_setup = badge_reg.clone();
        let cleanup_log = Arc::new(Mutex::new(Vec::<String>::new()));
        let cleanup_log_setup = Arc::clone(&cleanup_log);
        let saw_ambient = Arc::new(AtomicBool::new(false));
        let saw_ambient_setup = Arc::clone(&saw_ambient);

        let def = HostDefinition::with_sync_setup(
            Definition {
                id: "alpha".to_owned(),
                ..Default::default()
            },
            move |ctx| {
                saw_ambient_setup.store(
                    use_extension().is_ok_and(|c| c.id() == "alpha"),
                    Ordering::SeqCst,
                );
                let _ = ctx.add(&badge_reg_setup, "first".to_owned());
                let _ = ctx.add_reactive(&badge_reg_setup, || Some("reactive".to_owned()));
                let _ = ctx.add_reactive(&badge_reg_setup, || None::<String>);

                let log1 = Arc::clone(&cleanup_log_setup);
                let _ = ctx.own(Box::new(move || {
                    log1.lock().unwrap().push("cleanup-1".to_owned());
                }));
                let log2 = Arc::clone(&cleanup_log_setup);
                let _ = ctx.own(Box::new(move || {
                    log2.lock().unwrap().push("cleanup-2".to_owned());
                    panic!("isolated cleanup panic");
                }));
                let log3 = Arc::clone(&cleanup_log_setup);
                let _ = ctx.own(Box::new(move || {
                    log3.lock().unwrap().push("cleanup-3".to_owned());
                }));
                Ok(())
            },
        );

        let host = create_host(make_host_input(vec![def], disabled, &apis, dialog));
        // Before disabled set loads, nothing activates and ready() is false.
        assert!(!host.ready());
        assert_eq!(host.status("alpha"), None);

        // Once enabled list loads, alpha activates synchronously.
        *disabled_cell.lock().unwrap() = Some(HashSet::new());
        host.reconcile();

        assert!(host.ready());
        assert_eq!(host.status("alpha"), Some(ExtensionStatus::Active));
        assert!(saw_ambient.load(Ordering::SeqCst));
        assert_eq!(
            host.list(&badge_reg),
            vec!["first".to_owned(), "reactive".to_owned()]
        );

        // Disabling runs cleanups in reverse order past a panicking cleanup and removes entries.
        *disabled_cell.lock().unwrap() = Some(HashSet::from(["alpha".to_owned()]));
        host.reconcile();

        assert_eq!(host.status("alpha"), Some(ExtensionStatus::Disabled));
        assert!(host.list(&badge_reg).is_empty());
        assert!(host.context("alpha").is_none());
        assert_eq!(
            *cleanup_log.lock().unwrap(),
            vec![
                "cleanup-3".to_owned(),
                "cleanup-2".to_owned(),
                "cleanup-1".to_owned()
            ]
        );
        // Startup gate stays latched permanently.
        assert!(host.ready());
    }

    #[test]
    fn hard_dependency_chain_activates_restarts_blocks_and_recovers() {
        let apis = create_host_apis(false);
        let dialog = Arc::new(HeadlessDialogStack::new());
        let (disabled_cell, disabled) = disabled_signal(Some(HashSet::new()));

        let svc_a: Contract<String> = Contract::define("ext-a.svc");
        let svc_b: Contract<String> = Contract::define("ext-b.svc");
        let events = Arc::new(Mutex::new(Vec::<String>::new()));

        let a_counter = Arc::new(AtomicUsize::new(0));
        let def_a = {
            let svc_a = svc_a.clone();
            let counter = Arc::clone(&a_counter);
            let events = Arc::clone(&events);
            HostDefinition::with_sync_setup(
                Definition {
                    id: "ext-a".to_owned(),
                    provides: BTreeMap::from([("svc".to_owned(), svc_a.clone().into_token())]),
                    ..Default::default()
                },
                move |ctx| {
                    let n = counter.fetch_add(1, Ordering::SeqCst) + 1;
                    events.lock().unwrap().push(format!("a:{n}"));
                    let _ = ctx.provide(&svc_a, format!("a-v{n}"))?;
                    Ok(())
                },
            )
        };

        let def_b = {
            let svc_a = svc_a.clone();
            let svc_b = svc_b.clone();
            let events = Arc::clone(&events);
            HostDefinition::with_sync_setup(
                Definition {
                    id: "ext-b".to_owned(),
                    provides: BTreeMap::from([("svc".to_owned(), svc_b.clone().into_token())]),
                    requires: BTreeMap::from([("a".to_owned(), svc_a.into_token())]),
                    ..Default::default()
                },
                move |ctx| {
                    let got = require_as::<ExtensionInstanceContext, String>(ctx, "a")
                        .expect("hard dep a active");
                    events.lock().unwrap().push(format!("b:{got}"));
                    let _ = ctx.provide(&svc_b, format!("b-over-{got}"))?;
                    Ok(())
                },
            )
        };

        let def_c = {
            let svc_b = svc_b.clone();
            let events = Arc::clone(&events);
            HostDefinition::with_sync_setup(
                Definition {
                    id: "ext-c".to_owned(),
                    requires: BTreeMap::from([("b".to_owned(), svc_b.into_token())]),
                    ..Default::default()
                },
                move |ctx| {
                    let got = require_as::<ExtensionInstanceContext, String>(ctx, "b")
                        .expect("hard dep b active");
                    events.lock().unwrap().push(format!("c:{got}"));
                    Ok(())
                },
            )
        };

        // Intentionally declare C, B, A in reverse dependency order!
        let host = create_host(make_host_input(
            vec![def_c, def_b, def_a],
            disabled,
            &apis,
            dialog,
        ));

        assert!(host.ready());
        assert_eq!(host.status("ext-a"), Some(ExtensionStatus::Active));
        assert_eq!(host.status("ext-b"), Some(ExtensionStatus::Active));
        assert_eq!(host.status("ext-c"), Some(ExtensionStatus::Active));
        assert_eq!(
            *events.lock().unwrap(),
            vec!["a:1", "b:a-v1", "c:b-over-a-v1"]
        );

        // Reloading A increments generation and restarts B and C with new values.
        host.reload("ext-a", None);
        assert_eq!(
            *events.lock().unwrap(),
            vec![
                "a:1",
                "b:a-v1",
                "c:b-over-a-v1",
                "a:2",
                "b:a-v2",
                "c:b-over-a-v2"
            ]
        );

        // Disabling A blocks both B and C transitively.
        *disabled_cell.lock().unwrap() = Some(HashSet::from(["ext-a".to_owned()]));
        host.reconcile();
        assert_eq!(host.status("ext-a"), Some(ExtensionStatus::Disabled));
        assert_eq!(host.status("ext-b"), Some(ExtensionStatus::Blocked));
        assert_eq!(host.status("ext-c"), Some(ExtensionStatus::Blocked));

        // Re-enabling A unblocks and restarts the whole chain.
        *disabled_cell.lock().unwrap() = Some(HashSet::new());
        host.reconcile();
        assert_eq!(host.status("ext-a"), Some(ExtensionStatus::Active));
        assert_eq!(host.status("ext-b"), Some(ExtensionStatus::Active));
        assert_eq!(host.status("ext-c"), Some(ExtensionStatus::Active));
        assert_eq!(events.lock().unwrap().last().map(String::as_str), Some("c:b-over-a-v3"));
    }

    #[test]
    fn active_provider_that_omits_contract_blocks_consumer_and_settles_ready_gate() {
        let apis = create_host_apis(false);
        let dialog = Arc::new(HeadlessDialogStack::new());
        let (_cell, disabled) = disabled_signal(Some(HashSet::new()));

        let svc: Contract<String> = Contract::define("provider.svc");
        let provider = HostDefinition::with_sync_setup(
            Definition {
                id: "provider".to_owned(),
                provides: BTreeMap::from([("svc".to_owned(), svc.clone().into_token())]),
                ..Default::default()
            },
            |_ctx| Ok(()), // intentionally does NOT provide svc
        );
        let consumer = HostDefinition::with_sync_setup(
            Definition {
                id: "consumer".to_owned(),
                requires: BTreeMap::from([("svc".to_owned(), svc.into_token())]),
                ..Default::default()
            },
            |_ctx| Ok(()),
        );

        let host = create_host(make_host_input(
            vec![consumer, provider],
            disabled,
            &apis,
            dialog,
        ));
        assert!(host.ready());
        assert_eq!(host.status("provider"), Some(ExtensionStatus::Active));
        assert_eq!(host.status("consumer"), Some(ExtensionStatus::Blocked));
    }

    #[test]
    fn setup_failure_isolates_extension_and_blocks_dependents_while_other_extensions_stay_active() {
        let apis = create_host_apis(false);
        let dialog = Arc::new(HeadlessDialogStack::new());
        let (_cell, disabled) = disabled_signal(Some(HashSet::new()));

        let reg: Registry<String> = Registry::define("items");
        let reg_bad = reg.clone();
        let reg_good = reg.clone();
        let tok: Contract<u32> = Contract::define("bad.tok");

        let bad = HostDefinition::with_sync_setup(
            Definition {
                id: "bad".to_owned(),
                provides: BTreeMap::from([("tok".to_owned(), tok.clone().into_token())]),
                ..Default::default()
            },
            move |ctx| {
                let _ = ctx.add(&reg_bad, "leaked".to_owned());
                Err("setup boom".to_owned())
            },
        );
        let dependent = HostDefinition::with_sync_setup(
            Definition {
                id: "dep".to_owned(),
                requires: BTreeMap::from([("tok".to_owned(), tok.into_token())]),
                ..Default::default()
            },
            |_ctx| Ok(()),
        );
        let good = HostDefinition::with_sync_setup(
            Definition {
                id: "good".to_owned(),
                ..Default::default()
            },
            move |ctx| {
                let _ = ctx.add(&reg_good, "kept".to_owned());
                Ok(())
            },
        );

        let host = create_host(make_host_input(
            vec![bad, dependent, good],
            disabled,
            &apis,
            dialog,
        ));

        assert!(host.ready());
        assert_eq!(host.status("bad"), Some(ExtensionStatus::Failed));
        assert_eq!(
            host.failure("bad"),
            Some(ExtensionFailure {
                phase: ExtensionFailurePhase::Setup,
                error: "setup boom".to_owned(),
            })
        );
        assert_eq!(host.status("dep"), Some(ExtensionStatus::Blocked));
        assert_eq!(host.status("good"), Some(ExtensionStatus::Active));
        // Partial contribution from failed setup was cleaned up.
        assert_eq!(host.list(&reg), vec!["kept".to_owned()]);
    }

    #[test]
    fn links_pick_highest_priority_handler_and_first_on_tie() {
        let apis = create_host_apis(false);
        let dialog = Arc::new(HeadlessDialogStack::new());
        let (_cell, disabled) = disabled_signal(Some(HashSet::new()));
        let opened = Arc::new(Mutex::new(Vec::<String>::new()));

        let opened_clone = Arc::clone(&opened);
        let ext = HostDefinition::with_sync_setup(
            Definition {
                id: "linker".to_owned(),
                ..Default::default()
            },
            move |ctx| {
                let o1 = Arc::clone(&opened_clone);
                let _ = ctx.add(
                    &LINK_HANDLER_REGISTRY,
                    LinkHandler {
                        priority: Some(1),
                        matches: Arc::new(|l| l.href.ends_with(".rs")),
                        open: Arc::new(move |l| o1.lock().unwrap().push(format!("first:{}", l.href))),
                        exists: Some(Arc::new(|_| Box::pin(async { true }))),
                    },
                );
                let o2 = Arc::clone(&opened_clone);
                let _ = ctx.add(
                    &LINK_HANDLER_REGISTRY,
                    LinkHandler {
                        priority: Some(1),
                        matches: Arc::new(|l| l.href.ends_with(".rs")),
                        open: Arc::new(move |l| o2.lock().unwrap().push(format!("tie:{}", l.href))),
                        exists: None,
                    },
                );
                let o3 = Arc::clone(&opened_clone);
                let _ = ctx.add(
                    &LINK_HANDLER_REGISTRY,
                    LinkHandler {
                        priority: Some(10),
                        matches: Arc::new(|l| l.href == "special.rs"),
                        open: Arc::new(move |l| o3.lock().unwrap().push(format!("high:{}", l.href))),
                        exists: None,
                    },
                );
                Ok(())
            },
        );

        let host = create_host(make_host_input(vec![ext], disabled, &apis, dialog));
        let links = host.links();

        assert!(links.open(&Link {
            href: "main.rs".to_owned(),
            ..Default::default()
        }));
        assert!(links.open(&Link {
            href: "special.rs".to_owned(),
            ..Default::default()
        }));
        assert!(!links.open(&Link {
            href: "readme.md".to_owned(),
            ..Default::default()
        }));
        assert_eq!(
            *opened.lock().unwrap(),
            vec!["first:main.rs".to_owned(), "high:special.rs".to_owned()]
        );
    }

    #[test]
    fn dialogs_defer_until_mount_cancel_early_isolate_render_panics_and_close_only_own_dialog() {
        struct NoopAttached;
        impl crate::runtime::extension::host_apis::AttachedHost for NoopAttached {
            fn open_panel(
                &self,
                _: &str,
                _: &str,
                _: Option<crate::runtime::extension::host_apis::OpenOptions>,
            ) {
            }
            fn close_panel(&self, _: &str, _: &str) {}
            fn toggle_panel(&self, _: &str, _: &str) {}
            fn toggle_side(&self, _: &str) {}
            fn scroll_set(
                &self,
                _: &str,
                _: &str,
                _: crate::runtime::extension::host_apis::ScrollOffset,
            ) {
            }
            fn open_settings(&self, _: Option<&str>) {}
            fn open_project(&self, _: &str, _: &str) {}
            fn open_session(&self, _: &str, _: &str) {}
        }

        let apis = create_host_apis(false);
        let dialog = Arc::new(HeadlessDialogStack::new());
        let (disabled_cell, disabled) = disabled_signal(Some(HashSet::new()));

        let ext_a = HostDefinition::with_sync_setup(
            Definition {
                id: "a".to_owned(),
                ..Default::default()
            },
            |ctx| {
                // Early dialog opened during setup before app interface mounts.
                let _kept = ctx.dialogs().open(Box::new(|_| "dialog-a".to_owned()), None);
                // Early dialog cancelled before mount never mounts.
                let cancelled = ctx
                    .dialogs()
                    .open(Box::new(|_| "never".to_owned()), None);
                cancelled.close();
                Ok(())
            },
        );
        let ext_b = HostDefinition::with_sync_setup(
            Definition {
                id: "b".to_owned(),
                ..Default::default()
            },
            |ctx| {
                let _ = ctx.dialogs().open(Box::new(|_| "dialog-b".to_owned()), None);
                Ok(())
            },
        );

        let host = create_host(make_host_input(
            vec![ext_a, ext_b],
            disabled,
            &apis,
            Arc::clone(&dialog),
        ));

        // Nothing mounted yet before apis.attach().
        assert!(!dialog.active());

        let _detach = apis.attach(Arc::new(NoopAttached));
        assert!(dialog.active());
        assert_eq!(
            dialog
                .entries()
                .into_iter()
                .map(|e| e.content)
                .collect::<Vec<_>>(),
            vec!["dialog-a".to_owned(), "dialog-b".to_owned()]
        );

        // Disabling `a` closes ONLY `a`'s dialog, leaving `b`'s open.
        *disabled_cell.lock().unwrap() = Some(HashSet::from(["a".to_owned()]));
        host.reconcile();
        assert_eq!(
            dialog
                .entries()
                .into_iter()
                .map(|e| e.content)
                .collect::<Vec<_>>(),
            vec!["dialog-b".to_owned()]
        );

        // A panicking dialog render closes itself and records a render failure without deactivating `b`.
        let ctx_b = host.context("b").unwrap();
        let _ = ctx_b
            .dialogs()
            .open(Box::new(|_| panic!("render exploded")), None);
        assert_eq!(host.status("b"), Some(ExtensionStatus::Active));
        assert_eq!(
            host.failure("b"),
            Some(ExtensionFailure {
                phase: ExtensionFailurePhase::Render,
                error: "render exploded".to_owned(),
            })
        );
        assert_eq!(dialog.entries().len(), 1);
    }

    #[test]
    fn i18n_uses_extension_catalog_with_app_fallback_and_plurals() {
        let apis = create_host_apis(false);
        let dialog = Arc::new(HeadlessDialogStack::new());
        let (_cell, disabled) = disabled_signal(Some(HashSet::new()));

        let catalog = Catalog {
            en: BTreeMap::from([
                ("greeting".to_owned(), "Hello {{name}}!".to_owned()),
                ("items.one".to_owned(), "{{count}} item".to_owned()),
                ("items.other".to_owned(), "{{count}} items".to_owned()),
            ]),
            locales: BTreeMap::new(),
        };

        let def = HostDefinition::with_sync_setup(
            Definition {
                id: "i18n-ext".to_owned(),
                i18n: Some(catalog),
                ..Default::default()
            },
            |_ctx| Ok(()),
        );

        let host = create_host(make_host_input(vec![def], disabled, &apis, dialog));
        let ctx = host.context("i18n-ext").unwrap();

        let mut params = Params::new();
        params.insert("name".to_owned(), ParamValue::from("RedCode"));
        assert_eq!(ctx.t("greeting", Some(&params)), "Hello RedCode!");
        assert_eq!(ctx.t("common.requestFailed", None), "Request failed");
        assert_eq!(ctx.plural("items", 1, None), "1 item");
        assert_eq!(ctx.plural("items", 4, None), "4 items");
        assert_eq!(ctx.plural("ui.common.fileCount", 2, None), "2 files");
    }

    #[test]
    fn integrates_with_projects_settings_pages_and_window_stores_filtering_main_stores() {
        let storage = Arc::new(MemoryKvStorage::new());
        let apis = create_host_apis_with_env(HostApisEnv {
            persistence: PersistencePlatformHost {
                kind: PlatformKind::Web,
                window_id: None,
                local_storage: storage,
                draft_remove: None,
            },
            ..HostApisEnv::default()
        });
        let dialog = Arc::new(HeadlessDialogStack::new());
        let (_cell, disabled) = disabled_signal(Some(HashSet::new()));

        let codec: crate::gui_extensions::sdk::CodecFn = Arc::new(Ok);
        let mut stores = BTreeMap::new();
        stores.insert(
            "prefs".to_owned(),
            StoreEntry::Window(Store::global(
                Arc::clone(&codec),
                json!({ "enabled": true }),
                Vec::new(),
            )),
        );
        stores.insert(
            "perSession".to_owned(),
            StoreEntry::Window(Store::session(
                Arc::clone(&codec),
                json!({ "open": false }),
                Vec::new(),
            )),
        );
        stores.insert(
            "mainOnly".to_owned(),
            StoreEntry::Main(Store::main(
                codec,
                json!(false),
                vec![MainStoreFrom::Settings {
                    settings: "foo".to_owned(),
                    file: None,
                }],
            )),
        );

        let def_manifest = Definition {
            id: "details".to_owned(),
            stores,
            ..Default::default()
        };
        assert_eq!(window_stores(&def_manifest).len(), 2);

        let saw_global = Arc::new(Mutex::new(Option::<Value>::None));
        let saw_global_cb = Arc::clone(&saw_global);
        let def = HostDefinition::with_sync_setup(def_manifest, move |ctx| {
            assert!(ctx.stores().contains_key("prefs"));
            assert!(ctx.stores().contains_key("perSession"));
            assert!(!ctx.stores().contains_key("mainOnly"));
            *saw_global_cb.lock().unwrap() = ctx
                .stores()
                .get("prefs")
                .and_then(StoreHandle::as_global)
                .and_then(|s| s.value());

            let _ = ctx.add(
                &MENU_ITEM_REGISTRY,
                MenuItem::Project(ProjectMenuItem {
                    id: "open-details".to_owned(),
                    title: "Details".to_owned(),
                    order: Some(1),
                    run: Arc::new(|_, _| {}),
                }),
            );
            let _ = ctx.add(
                &SETTINGS_PAGE_REGISTRY,
                SettingsPage {
                    id: "details-page".to_owned(),
                    page: None,
                    section: None,
                    title: "Details".to_owned(),
                    icon: None,
                    available: Some(SettingsAvailability::Desktop),
                    entries: Vec::new(),
                    render: Arc::new(|_| "details-view".to_owned()),
                },
            );
            Ok(())
        });

        let host = create_host(make_host_input(vec![def], disabled, &apis, dialog));
        assert_eq!(*saw_global.lock().unwrap(), Some(json!({ "enabled": true })));

        // ProjectMenuHost integration.
        let projects = use_project_menu_items(&host);
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].id, "open-details");

        // SettingsPages integration.
        let host_for_pages = host.clone();
        let pages = create_settings_pages(
            Arc::new(move || host_for_pages.settings_page_items()),
            PlatformKind::Desktop,
            Arc::new(|| false),
        );
        assert_eq!(pages.pages().len(), 1);
        assert_eq!(pages.pages()[0].value.id, "details-page");

        // Preload session stores safely.
        host.preload(&ContextSessionRef {
            key: "local\nses_1".to_owned(),
            id: "ses_1".to_owned(),
            tab: "tab-1".to_owned(),
            location: Some(LocationRef {
                directory: AbsolutePath::new("/repo"),
                workspace_id: None,
            }),
            ..Default::default()
        });
    }

    #[tokio::test]
    async fn async_load_cancellation_and_ipc_ref_resolution() {
        struct FakeBridge {
            listeners: Arc<Mutex<Vec<(u64, BridgeListener)>>>,
            next_id: Mutex<u64>,
        }
        impl FakeBridge {
            fn new() -> Arc<Self> {
                Arc::new(Self {
                    listeners: Arc::new(Mutex::new(Vec::new())),
                    next_id: Mutex::new(1),
                })
            }
            fn emit(&self, msg: BridgeMessage) {
                for (_, l) in self.listeners.lock().unwrap().iter() {
                    l(&msg);
                }
            }
        }
        impl Bridge for FakeBridge {
            fn on(&self, listener: BridgeListener) -> BridgeUnsubscribe {
                let mut next = self.next_id.lock().unwrap();
                let id = *next;
                *next += 1;
                self.listeners.lock().unwrap().push((id, listener));
                let listeners = Arc::clone(&self.listeners);
                Box::new(move || {
                    listeners.lock().unwrap().retain(|(i, _)| *i != id);
                })
            }
            fn subscribe(&self, _ipc: String) -> BoxFuture<'static, std::result::Result<SubscribeReply, String>> {
                Box::pin(async {
                    Ok(SubscribeReply {
                        available: false,
                        state: None,
                    })
                })
            }
            fn call(
                &self,
                _req: BridgeCallRequest,
                _signal: Option<AbortSignal>,
            ) -> BoxFuture<'static, std::result::Result<Value, String>> {
                Box::pin(async { Ok(Value::Null) })
            }
        }

        let bridge = FakeBridge::new();
        let ipcs = Arc::new(create_ipc_clients(Some(
            Arc::clone(&bridge) as Arc<dyn Bridge>
        )));
        let apis = create_host_apis(false);
        let dialog = Arc::new(HeadlessDialogStack::new());
        let (disabled_cell, disabled) = disabled_signal(Some(HashSet::new()));

        let (tx, rx) = oneshot::channel::<()>();
        let rx_slot = Arc::new(Mutex::new(Some(rx)));
        let ran = Arc::new(AtomicBool::new(false));
        let ran_cb = Arc::clone(&ran);

        let async_def = HostDefinition::with_async_loader(
            Definition {
                id: "slow".to_owned(),
                ..Default::default()
            },
            Arc::new(move || {
                let rx = rx_slot.lock().unwrap().take();
                let ran_inner = Arc::clone(&ran_cb);
                Box::pin(async move {
                    if let Some(rx) = rx {
                        let _ = rx.await;
                    }
                    let setup: ExtensionSetupFn = Arc::new(move |_| {
                        ran_inner.store(true, Ordering::SeqCst);
                        Ok(())
                    });
                    Ok(setup)
                })
            }),
        );

        let pane_ref = Ipc::r#ref("browser.pane");
        let pane_full = Ipc::define(IpcSpec {
            id: "browser.pane".to_owned(),
            ..Default::default()
        });
        let consumer_def = HostDefinition::with_sync_setup(
            Definition {
                id: "browser".to_owned(),
                uses: BTreeMap::from([("pane".to_owned(), pane_ref.into_token())]),
                ..Default::default()
            },
            |_ctx| Ok(()),
        );

        let ipcs_lookup = Arc::clone(&ipcs);
        let ipcs_gen = Arc::clone(&ipcs);
        let host = create_host(HostInput {
            definitions: vec![async_def, consumer_def],
            disabled,
            apis: apis.factories(),
            when_mounted: apis.when_mounted_fn(),
            ipc: Some(Arc::new(move |tok| ipcs_lookup.client(tok))),
            generation: Some(Arc::new(move |tok| ipcs_gen.generation(tok))),
            failed: None,
            language: LanguageContext::default(),
            dialog,
        });

        assert_eq!(host.status("slow"), Some(ExtensionStatus::Loading));

        // Disable `slow` mid-load -> completing the load must NOT run setup.
        *disabled_cell.lock().unwrap() = Some(HashSet::from(["slow".to_owned()]));
        host.reconcile();
        let _ = tx.send(());
        host.flush().await;

        assert!(!ran.load(Ordering::SeqCst));
        assert_eq!(host.status("slow"), Some(ExtensionStatus::Disabled));

        // Ipc.ref stays pending until resolved via load(full) + bridge availability.
        let browser_ctx = host.context("browser").unwrap();
        let lazy = browser_ctx
            .uses()
            .get("pane")
            .and_then(UsedToken::as_ipc_ref)
            .expect("ipc ref accessor");
        assert!(matches!(lazy.get(), Live::Inactive { .. } | Live::Pending));

        let resolved = lazy.load(pane_full.clone());
        let _ = resolved.get(); // subscribes on bridge
        bridge.emit(BridgeMessage::Available {
            ipc: "browser.pane".to_owned(),
            available: true,
        });
        assert!(matches!(resolved.get(), Live::Active { generation: 1, .. }));

        // Mismatched id fails checked helper.
        assert!(
            host.resolve_ipc_ref(
                "browser.pane",
                Ipc::define(IpcSpec {
                    id: "other".to_owned(),
                    ..Default::default()
                })
            )
            .is_err()
        );

        // Providing an IPC token from renderer is rejected.
        assert_eq!(
            browser_ctx
                .provide_erased(&pane_full.into_token(), Arc::new(()))
                .err()
                .as_deref(),
            Some("Ipcs are provided by an extension's main entry")
        );

        // Late registration in an ended LifetimeContext does nothing.
        let ended = LifetimeState::new();
        ended.end();
        let reg: Registry<String> = Registry::define("late");
        LifetimeContext::provide(ended, || {
            let _ = browser_ctx.add(&reg, "ignored".to_owned());
        });
        assert!(host.list(&reg).is_empty());

        ipcs.dispose();
        host.dispose();
    }

    #[test]
    fn host_provider_and_ambient_scope_match_ts_contract() {
        let empty = ExtensionHostProvider::default();
        assert_eq!(
            use_extension_host(&empty)
                .err()
                .expect("missing host errors")
                .to_string(),
            "Extension host is unavailable"
        );
        assert!(current_extension_host().is_err());

        let apis = create_host_apis(false);
        let dialog = Arc::new(HeadlessDialogStack::new());
        let (_cell, disabled) = disabled_signal(Some(HashSet::new()));
        let provider = ExtensionHostProvider::new(make_host_input(
            Vec::new(),
            disabled,
            &apis,
            dialog,
        ));
        let host = use_extension_host(&provider).unwrap();
        assert!(host.ready());

        with_extension_host(Some(host), || {
            assert!(current_extension_host().unwrap().ready());
        });
        assert!(current_extension_host().is_err());
    }
}
