//! 1:1 port of `packages/gui-extensions/src/sdk/context.ts`.
//!
//! Defines the extension window [`Context`], typed [`SetupContext`], [`Setup`] entry type,
//! and the headless host-API trait surfaces exposed on `Context`.

use super::core::{
    BaseContext, Build, Cleanup, Contract, Definition, Ipc, IpcClient, Live, LiveAccessor, Os,
    Persisted, StoreEntry, StoreFrom, Token,
};
use super::registries::Link;
use super::{AbortSignal, CodecFn, Embeds, MountedSession, SessionScreen};
use crate::runtime::extension::host_apis::{
    DockPlacement, OpenOptions, PanelState, ReviewAction, ReviewAnnotationSource, ReviewLens,
    ScrollOffset, WorkspaceRemovedHandler,
};
use crate::schema::location::Ref as LocationRef;
use crate::schema::session::Info as SessionInfo;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::any::Any;
use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

/// Future returned by fallible void host operations (e.g. `System::copy`, `Desktop::launch`).
pub type HostVoidFuture = Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;

/// Future returned by boolean host operations (e.g. `System::save`, `Desktop::reveal`).
pub type HostBoolFuture = Pin<Box<dyn Future<Output = Result<bool, String>> + Send>>;

/// Future returned by `Links::exists`.
pub type LinkExistsFuture = Pin<Box<dyn Future<Output = bool> + Send>>;

/// A server the app lists (`ServerRef` in `host-apis.ts`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerRef {
    /// Host key: `"sidecar"`, an http URL, or `${extension}:${id}` for contributed servers.
    pub id: String,
    /// Display name; the id when the server has none.
    pub name: String,
    /// The server's base URL.
    pub url: String,
    /// The HTTP basic password the user configured; `None` when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    /// The built-in local server or a loopback http server.
    pub local: bool,
    /// The app's own server, the desktop sidecar.
    pub builtin: bool,
    /// The server's version works with this app; false after a health check found it incompatible.
    pub compatible: bool,
    /// The event connection to this server is up.
    pub connected: bool,
}

/// A session owned by an open shell tab, mounted or not (`SessionRef` in `host-apis.ts`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionRef {
    /// `${server id}\n${session id}`: unique across servers.
    pub key: String,
    /// The session's id on its server.
    pub id: String,
    /// The key of the shell tab that owns the session.
    pub tab: String,
    /// The session's server.
    pub server: ServerRef,
    /// The server is still creating the session.
    pub pending: bool,
    /// Where the session runs; `None` until the server reports it or while unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<LocationRef>,
}

/// Where `Storage::store` keeps a value (`StorageScope` in `host-apis.ts`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum StorageScope {
    /// One value for the app. The default.
    #[default]
    Global,
    /// One value per server, or per workspace directory on it.
    Server {
        server: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        directory: Option<String>,
    },
    /// One value per session.
    Session { session: SessionRef },
}

/// What `Storage::store` opens (`StoreOptions` in `host-apis.ts`).
#[derive(Clone)]
pub struct StoreOptions {
    /// Decodes the stored JSON, as `StoreDeclaration::schema` does.
    pub schema: CodecFn,
    /// The value before anything is stored, and after `remove`.
    pub initial: Value,
    /// Where the value lives. Defaults to [`StorageScope::Global`].
    pub scope: Option<StorageScope>,
    /// Older host keys to import once into an empty store.
    pub from: Vec<StoreFrom>,
}

impl fmt::Debug for StoreOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoreOptions")
            .field("initial", &self.initial)
            .field("scope", &self.scope)
            .field("from", &self.from)
            .finish()
    }
}

/// Options passed to `Storage::remove`.
#[derive(Clone, Debug, Default)]
pub struct RemoveStoreOptions {
    /// The store's scope. Defaults to [`StorageScope::Global`].
    pub scope: Option<StorageScope>,
    /// The store's `from` list.
    pub from: Vec<StoreFrom>,
}

/// Input passed to `System::save`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveFileInput {
    /// The suggested file name.
    pub name: String,
    /// The file's content.
    pub content: String,
}

/// Writing direction exposed on [`Locale`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WritingDirection {
    #[default]
    Ltr,
    Rtl,
}

/// Font category accepted by [`Appearance::font`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FontKind {
    #[default]
    Mono,
}

/// Headless keyboard event payload accepted by [`Keybinds::matches`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyEventInput {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    pub ctrl: bool,
    pub meta: bool,
    pub alt: bool,
    pub shift: bool,
}

/// Handle returned by [`Dialogs::open`].
pub trait DialogHandle: Send + Sync {
    /// Closes this dialog wherever it is in the stack. Idempotent.
    fn close(&self);
}

/// Options passed to [`Dialogs::open`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogOpenOptions {
    /// Closes every open dialog first, the host's and other extensions' too. Defaults to false.
    pub replace: bool,
}

/// Headless dialog renderer callback returning a view descriptor.
pub type DialogRenderFn = Box<dyn Fn(Arc<dyn DialogHandle>) -> String + Send + Sync>;

/// The session layout: side panel tabs, the dock, scroll offsets, and the settings/project dialogs.
pub trait Layout: Send + Sync {
    fn narrow(&self) -> bool;
    fn ready(&self) -> bool;
    fn open(&self, key: &str, session: &SessionRef, options: Option<OpenOptions>);
    fn close(&self, key: &str, session: &SessionRef);
    fn toggle(&self, key: &str, session: &SessionRef);
    fn state(&self, key: &str, session: &SessionRef) -> PanelState;
    fn stored(&self, session: &SessionRef) -> Vec<String>;
    fn side_opened(&self, session: &SessionRef) -> bool;
    fn side_toggle(&self, session: &SessionRef);
    fn sidebar_opened(&self) -> bool;
    fn dock_opened(&self, session: &SessionRef) -> bool;
    fn dock_placement(&self) -> DockPlacement;
    fn scroll_get(&self, session: &SessionRef, key: &str) -> Option<ScrollOffset>;
    fn scroll_set(&self, session: &SessionRef, key: &str, value: ScrollOffset);
    fn settings(&self, page: Option<&str>);
    fn project(&self, server: &str, title: &str);
}

/// The sessions of open shell tabs, and the mounted one.
pub trait Sessions: Send + Sync {
    fn list(&self) -> Vec<SessionRef>;
    fn current(&self) -> Option<MountedSession>;
    fn open(&self, server: &str, session: &SessionInfo);
}

/// The mounted session screen and its route-following files, comments, and composer.
pub trait Screen: Send + Sync {
    fn current(&self) -> Option<SessionScreen>;
}

/// Window storage, in the extension's namespace (`extension.<id>.<key>`).
pub trait Storage: Send + Sync {
    fn store(&self, key: &str, options: StoreOptions) -> Arc<dyn Persisted<Value> + Send + Sync>;
    fn memory(&self, key: &str, initial: Value) -> Arc<Mutex<Value>>;
    fn remove(&self, key: &str, options: Option<RemoveStoreOptions>);
}

/// System services that work on every platform.
pub trait System: Send + Sync {
    fn copy(&self, text: &str) -> HostVoidFuture;
    fn save(&self, file: SaveFileInput) -> HostBoolFuture;
    fn open_external(&self, url: &str);
}

/// Desktop-only abilities; `None` on the web.
pub trait Desktop: Send + Sync {
    fn os(&self) -> Os;
    fn window(&self) -> &str;
    fn zoom(&self) -> f64;
    fn launch(&self, path: &str, app: Option<&str>) -> HostVoidFuture;
    fn force_focus(&self, enabled: bool) -> HostVoidFuture;
    fn reveal(&self, path: &str) -> HostBoolFuture;
    fn installed(&self, app: &str) -> HostBoolFuture;
}

/// Dialogs that close with the owner that opened them, else when the extension goes away.
pub trait Dialogs: Send + Sync {
    fn open(
        &self,
        render: DialogRenderFn,
        options: Option<DialogOpenOptions>,
    ) -> Arc<dyn DialogHandle>;
    fn active(&self) -> bool;
}

/// Routes local links to the extensions that handle them.
pub trait Links: Send + Sync {
    fn open(&self, link: &Link) -> bool;
    fn exists(&self, link: &Link) -> LinkExistsFuture;
}

/// The interface language (English-only `"en"` in RedCode Rust) and its writing direction.
pub trait Locale: Send + Sync {
    fn locale(&self) -> String;
    fn direction(&self) -> WritingDirection;
    fn set_direction(&self, direction: WritingDirection);
}

/// The user's appearance settings.
pub trait Appearance: Send + Sync {
    fn font(&self, kind: FontKind) -> String;
}

/// The app's route.
pub trait Router: Send + Sync {
    fn routing(&self) -> bool;
    fn path(&self) -> String;
}

/// The effective keybinds of published commands.
pub trait Keybinds: Send + Sync {
    fn keybind(&self, command: &str) -> Vec<String>;
    fn keys(&self, bind: &str) -> Vec<String>;
    fn matches(&self, command: &str, event: &KeyEventInput) -> bool;
}

/// The servers the app lists: their ids, and each one's live `ServerRef`.
pub trait Servers: Send + Sync {
    fn list(&self) -> Vec<String>;
    fn get(&self, id: &str) -> Option<ServerRef>;
}

/// Workspace lifecycle events.
pub trait Workspaces: Send + Sync {
    fn on_remove(&self, handler: WorkspaceRemovedHandler) -> Cleanup;
}

/// Typed plugin contributions to the Review surface.
pub trait Review: Send + Sync {
    fn lens(&self, lens: ReviewLens) -> Cleanup;
    fn annotations(&self, source: ReviewAnnotationSource) -> Cleanup;
    fn action(&self, action: ReviewAction) -> Cleanup;
}

/// What every window entry gets (`Context` in `packages/gui-extensions/src/sdk/context.ts`).
///
/// Contracts other extensions provide are read through [`SetupContext`], from the tokens
/// the definition declares. The APIs the host always provides are exposed as methods.
pub trait Context: BaseContext + Send + Sync {
    /// Aborts when the extension is disabled, reloaded, or the window closes.
    fn signal(&self) -> &AbortSignal;

    /// Provides an in-process contract. Rejects IPC tokens because IPCs are provided by main.
    fn provide_erased(
        &self,
        token: &Token,
        implementation: Arc<dyn Any + Send + Sync>,
    ) -> Result<Cleanup, String>;

    /// Side panel tabs, the dock, scroll offsets, and the settings and project dialogs.
    fn layout(&self) -> &dyn Layout;

    /// The sessions of open shell tabs, and the mounted one.
    fn sessions(&self) -> &dyn Sessions;

    /// The mounted session screen and its route-following files, comments, and composer.
    fn screen(&self) -> &dyn Screen;

    /// Stores for keys only known at runtime, and window-local memory.
    fn storage(&self) -> &dyn Storage;

    /// The clipboard, saving files, and opening URLs in the system browser.
    fn system(&self) -> &dyn System;

    /// Desktop-only abilities; `None` on the web.
    fn desktop(&self) -> Option<&dyn Desktop>;

    /// Dialogs that close with the owner that opened them, else when the extension goes away.
    fn dialogs(&self) -> &dyn Dialogs;

    /// Routes local links to the extensions that handle them.
    fn links(&self) -> &dyn Links;

    /// Shows the web pages the main entry created.
    fn embeds(&self) -> &Embeds;

    /// The running build.
    fn build(&self) -> &Build;

    /// The interface language and its writing direction.
    fn locale(&self) -> &dyn Locale;

    /// The user's appearance settings.
    fn appearance(&self) -> &dyn Appearance;

    /// The app's route.
    fn router(&self) -> &dyn Router;

    /// The effective keybinds of published commands.
    fn keybinds(&self) -> &dyn Keybinds;

    /// The servers the app lists: their ids, and each one's live `ServerRef`.
    fn servers(&self) -> &dyn Servers;

    /// Workspace lifecycle events.
    fn workspaces(&self) -> &dyn Workspaces;

    /// Typed plugin contributions to the Review surface.
    fn review(&self) -> &dyn Review;

    /// Downcasts to [`SetupContext`] when this context backs an extension's declared setup.
    fn as_setup(&self) -> Option<&dyn SetupContext> {
        None
    }
}

/// Typed helper for providing a `Contract<T>` on any [`Context`].
pub fn provide_contract<C: Context + ?Sized, T: Send + Sync + 'static>(
    ctx: &C,
    token: &Contract<T>,
    implementation: T,
) -> Result<Cleanup, String> {
    ctx.provide_erased(&token.clone().into_token(), Arc::new(implementation))
}

/// Loader callback that resolves an `IpcRef` with its full [`Ipc`] token.
pub type IpcLoadFn = Arc<dyn Fn(Ipc) -> LiveAccessor<IpcClient> + Send + Sync>;

/// What `ctx.uses` holds for an `IpcRef`: a `Live<IpcClient>` accessor that stays pending until
/// resolved via [`LazyIpcAccessor::load`].
#[derive(Clone)]
pub struct LazyIpcAccessor {
    accessor: LiveAccessor<IpcClient>,
    loader: IpcLoadFn,
}

impl LazyIpcAccessor {
    pub fn new(accessor: LiveAccessor<IpcClient>, loader: IpcLoadFn) -> Self {
        Self { accessor, loader }
    }

    pub fn get(&self) -> Live<IpcClient> {
        self.accessor.get()
    }

    pub fn accessor(&self) -> &LiveAccessor<IpcClient> {
        &self.accessor
    }

    /// Resolves the reference with its full token, here and in other extensions.
    pub fn load(&self, token: Ipc) -> LiveAccessor<IpcClient> {
        (self.loader)(token)
    }
}

/// Entry held in [`SetupContext::uses`]: either a standard `Live` accessor or a lazy `Ipc.ref`.
#[derive(Clone)]
pub enum UsedToken {
    Live(LiveAccessor<Arc<dyn Any + Send + Sync>>),
    IpcRef(LazyIpcAccessor),
}

impl UsedToken {
    pub fn is_ipc_ref(&self) -> bool {
        matches!(self, Self::IpcRef(_))
    }

    pub fn as_live(&self) -> Option<&LiveAccessor<Arc<dyn Any + Send + Sync>>> {
        match self {
            Self::Live(accessor) => Some(accessor),
            Self::IpcRef(_) => None,
        }
    }

    pub fn as_ipc_ref(&self) -> Option<&LazyIpcAccessor> {
        match self {
            Self::IpcRef(lazy) => Some(lazy),
            Self::Live(_) => None,
        }
    }
}

/// Factory returning the per-session persisted store handle (`(session: SessionRef) => Persisted<T>`).
pub type SessionStoreFactory =
    Arc<dyn Fn(&SessionRef) -> Arc<dyn Persisted<Value> + Send + Sync> + Send + Sync>;

/// Declared window store handle exposed on [`SetupContext::stores`].
///
/// A global store is loaded before setup; a session store is a factory keyed by [`SessionRef`].
/// `Store.main` stores belong to the main entry and are omitted from window contexts.
#[derive(Clone)]
pub enum StoreHandle {
    Global(Arc<dyn Persisted<Value> + Send + Sync>),
    Session(SessionStoreFactory),
}

impl StoreHandle {
    pub fn as_global(&self) -> Option<&Arc<dyn Persisted<Value> + Send + Sync>> {
        match self {
            Self::Global(store) => Some(store),
            Self::Session(_) => None,
        }
    }

    pub fn for_session(&self, session: &SessionRef) -> Option<Arc<dyn Persisted<Value> + Send + Sync>> {
        match self {
            Self::Session(factory) => Some(factory(session)),
            Self::Global(_) => None,
        }
    }
}

/// Returns the keys of window-scoped stores declared on `definition`, excluding `Store.main` entries.
pub fn window_store_keys(definition: &Definition) -> Vec<String> {
    definition
        .stores
        .iter()
        .filter_map(|(key, entry)| match entry {
            StoreEntry::Window(_) => Some(key.clone()),
            StoreEntry::Main(_) => None,
        })
        .collect()
}

/// The context a window entry receives (`SetupContext<D>` in `packages/gui-extensions/src/sdk/context.ts`).
///
/// Exposes the host members from [`Context`] alongside the extension's declared `uses`,
/// `requires`, and window-scoped `stores`.
pub trait SetupContext: Context {
    /// The extension manifest backing this context.
    fn definition(&self) -> &Definition;

    /// Each token of `provides` and each optional dependency of `uses`, by key, as a `Live` entry.
    fn uses(&self) -> &BTreeMap<String, UsedToken>;

    /// Each hard dependency's active value, by its name in `requires`.
    fn requires(&self) -> &BTreeMap<String, Arc<dyn Any + Send + Sync>>;

    /// Each declared window store (`Store.global` / `Store.session`), by key.
    /// `Store.main` declarations are excluded.
    fn stores(&self) -> &BTreeMap<String, StoreHandle>;
}

/// Provides a contract declared in `ctx.definition().provides`, rejecting undeclared tokens.
pub fn provide_declared<C: SetupContext + ?Sized, T: Send + Sync + 'static>(
    ctx: &C,
    token: &Contract<T>,
    implementation: T,
) -> Result<Cleanup, String> {
    let declared = ctx
        .definition()
        .provides
        .values()
        .any(|provided| !provided.is_ipc() && provided.id() == token.id);
    if !declared {
        return Err(format!(
            "contract '{}' is not declared in provides for extension '{}'",
            token.id,
            ctx.id()
        ));
    }
    provide_contract(ctx, token, implementation)
}

/// Downcasts a required dependency value from [`SetupContext::requires`] by key.
pub fn require_as<C: SetupContext + ?Sized, T: Send + Sync + 'static>(
    ctx: &C,
    key: &str,
) -> Option<Arc<T>> {
    ctx.requires()
        .get(key)
        .and_then(|value| Arc::clone(value).downcast::<T>().ok())
}

/// A window entry (`Setup<D>` in `packages/gui-extensions/src/sdk/context.ts`).
///
/// Runs synchronously under the extension's owner and returns `()` (matching `=> undefined`).
pub type Setup = Box<dyn Fn(&dyn SetupContext) + Send + Sync>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::IpcSpec;
    use crate::gui_extensions::sdk::core::{
        BuildChannel, BuildPlatform, Params, Store,
    };
    use crate::runtime::extension::embeds::{EmbedsInput, create_embeds};
    use serde_json::json;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    struct StubPersisted(Mutex<Value>);

    impl Persisted<Value> for StubPersisted {
        fn value(&self) -> Option<Value> {
            Some(self.0.lock().unwrap().clone())
        }

        fn ready(&self) -> bool {
            true
        }

        fn update(&self, mutate: Box<dyn FnOnce(&mut Value)>) {
            let mut guard = self.0.lock().unwrap();
            mutate(&mut guard);
        }

        fn set(&self, next: Value) {
            *self.0.lock().unwrap() = next;
        }
    }

    struct StubLayout;
    impl Layout for StubLayout {
        fn narrow(&self) -> bool {
            false
        }
        fn ready(&self) -> bool {
            true
        }
        fn open(&self, _: &str, _: &SessionRef, _: Option<OpenOptions>) {}
        fn close(&self, _: &str, _: &SessionRef) {}
        fn toggle(&self, _: &str, _: &SessionRef) {}
        fn state(&self, _: &str, _: &SessionRef) -> PanelState {
            PanelState::Closed
        }
        fn stored(&self, _: &SessionRef) -> Vec<String> {
            Vec::new()
        }
        fn side_opened(&self, _: &SessionRef) -> bool {
            false
        }
        fn side_toggle(&self, _: &SessionRef) {}
        fn sidebar_opened(&self) -> bool {
            true
        }
        fn dock_opened(&self, _: &SessionRef) -> bool {
            false
        }
        fn dock_placement(&self) -> DockPlacement {
            DockPlacement::Side
        }
        fn scroll_get(&self, _: &SessionRef, _: &str) -> Option<ScrollOffset> {
            None
        }
        fn scroll_set(&self, _: &SessionRef, _: &str, _: ScrollOffset) {}
        fn settings(&self, _: Option<&str>) {}
        fn project(&self, _: &str, _: &str) {}
    }

    struct StubSessions;
    impl Sessions for StubSessions {
        fn list(&self) -> Vec<SessionRef> {
            Vec::new()
        }
        fn current(&self) -> Option<MountedSession> {
            None
        }
        fn open(&self, _: &str, _: &SessionInfo) {}
    }

    struct StubScreen;
    impl Screen for StubScreen {
        fn current(&self) -> Option<SessionScreen> {
            None
        }
    }

    struct StubStorage;
    impl Storage for StubStorage {
        fn store(&self, _: &str, options: StoreOptions) -> Arc<dyn Persisted<Value> + Send + Sync> {
            Arc::new(StubPersisted(Mutex::new(options.initial)))
        }
        fn memory(&self, _: &str, initial: Value) -> Arc<Mutex<Value>> {
            Arc::new(Mutex::new(initial))
        }
        fn remove(&self, _: &str, _: Option<RemoveStoreOptions>) {}
    }

    struct StubSystem;
    impl System for StubSystem {
        fn copy(&self, _: &str) -> HostVoidFuture {
            Box::pin(async { Ok(()) })
        }
        fn save(&self, _: SaveFileInput) -> HostBoolFuture {
            Box::pin(async { Ok(true) })
        }
        fn open_external(&self, _: &str) {}
    }

    struct StubDialogHandle(AtomicBool);
    impl DialogHandle for StubDialogHandle {
        fn close(&self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    struct StubDialogs;
    impl Dialogs for StubDialogs {
        fn open(
            &self,
            _: DialogRenderFn,
            _: Option<DialogOpenOptions>,
        ) -> Arc<dyn DialogHandle> {
            Arc::new(StubDialogHandle(AtomicBool::new(false)))
        }
        fn active(&self) -> bool {
            false
        }
    }

    struct StubLinks;
    impl Links for StubLinks {
        fn open(&self, _: &Link) -> bool {
            false
        }
        fn exists(&self, _: &Link) -> LinkExistsFuture {
            Box::pin(async { false })
        }
    }

    struct StubLocale(Mutex<WritingDirection>);
    impl Locale for StubLocale {
        fn locale(&self) -> String {
            "en".to_owned()
        }
        fn direction(&self) -> WritingDirection {
            *self.0.lock().unwrap()
        }
        fn set_direction(&self, direction: WritingDirection) {
            *self.0.lock().unwrap() = direction;
        }
    }

    struct StubAppearance;
    impl Appearance for StubAppearance {
        fn font(&self, _: FontKind) -> String {
            "monospace".to_owned()
        }
    }

    struct StubRouter;
    impl Router for StubRouter {
        fn routing(&self) -> bool {
            false
        }
        fn path(&self) -> String {
            "/".to_owned()
        }
    }

    struct StubKeybinds;
    impl Keybinds for StubKeybinds {
        fn keybind(&self, _: &str) -> Vec<String> {
            Vec::new()
        }
        fn keys(&self, _: &str) -> Vec<String> {
            Vec::new()
        }
        fn matches(&self, _: &str, _: &KeyEventInput) -> bool {
            false
        }
    }

    struct StubServers;
    impl Servers for StubServers {
        fn list(&self) -> Vec<String> {
            Vec::new()
        }
        fn get(&self, _: &str) -> Option<ServerRef> {
            None
        }
    }

    struct StubWorkspaces;
    impl Workspaces for StubWorkspaces {
        fn on_remove(&self, _: WorkspaceRemovedHandler) -> Cleanup {
            Box::new(|| {})
        }
    }

    struct StubReview;
    impl Review for StubReview {
        fn lens(&self, _: ReviewLens) -> Cleanup {
            Box::new(|| {})
        }
        fn annotations(&self, _: ReviewAnnotationSource) -> Cleanup {
            Box::new(|| {})
        }
        fn action(&self, _: ReviewAction) -> Cleanup {
            Box::new(|| {})
        }
    }

    struct TestSetupContext {
        definition: Definition,
        signal: AbortSignal,
        provided: Mutex<Vec<String>>,
        layout: StubLayout,
        sessions: StubSessions,
        screen: StubScreen,
        storage: StubStorage,
        system: StubSystem,
        dialogs: StubDialogs,
        links: StubLinks,
        embeds: Embeds,
        build: Build,
        locale: StubLocale,
        appearance: StubAppearance,
        router: StubRouter,
        keybinds: StubKeybinds,
        servers: StubServers,
        workspaces: StubWorkspaces,
        review: StubReview,
        uses: BTreeMap<String, UsedToken>,
        requires: BTreeMap<String, Arc<dyn Any + Send + Sync>>,
        stores: BTreeMap<String, StoreHandle>,
    }

    impl TestSetupContext {
        fn new(definition: Definition) -> Self {
            Self {
                definition,
                signal: AbortSignal::new(),
                provided: Mutex::new(Vec::new()),
                layout: StubLayout,
                sessions: StubSessions,
                screen: StubScreen,
                storage: StubStorage,
                system: StubSystem,
                dialogs: StubDialogs,
                links: StubLinks,
                embeds: create_embeds(EmbedsInput {
                    bridge: None,
                    zoom: Arc::new(|| 1.0),
                    dialog: Arc::new(|| false),
                    resolve_color: None,
                    snapshot_codec: None,
                }),
                build: Build {
                    version: "2.0.0".to_owned(),
                    channel: BuildChannel::Dev,
                    platform: BuildPlatform::Desktop,
                    packaged: false,
                },
                locale: StubLocale(Mutex::new(WritingDirection::Ltr)),
                appearance: StubAppearance,
                router: StubRouter,
                keybinds: StubKeybinds,
                servers: StubServers,
                workspaces: StubWorkspaces,
                review: StubReview,
                uses: BTreeMap::new(),
                requires: BTreeMap::new(),
                stores: BTreeMap::new(),
            }
        }
    }

    impl BaseContext for TestSetupContext {
        fn id(&self) -> &str {
            &self.definition.id
        }
        fn t(&self, key: &str, _params: Option<&Params>) -> String {
            key.to_owned()
        }
        fn plural(&self, key: &str, count: u64, _params: Option<&Params>) -> String {
            format!("{key}:{count}")
        }
    }

    impl Context for TestSetupContext {
        fn signal(&self) -> &AbortSignal {
            &self.signal
        }
        fn provide_erased(
            &self,
            token: &Token,
            _implementation: Arc<dyn Any + Send + Sync>,
        ) -> Result<Cleanup, String> {
            if token.is_ipc() {
                return Err("Ipcs are provided by the main entry".to_owned());
            }
            self.provided.lock().unwrap().push(token.id().to_owned());
            Ok(Box::new(|| {}))
        }
        fn layout(&self) -> &dyn Layout {
            &self.layout
        }
        fn sessions(&self) -> &dyn Sessions {
            &self.sessions
        }
        fn screen(&self) -> &dyn Screen {
            &self.screen
        }
        fn storage(&self) -> &dyn Storage {
            &self.storage
        }
        fn system(&self) -> &dyn System {
            &self.system
        }
        fn desktop(&self) -> Option<&dyn Desktop> {
            None
        }
        fn dialogs(&self) -> &dyn Dialogs {
            &self.dialogs
        }
        fn links(&self) -> &dyn Links {
            &self.links
        }
        fn embeds(&self) -> &Embeds {
            &self.embeds
        }
        fn build(&self) -> &Build {
            &self.build
        }
        fn locale(&self) -> &dyn Locale {
            &self.locale
        }
        fn appearance(&self) -> &dyn Appearance {
            &self.appearance
        }
        fn router(&self) -> &dyn Router {
            &self.router
        }
        fn keybinds(&self) -> &dyn Keybinds {
            &self.keybinds
        }
        fn servers(&self) -> &dyn Servers {
            &self.servers
        }
        fn workspaces(&self) -> &dyn Workspaces {
            &self.workspaces
        }
        fn review(&self) -> &dyn Review {
            &self.review
        }
        fn as_setup(&self) -> Option<&dyn SetupContext> {
            Some(self)
        }
    }

    impl SetupContext for TestSetupContext {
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
            &self.stores
        }
    }

    #[test]
    fn provide_rejects_ipc_tokens_and_undeclared_contracts() {
        let declared_contract: Contract<String> = Contract::define("file.tree");
        let undeclared_contract: Contract<String> = Contract::define("other.api");
        let ipc_token = Ipc::define(IpcSpec {
            id: "browser.pane".to_owned(),
            ..Default::default()
        })
        .into_token();

        let def = Definition {
            id: "file".to_owned(),
            provides: BTreeMap::from([(
                "tree".to_owned(),
                declared_contract.clone().into_token(),
            )]),
            ..Default::default()
        };
        let ctx = TestSetupContext::new(def);

        // IPC token fails on window context.
        assert!(ctx.provide_erased(&ipc_token, Arc::new(())).is_err());

        // Undeclared contract fails provide_declared.
        assert!(provide_declared(&ctx, &undeclared_contract, "x".to_owned()).is_err());

        // Declared contract succeeds.
        let cleanup = provide_declared(&ctx, &declared_contract, "ok".to_owned()).unwrap();
        assert_eq!(ctx.provided.lock().unwrap().as_slice(), &["file.tree"]);
        cleanup();
    }

    #[test]
    fn window_store_keys_excludes_main_stores_and_setup_exposes_global_and_session_handles() {
        let codec: CodecFn = Arc::new(Ok);
        let def = Definition {
            id: "summary".to_owned(),
            stores: BTreeMap::from([
                (
                    "prefs".to_owned(),
                    StoreEntry::Window(Store::global(codec.clone(), json!({ "shown": true }), vec![])),
                ),
                (
                    "view".to_owned(),
                    StoreEntry::Window(Store::session(codec.clone(), json!({ "open": [] }), vec![])),
                ),
                (
                    "daemon".to_owned(),
                    StoreEntry::Main(Store::main(codec, json!(false), vec![])),
                ),
            ]),
            ..Default::default()
        };

        assert_eq!(window_store_keys(&def), vec!["prefs", "view"]);

        let mut ctx = TestSetupContext::new(def);
        ctx.stores.insert(
            "prefs".to_owned(),
            StoreHandle::Global(Arc::new(StubPersisted(Mutex::new(json!({ "shown": true }))))),
        );
        ctx.stores.insert(
            "view".to_owned(),
            StoreHandle::Session(Arc::new(|session: &SessionRef| {
                let store: Arc<dyn Persisted<Value> + Send + Sync> =
                    Arc::new(StubPersisted(Mutex::new(json!({ "key": session.key }))));
                store
            })),
        );

        let global = ctx.stores().get("prefs").unwrap().as_global().unwrap();
        assert_eq!(global.value(), Some(json!({ "shown": true })));

        let session = SessionRef {
            key: "sidecar\nses_1".to_owned(),
            id: "ses_1".to_owned(),
            ..Default::default()
        };
        let session_store = ctx.stores().get("view").unwrap().for_session(&session).unwrap();
        assert_eq!(session_store.value(), Some(json!({ "key": "sidecar\nses_1" })));
    }

    #[test]
    fn lazy_ipc_accessor_resolves_through_load_and_requires_downcasts_cleanly() {
        let loaded = Arc::new(AtomicUsize::new(0));
        let loaded_cb = Arc::clone(&loaded);
        let pending_accessor: LiveAccessor<IpcClient> = Live::accessor(|| Live::Pending);
        let lazy = LazyIpcAccessor::new(
            pending_accessor,
            Arc::new(move |_token: Ipc| {
                loaded_cb.fetch_add(1, Ordering::SeqCst);
                Live::accessor(|| Live::Pending)
            }),
        );
        assert!(matches!(lazy.get(), Live::Pending));

        let full = Ipc::define(IpcSpec {
            id: "updater".to_owned(),
            ..Default::default()
        });
        let resolved = lazy.load(full);
        assert!(Live::is(&resolved));
        assert_eq!(loaded.load(Ordering::SeqCst), 1);

        let mut ctx = TestSetupContext::new(Definition {
            id: "consumer".to_owned(),
            ..Default::default()
        });
        ctx.uses.insert("updater".to_owned(), UsedToken::IpcRef(lazy));
        ctx.requires
            .insert("tree".to_owned(), Arc::new("tree-api".to_owned()));

        assert!(ctx.uses().get("updater").unwrap().is_ipc_ref());
        assert_eq!(
            require_as::<_, String>(&ctx, "tree").as_deref().map(String::as_str),
            Some("tree-api")
        );
        assert!(require_as::<_, u64>(&ctx, "tree").is_none());

        let ran = Arc::new(AtomicBool::new(false));
        let ran_cb = Arc::clone(&ran);
        let setup: Setup = Box::new(move |setup_ctx: &dyn SetupContext| {
            assert_eq!(setup_ctx.id(), "consumer");
            assert_eq!(setup_ctx.locale().locale(), "en");
            assert_eq!(setup_ctx.build().channel, BuildChannel::Dev);
            ran_cb.store(true, Ordering::SeqCst);
        });
        setup(&ctx);
        assert!(ran.load(Ordering::SeqCst));
    }
}
