//! 1:1 port of `packages/gui-extensions/src/sdk/core.ts`.

pub use super::{
    AbortSignal, CodecFn, Ipc, IpcCallOptions, IpcClient, IpcMethodSpec, IpcSpec, Live,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Undoes a registration or tears something down.
pub type Cleanup = Box<dyn FnOnce() + Send>;

/// Reusable idempotent cleanup handle: calling it early withdraws at once; a second call does nothing.
#[derive(Clone)]
pub struct OnceCleanup {
    active: Arc<AtomicBool>,
    action: Arc<Mutex<Option<Cleanup>>>,
}

impl OnceCleanup {
    pub fn new(cleanup: impl FnOnce() + Send + 'static) -> Self {
        Self {
            active: Arc::new(AtomicBool::new(true)),
            action: Arc::new(Mutex::new(Some(Box::new(cleanup)))),
        }
    }

    pub fn call(&self) {
        if !self.active.swap(false, Ordering::SeqCst) {
            return;
        }
        if let Some(action) = self.action.lock().unwrap().take() {
            action();
        }
    }

    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::SeqCst)
    }
}

/// An operating system, as `Definition.os` and `Desktop.os` name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Macos,
    Windows,
    Linux,
}

pub type OS = Os;

impl Os {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Macos => "macos",
            Self::Windows => "windows",
            Self::Linux => "linux",
        }
    }
}

/// Values a message interpolates: `{{name}}` in a template reads `params.name`.
#[derive(Clone, Debug, PartialEq)]
pub enum ParamValue {
    String(String),
    Number(f64),
    Bool(bool),
}

impl From<&str> for ParamValue {
    fn from(value: &str) -> Self {
        Self::String(value.to_owned())
    }
}

impl From<String> for ParamValue {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}

impl From<i64> for ParamValue {
    fn from(value: i64) -> Self {
        Self::Number(value as f64)
    }
}

impl From<f64> for ParamValue {
    fn from(value: f64) -> Self {
        Self::Number(value)
    }
}

impl From<bool> for ParamValue {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

pub type Params = BTreeMap<String, ParamValue>;

/// One locale's copy: message key to template.
pub type Messages = BTreeMap<String, String>;

pub type MessagesFuture = Pin<Box<dyn Future<Output = Result<Messages, String>> + Send>>;
pub type MessagesLoader = Arc<dyn Fn() -> MessagesFuture + Send + Sync>;

/// Inline messages or a lazy locale loader for an extension catalog.
#[derive(Clone)]
pub enum CatalogEntry {
    Inline(Messages),
    Lazy(MessagesLoader),
}

impl fmt::Debug for CatalogEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Inline(m) => f.debug_tuple("Inline").field(m).finish(),
            Self::Lazy(_) => f.write_str("Lazy(<fn>)"),
        }
    }
}

/// An extension's copy by locale. English ships inline and fills every key a locale lacks.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    pub en: Messages,
    pub locales: BTreeMap<String, CatalogEntry>,
}

/// The release channel of the running build.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BuildChannel {
    #[default]
    Local,
    Dev,
    Beta,
    Prod,
}

/// Where the code runs. Main is always `desktop`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BuildPlatform {
    #[default]
    Web,
    Desktop,
}

/// The running build. One shape in the window and in main.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Build {
    pub version: String,
    pub channel: BuildChannel,
    pub platform: BuildPlatform,
    pub packaged: bool,
}

/// A token kind: a typed list that accepts contributions.
pub struct Registry<T> {
    pub kind: &'static str,
    pub id: String,
    _marker: PhantomData<fn() -> T>,
}

impl<T> Registry<T> {
    /// Creates a registry token (`Registry.define`).
    pub fn define(id: impl Into<String>) -> Self {
        Self {
            kind: "registry",
            id: id.into(),
            _marker: PhantomData,
        }
    }
}

impl<T> Clone for Registry<T> {
    fn clone(&self) -> Self {
        Self {
            kind: self.kind,
            id: self.id.clone(),
            _marker: PhantomData,
        }
    }
}

impl<T> fmt::Debug for Registry<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Registry")
            .field("kind", &self.kind)
            .field("id", &self.id)
            .finish()
    }
}

impl<T> PartialEq for Registry<T> {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind && self.id == other.id
    }
}

impl<T> Eq for Registry<T> {}

/// A token kind: an in-process contract one extension provides from its window entry.
pub struct Contract<T> {
    pub kind: &'static str,
    pub id: String,
    _marker: PhantomData<fn() -> T>,
}

impl<T> Contract<T> {
    /// Creates a contract token (`Contract.define`).
    pub fn define(id: impl Into<String>) -> Self {
        Self {
            kind: "contract",
            id: id.into(),
            _marker: PhantomData,
        }
    }

    pub fn into_token(self) -> Token {
        Token::Contract { id: self.id }
    }
}

impl<T> Clone for Contract<T> {
    fn clone(&self) -> Self {
        Self {
            kind: self.kind,
            id: self.id.clone(),
            _marker: PhantomData,
        }
    }
}

impl<T> fmt::Debug for Contract<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Contract")
            .field("kind", &self.kind)
            .field("id", &self.id)
            .finish()
    }
}

impl<T> PartialEq for Contract<T> {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind && self.id == other.id
    }
}

impl<T> Eq for Contract<T> {}

/// Alias matching `IpcMethod` in `core.ts`.
pub type IpcMethod = IpcMethodSpec;

/// A token kind: an Ipc declared by id with no spec at runtime (`Ipc.ref`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcRef {
    pub kind: String,
    pub id: String,
}

impl IpcRef {
    pub fn into_token(self) -> Token {
        Token::IpcRef(self)
    }
}

impl Ipc {
    /// Creates an Ipc token from its schemas (`Ipc.define`).
    pub fn define(spec: IpcSpec) -> Self {
        Self {
            id: spec.id.clone(),
            spec,
        }
    }

    /// Declares an Ipc by id without loading its schemas (`Ipc.ref`).
    pub fn r#ref(id: impl Into<String>) -> IpcRef {
        IpcRef {
            kind: "ipc".to_owned(),
            id: id.into(),
        }
    }

    pub fn into_token(self) -> Token {
        Token::Ipc(self)
    }
}

/// A dependency one extension provides and others declare in `uses` or `requires`.
#[derive(Clone)]
pub enum Token {
    Contract { id: String },
    Ipc(Ipc),
    IpcRef(IpcRef),
}

impl Token {
    pub fn id(&self) -> &str {
        match self {
            Self::Contract { id } => id,
            Self::Ipc(ipc) => &ipc.id,
            Self::IpcRef(r) => &r.id,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::Contract { .. } => "contract",
            Self::Ipc(_) | Self::IpcRef(_) => "ipc",
        }
    }

    pub fn is_ipc(&self) -> bool {
        matches!(self, Self::Ipc(_) | Self::IpcRef(_))
    }

    pub fn is_ipc_ref(&self) -> bool {
        matches!(self, Self::IpcRef(_))
    }

    /// Two tokens represent the same contract/IPC if their kind and id match.
    pub fn same_identity(&self, other: &Self) -> bool {
        self.kind() == other.kind() && self.id() == other.id()
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Contract { id } => f
                .debug_struct("Contract")
                .field("kind", &"contract")
                .field("id", id)
                .finish(),
            Self::Ipc(ipc) => f
                .debug_struct("Ipc")
                .field("kind", &"ipc")
                .field("id", &ipc.id)
                .finish(),
            Self::IpcRef(r) => f
                .debug_struct("IpcRef")
                .field("kind", &r.kind)
                .field("id", &r.id)
                .finish(),
        }
    }
}

impl PartialEq for Token {
    fn eq(&self, other: &Self) -> bool {
        self.same_identity(other) && self.is_ipc_ref() == other.is_ipc_ref()
    }
}

impl Eq for Token {}

/// Tokens by the name the context exposes them under.
pub type Tokens = BTreeMap<String, Token>;

/// The value a token gives its users: a contract value or an IPC client handle (`TokenValue<T>`).
pub type TokenValue<T> = T;

/// A stored value's writable draft (`Mutable<T>` in `core.ts`).
pub type Mutable<T> = T;

/// The tokens a definition declares under `provides`, `uses`, or `requires` (`Declared<D, K>`).
pub type Declared = Tokens;

/// The stores a definition declares, window and main alike (`DeclaredStores<D>`).
pub type DeclaredStores = BTreeMap<String, StoreEntry>;

/// The id a token declares (`TokenId<T>`).
pub type TokenId = String;

/// Tokens exposed on `ctx.uses`: `provides` merged with `uses` (`Usable<D>`).
pub type Usable = Tokens;

/// Compile/validation result for a single extension definition (`DefinitionCheck<D>`).
pub type DefinitionCheck = Result<Definition, DefinitionError>;

/// Compile/validation result for a process composition (`Composition<Ds>`).
pub type Composition = Result<Vec<Definition>, CompositionError>;

/// Verification result ensuring every renderer IPC has a main-process provider (`IpcsProvided<R, M>`).
pub type IpcsProvided = Result<(), MissingMain>;

/// Why an inactive `Live` provider is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InactiveReason {
    Disabled,
    Failed,
    Blocked,
    Restarting,
}

impl InactiveReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Failed => "failed",
            Self::Blocked => "blocked",
            Self::Restarting => "restarting",
        }
    }
}

pub type LiveReader<T> = Arc<dyn Fn() -> Live<T> + Send + Sync>;

/// Marked `Live` accessor mirroring `Live.accessor` / `Live.is`.
pub struct LiveAccessor<T> {
    read: LiveReader<T>,
    marked: bool,
}

impl<T> Clone for LiveAccessor<T> {
    fn clone(&self) -> Self {
        Self {
            read: Arc::clone(&self.read),
            marked: self.marked,
        }
    }
}

impl<T> LiveAccessor<T> {
    pub fn get(&self) -> Live<T> {
        (self.read)()
    }

    pub fn is_marked(&self) -> bool {
        self.marked
    }
}

impl<T> Live<T> {
    /// Marks an accessor as one `ctx.uses` holds (`Live.accessor`).
    pub fn accessor(read: impl Fn() -> Live<T> + Send + Sync + 'static) -> LiveAccessor<T> {
        LiveAccessor {
            read: Arc::new(read),
            marked: true,
        }
    }

    /// Whether the accessor was created with `Live::accessor` (`Live.is`).
    pub fn is(source: &LiveAccessor<T>) -> bool {
        source.is_marked()
    }

    pub fn inactive(reason: InactiveReason) -> Self {
        Self::Inactive {
            reason: reason.as_str().to_owned(),
        }
    }
}

/// Identifies the window an Ipc call came from.
#[derive(Clone, Debug)]
pub struct Caller {
    pub window: u64,
    pub signal: AbortSignal,
}

pub type IpcMethodFuture = Pin<Box<dyn Future<Output = Result<Value, String>> + Send>>;
pub type IpcMethodHandler = Arc<dyn Fn(Value, Caller) -> IpcMethodFuture + Send + Sync>;
pub type IpcStateFn = Arc<dyn Fn(u64) -> Value + Send + Sync>;

/// Main-process implementation passed to `ctx.provide(ipc, impl)`.
#[derive(Clone, Default)]
pub struct IpcImpl {
    pub methods: BTreeMap<String, IpcMethodHandler>,
    pub state: Option<IpcStateFn>,
}

/// Returned by `ctx.provide(ipc, impl)` in main.
pub trait IpcProvider: Send + Sync {
    fn changed(&self, window: Option<u64>);
    fn emit(&self, name: &str, data: Value, window: Option<u64>) -> Result<(), String>;
    fn dispose(&self);
}

/// Base context surface available to window and main entries alike.
pub trait BaseContext {
    fn id(&self) -> &str;
    fn t(&self, key: &str, params: Option<&Params>) -> String;
    fn plural(&self, key: &str, count: u64, params: Option<&Params>) -> String;
}

pub type StorePickFn = Arc<dyn Fn(Option<&Value>) -> Option<Value> + Send + Sync>;

/// An older home of a stored window value, imported once into a store that has no value yet.
#[derive(Clone)]
pub enum StoreFrom {
    Key(String),
    Picked {
        key: String,
        sessions: Option<String>,
        pick: StorePickFn,
    },
}

impl fmt::Debug for StoreFrom {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Key(k) => f.debug_tuple("Key").field(k).finish(),
            Self::Picked { key, sessions, .. } => f
                .debug_struct("Picked")
                .field("key", key)
                .field("sessions", sessions)
                .field("pick", &"<fn>")
                .finish(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StoreScope {
    Global,
    Session,
}

/// A window store declared in `Extension.define({ stores })`.
#[derive(Clone)]
pub struct StoreDeclaration {
    pub scope: StoreScope,
    pub schema: CodecFn,
    pub initial: Value,
    pub from: Vec<StoreFrom>,
}

impl fmt::Debug for StoreDeclaration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoreDeclaration")
            .field("scope", &self.scope)
            .field("initial", &self.initial)
            .field("from", &self.from)
            .finish()
    }
}

/// An older home of a main store's value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MainStoreFrom {
    Settings {
        settings: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        file: Option<String>,
    },
    State {
        state: (String, String),
    },
}

/// A main-process store declared in `Extension.define({ stores })`.
#[derive(Clone)]
pub struct MainStoreDeclaration {
    pub scope: &'static str,
    pub schema: CodecFn,
    pub initial: Value,
    pub from: Vec<MainStoreFrom>,
}

impl fmt::Debug for MainStoreDeclaration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MainStoreDeclaration")
            .field("scope", &self.scope)
            .field("initial", &self.initial)
            .field("from", &self.from)
            .finish()
    }
}

/// Either a window store or a main-process store in `Definition.stores`.
#[derive(Clone, Debug)]
pub enum StoreEntry {
    Window(StoreDeclaration),
    Main(MainStoreDeclaration),
}

/// Namespace of store declaration builders matching `Store` in `core.ts`.
pub struct Store;

impl Store {
    pub fn global(schema: CodecFn, initial: Value, from: Vec<StoreFrom>) -> StoreDeclaration {
        StoreDeclaration {
            scope: StoreScope::Global,
            schema,
            initial,
            from,
        }
    }

    pub fn session(schema: CodecFn, initial: Value, from: Vec<StoreFrom>) -> StoreDeclaration {
        StoreDeclaration {
            scope: StoreScope::Session,
            schema,
            initial,
            from,
        }
    }

    pub fn main(
        schema: CodecFn,
        initial: Value,
        from: Vec<MainStoreFrom>,
    ) -> MainStoreDeclaration {
        MainStoreDeclaration {
            scope: "main",
            schema,
            initial,
            from,
        }
    }
}

/// Stored state handle mirroring `Persisted<T, V>` in `core.ts`.
pub trait Persisted<T> {
    fn value(&self) -> Option<T>;
    fn ready(&self) -> bool;
    fn update(&self, mutate: Box<dyn FnOnce(&mut T)>);
    fn set(&self, next: T);
}

/// An extension's manifest: its id, what it provides and depends on, its stored state, and its entries.
#[derive(Clone, Debug, Default)]
pub struct Definition {
    pub id: String,
    pub legacy: Vec<String>,
    pub os: Option<Vec<Os>>,
    pub i18n: Option<Catalog>,
    pub provides: Tokens,
    pub uses: Tokens,
    pub requires: Tokens,
    pub stores: BTreeMap<String, StoreEntry>,
    pub has_renderer: bool,
    pub has_main: bool,
}

/// `Extension.define` error: a key that names one token in `provides` and another in `uses`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict(pub String);

/// `Extension.compose` error: a `requires` token that no extension in the composition provides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missing(pub String);

/// `Extension.compose` error: a token that two extensions in the composition provide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Duplicate(pub String);

/// `Extension.compose` error: two definitions use the same extension id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DuplicateExtension(pub String);

/// `IpcsProvided` error: a window `provides`, `uses`, or `requires` of an Ipc that no main entry provides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingMain(pub String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DefinitionError {
    ConflictingKey(Conflict),
    IpcRefInRequires(String),
}

impl fmt::Display for DefinitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ConflictingKey(Conflict(key)) => {
                write!(f, "conflicting key in provides and uses: {key}")
            }
            Self::IpcRefInRequires(key) => {
                write!(f, "Ipc.ref is not allowed in requires: {key}")
            }
        }
    }
}

impl std::error::Error for DefinitionError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompositionError {
    DuplicateExtension(DuplicateExtension),
    MissingProvider(Missing),
    DuplicateProvider(Duplicate),
    IpcRefInRequires(String),
}

impl fmt::Display for CompositionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateExtension(DuplicateExtension(id)) => {
                write!(f, "duplicate extension id: {id}")
            }
            Self::MissingProvider(Missing(id)) => {
                write!(f, "missing provider for required token: {id}")
            }
            Self::DuplicateProvider(Duplicate(id)) => {
                write!(f, "duplicate provider for token: {id}")
            }
            Self::IpcRefInRequires(key) => {
                write!(f, "Ipc.ref is not allowed in requires: {key}")
            }
        }
    }
}

impl std::error::Error for CompositionError {}

/// Defines and composes extensions (`Extension` namespace in `core.ts`).
pub struct Extension;

impl Extension {
    /// Validates and returns an extension manifest (`Extension.define`).
    /// Rejects keys that name different tokens in `provides` and `uses` (`Conflict`),
    /// and rejects `IpcRef` entries in `requires`.
    pub fn define(definition: Definition) -> Result<Definition, DefinitionError> {
        for (key, provided) in &definition.provides {
            if let Some(used) = definition.uses.get(key)
                && !provided.same_identity(used)
            {
                return Err(DefinitionError::ConflictingKey(Conflict(key.clone())));
            }
        }
        for (key, required) in &definition.requires {
            if required.is_ipc_ref() {
                return Err(DefinitionError::IpcRefInRequires(key.clone()));
            }
        }
        Ok(definition)
    }

    /// Validates and returns a process composition (`Extension.compose`).
    /// Rejects duplicate extension ids (`DuplicateExtension`), missing `requires` providers
    /// (`Missing`), and duplicate token providers (`Duplicate`).
    pub fn compose(definitions: Vec<Definition>) -> Result<Vec<Definition>, CompositionError> {
        let mut seen_extensions = HashSet::new();
        for def in &definitions {
            if !seen_extensions.insert(def.id.clone()) {
                return Err(CompositionError::DuplicateExtension(DuplicateExtension(
                    def.id.clone(),
                )));
            }
            for (key, required) in &def.requires {
                if required.is_ipc_ref() {
                    return Err(CompositionError::IpcRefInRequires(key.clone()));
                }
            }
        }

        let mut providers: HashMap<&str, usize> = HashMap::new();
        for def in &definitions {
            for token in def.provides.values() {
                *providers.entry(token.id()).or_insert(0) += 1;
            }
        }

        for def in &definitions {
            for token in def.requires.values() {
                if !providers.contains_key(token.id()) {
                    return Err(CompositionError::MissingProvider(Missing(
                        token.id().to_owned(),
                    )));
                }
            }
        }

        for def in &definitions {
            for token in def.provides.values() {
                if providers.get(token.id()).copied().unwrap_or(0) > 1 {
                    return Err(CompositionError::DuplicateProvider(Duplicate(
                        token.id().to_owned(),
                    )));
                }
            }
        }

        Ok(definitions)
    }

    /// Computes `ctx.uses` tokens: every token of `provides`, merged with `uses` (`Usable<D>`).
    pub fn usable(definition: &Definition) -> Tokens {
        let mut out = definition.provides.clone();
        for (k, v) in &definition.uses {
            out.insert(k.clone(), v.clone());
        }
        out
    }

    /// Verifies every Ipc declared in `renderer` (`provides`, `uses`, or `requires`) is provided
    /// by a definition in `main` with `has_main == true` (`IpcsProvided<R, M>`).
    pub fn ipcs_provided(renderer: &[Definition], main: &[Definition]) -> Result<(), MissingMain> {
        let main_provided: HashSet<&str> = main
            .iter()
            .filter(|def| def.has_main)
            .flat_map(|def| def.provides.values())
            .filter(|token| token.is_ipc())
            .map(Token::id)
            .collect();

        for def in renderer {
            let all_tokens = def
                .provides
                .values()
                .chain(def.uses.values())
                .chain(def.requires.values());
            for token in all_tokens {
                if token.is_ipc() && !main_provided.contains(token.id()) {
                    return Err(MissingMain(token.id().to_owned()));
                }
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::AtomicUsize;

    fn passthrough_codec() -> CodecFn {
        Arc::new(Ok)
    }

    #[test]
    fn defines_registries_contracts_ipcs_and_stores() {
        let badge: Registry<String> = Registry::define("details.badge");
        assert_eq!(badge.kind, "registry");
        assert_eq!(badge.id, "details.badge");

        let tree: Contract<()> = Contract::define("file.tree");
        assert_eq!(tree.kind, "contract");
        assert_eq!(tree.id, "file.tree");

        let ipc = Ipc::define(IpcSpec {
            id: "pairing".to_owned(),
            ..Default::default()
        });
        assert_eq!(ipc.id, "pairing");

        let ipc_ref = Ipc::r#ref("browser.pane");
        assert_eq!(ipc_ref.kind, "ipc");
        assert_eq!(ipc_ref.id, "browser.pane");

        let global_store = Store::global(
            passthrough_codec(),
            json!({ "shown": true }),
            vec![StoreFrom::Key("extension.summary.prefs".to_owned())],
        );
        assert_eq!(global_store.scope, StoreScope::Global);

        let session_store = Store::session(passthrough_codec(), json!({ "open": [] }), vec![]);
        assert_eq!(session_store.scope, StoreScope::Session);

        let main_store = Store::main(
            passthrough_codec(),
            json!(false),
            vec![MainStoreFrom::State {
                state: ("opencode.settings".to_owned(), "keepScreenActive".to_owned()),
            }],
        );
        assert_eq!(main_store.scope, "main");
    }

    #[test]
    fn live_accessor_and_once_cleanup_semantics() {
        let accessor = Live::accessor(|| Live::Active {
            value: 42usize,
            generation: 1,
        });
        assert!(Live::is(&accessor));
        assert_eq!(
            accessor.get(),
            Live::Active {
                value: 42,
                generation: 1
            }
        );

        let count = Arc::new(AtomicUsize::new(0));
        let count_cb = Arc::clone(&count);
        let cleanup = OnceCleanup::new(move || {
            count_cb.fetch_add(1, Ordering::SeqCst);
        });
        assert!(cleanup.is_active());
        cleanup.call();
        cleanup.call();
        assert!(!cleanup.is_active());
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn validates_definition_conflicts_composition_and_main_ipcs() {
        let file_tree = Contract::<()>::define("file.tree").into_token();
        let changes = Contract::<()>::define("review.changes").into_token();
        let pane_ipc = Ipc::define(IpcSpec {
            id: "browser.pane".to_owned(),
            ..Default::default()
        })
        .into_token();
        let pane_ref = Ipc::r#ref("browser.pane").into_token();

        let conflicting = Definition {
            id: "bad".to_owned(),
            provides: BTreeMap::from([("tree".to_owned(), file_tree.clone())]),
            uses: BTreeMap::from([("tree".to_owned(), changes.clone())]),
            ..Default::default()
        };
        assert_eq!(
            Extension::define(conflicting).unwrap_err(),
            DefinitionError::ConflictingKey(Conflict("tree".to_owned()))
        );

        let same_key_same_token = Definition {
            id: "browser".to_owned(),
            provides: BTreeMap::from([("pane".to_owned(), pane_ref.clone())]),
            uses: BTreeMap::from([("pane".to_owned(), pane_ipc.clone())]),
            has_renderer: true,
            ..Default::default()
        };
        let browser_def = Extension::define(same_key_same_token).unwrap();
        assert!(Extension::usable(&browser_def).contains_key("pane"));

        let requires_ref = Definition {
            id: "bad-req".to_owned(),
            requires: BTreeMap::from([("pane".to_owned(), pane_ref)]),
            ..Default::default()
        };
        assert_eq!(
            Extension::define(requires_ref).unwrap_err(),
            DefinitionError::IpcRefInRequires("pane".to_owned())
        );

        let provider = Extension::define(Definition {
            id: "file".to_owned(),
            provides: BTreeMap::from([("tree".to_owned(), file_tree.clone())]),
            has_renderer: true,
            ..Default::default()
        })
        .unwrap();
        let consumer = Extension::define(Definition {
            id: "review".to_owned(),
            requires: BTreeMap::from([("tree".to_owned(), file_tree.clone())]),
            has_renderer: true,
            ..Default::default()
        })
        .unwrap();
        assert!(Extension::compose(vec![provider.clone(), consumer.clone()]).is_ok());

        // Missing provider
        assert_eq!(
            Extension::compose(vec![consumer]).unwrap_err(),
            CompositionError::MissingProvider(Missing("file.tree".to_owned()))
        );

        // Duplicate extension id
        assert_eq!(
            Extension::compose(vec![provider.clone(), provider.clone()]).unwrap_err(),
            CompositionError::DuplicateExtension(DuplicateExtension("file".to_owned()))
        );

        // Duplicate token provider
        let other_provider = Extension::define(Definition {
            id: "file-alt".to_owned(),
            provides: BTreeMap::from([("tree".to_owned(), file_tree)]),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            Extension::compose(vec![provider, other_provider]).unwrap_err(),
            CompositionError::DuplicateProvider(Duplicate("file.tree".to_owned()))
        );

        // IpcsProvided check
        assert_eq!(
            Extension::ipcs_provided(std::slice::from_ref(&browser_def), &[]),
            Err(MissingMain("browser.pane".to_owned()))
        );
        let main_browser = Definition {
            id: "browser".to_owned(),
            provides: BTreeMap::from([("pane".to_owned(), pane_ipc)]),
            has_main: true,
            ..Default::default()
        };
        assert_eq!(
            Extension::ipcs_provided(&[browser_def], &[main_browser]),
            Ok(())
        );
    }

    #[test]
    fn exposes_sdk_core_type_aliases() {
        let token_val: TokenValue<u32> = 7;
        let mut draft: Mutable<u32> = token_val;
        draft += 1;
        assert_eq!(draft, 8);

        let token_id: TokenId = "review.changes".to_owned();
        let declared: Declared = BTreeMap::from([(
            "changes".to_owned(),
            Contract::<()>::define(token_id).into_token(),
        )]);
        let usable: Usable = declared.clone();
        assert_eq!(usable.len(), 1);

        let stores: DeclaredStores = BTreeMap::new();
        assert!(stores.is_empty());

        let def_check: DefinitionCheck = Extension::define(Definition {
            id: "review".to_owned(),
            provides: declared,
            ..Default::default()
        });
        let def = def_check.unwrap();
        let comp: Composition = Extension::compose(vec![def.clone()]);
        assert_eq!(comp.unwrap().len(), 1);

        let ipcs: IpcsProvided = Extension::ipcs_provided(&[def], &[]);
        assert!(ipcs.is_ok());
    }
}
