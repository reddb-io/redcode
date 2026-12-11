//! 1:1 port of `packages/app/src/runtime/extension/stores.ts`.

use crate::gui_extensions::sdk::core::{Persisted, StoreFrom};
use crate::runtime::extension::host_apis::{OwnerDispose, create_root, has_owner, on_cleanup};
use crate::runtime::persistence::storage::{CopyFrom, Persist, PersistTarget};
use crate::runtime::server::scope::SessionStateKey;
use crate::schema::location::Ref as LocationRef;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;

pub const UPDATE_RETURN_ERROR: &str =
    "Persisted.update must not return a value. Use set(next) to replace the value.";

/// Future signalling that an async storage hydration read has finished.
pub type InitLoadFuture = Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;

/// Callback invoked after a store mutation or replacement (`set` in `persistedHandle`).
pub type SetStoreCallback<T> = Arc<dyn Fn(&T) + Send + Sync>;

type QueuedWrite<T> = Box<dyn FnOnce(&mut T) -> Result<(), String> + Send>;
type DeferredOp<T> = Box<dyn FnOnce(&PersistedHandle<T>) + Send>;

/// Reactive source returning the currently opened [`PersistedHandle`] (`Accessor<Persisted<T> | undefined>`).
pub type DeferredStoreSource<T> = Arc<dyn Fn() -> Option<PersistedHandle<T>> + Send + Sync>;

/// Factory opening a [`PersistedHandle`] once a session's directory is known.
pub type OpenLocatedStoreFn<T> = Arc<dyn Fn() -> PersistedHandle<T> + Send + Sync>;

/// Factory opening a [`PersistedHandle`] for a specific live session reference.
pub type OpenSessionStoreFn<T> = Arc<dyn Fn(&LiveSessionRef) -> PersistedHandle<T> + Send + Sync>;

/// Reactive list of open-tab session references.
pub type SessionsListAccessor = Arc<dyn Fn() -> Vec<LiveSessionRef> + Send + Sync>;

/// Reactive currently-routed session reference.
pub type CurrentSessionAccessor = Arc<dyn Fn() -> Option<LiveSessionRef> + Send + Sync>;

/// Snapshot of a session's reactive properties read by extension stores.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LiveSessionSnapshot {
    pub key: String,
    pub id: String,
    pub tab: String,
    pub server_id: String,
    pub pending: bool,
    pub location: Option<LocationRef>,
}

/// Reactive reader returning a [`LiveSessionSnapshot`].
pub type LiveSessionReader = Arc<dyn Fn() -> LiveSessionSnapshot + Send + Sync>;

/// Reactive session reference whose `tab`, `server_id`, `pending`, and `location` follow live state.
#[derive(Clone)]
pub struct LiveSessionRef {
    key: String,
    id: String,
    read: LiveSessionReader,
}

impl LiveSessionRef {
    pub fn new(
        key: impl Into<String>,
        id: impl Into<String>,
        read: impl Fn() -> LiveSessionSnapshot + Send + Sync + 'static,
    ) -> Self {
        Self {
            key: key.into(),
            id: id.into(),
            read: Arc::new(read),
        }
    }

    pub fn from_static(snapshot: LiveSessionSnapshot) -> Self {
        let key = snapshot.key.clone();
        let id = snapshot.id.clone();
        Self::new(key, id, move || snapshot.clone())
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn snapshot(&self) -> LiveSessionSnapshot {
        (self.read)()
    }

    pub fn tab(&self) -> String {
        self.snapshot().tab
    }

    pub fn server_id(&self) -> String {
        self.snapshot().server_id
    }

    pub fn pending(&self) -> bool {
        self.snapshot().pending
    }

    pub fn location(&self) -> Option<LocationRef> {
        self.snapshot().location
    }
}

/// The storage key of an extension's store: the extension id is its namespace (`storeName`).
pub fn store_name(extension: &str, key: &str) -> String {
    format!("extension.{extension}.{key}")
}

/// Where `Storage.store` keeps an extension's app-wide store, with the older keys it imports
/// (`globalStoreTarget`).
pub fn global_store_target(
    extension: &str,
    key: &str,
    from: Option<&[StoreFrom]>,
) -> PersistTarget {
    let mut target = Persist::global(store_name(extension, key));
    target.copy_from = Some(store_imports(from, None));
    target
}

/// A store's `from` in the form persistence takes, in order. For a session store, an app key
/// holding every session's state under one field imports only that session's entry (`storeImports`).
pub fn store_imports(
    from: Option<&[StoreFrom]>,
    session: Option<&SessionStateKey>,
) -> Vec<CopyFrom> {
    let Some(items) = from else {
        return Vec::new();
    };
    items
        .iter()
        .map(|item| {
            session
                .and_then(|session_key| session_copy(item, session_key))
                .unwrap_or_else(|| copy_spec(item))
        })
        .collect()
}

fn copy_spec(from: &StoreFrom) -> CopyFrom {
    match from {
        StoreFrom::Key(key) => CopyFrom {
            key: key.clone(),
            storage: None,
            pick: None,
        },
        StoreFrom::Picked { key, pick, .. } => {
            let pick_fn = Arc::clone(pick);
            CopyFrom {
                key: key.clone(),
                storage: None,
                pick: Some(Arc::new(move |value: &Value| pick_fn(Some(value)))),
            }
        }
    }
}

fn session_copy(from: &StoreFrom, session: &SessionStateKey) -> Option<CopyFrom> {
    let StoreFrom::Picked {
        key,
        sessions: Some(field),
        pick,
    } = from
    else {
        return None;
    };

    let field_name = field.clone();
    let session_str = session.as_str().to_owned();
    let pick_fn = Arc::clone(pick);

    Some(CopyFrom {
        key: key.clone(),
        storage: Persist::global(key).storage,
        pick: Some(Arc::new(move |value: &Value| {
            let entry = value
                .as_object()
                .and_then(|obj| obj.get(&field_name))
                .and_then(Value::as_object)
                .and_then(|sessions_map| sessions_map.get(&session_str));
            pick_fn(entry)
        })),
    })
}

// ---------------------------------------------------------------------------
// persistedHandle & whenLoaded
// ---------------------------------------------------------------------------

struct LoadGate {
    result: Mutex<Option<Result<(), String>>>,
    notify: Notify,
}

impl LoadGate {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            result: Mutex::new(None),
            notify: Notify::new(),
        })
    }

    fn settle(&self, outcome: Result<(), String>) {
        let mut guard = self.result.lock().unwrap();
        if guard.is_none() {
            *guard = Some(outcome);
            drop(guard);
            self.notify.notify_waiters();
        }
    }

    async fn wait(&self) -> Result<(), String> {
        loop {
            let notified = self.notify.notified();
            if let Some(outcome) = self.result.lock().unwrap().clone() {
                return outcome;
            }
            notified.await;
        }
    }
}

struct PersistedHandleState<T> {
    loaded: bool,
    queue: Vec<QueuedWrite<T>>,
    pending_init: Option<InitLoadFuture>,
}

struct PersistedHandleInner<T> {
    store: Arc<Mutex<T>>,
    set: Option<SetStoreCallback<T>>,
    state: Mutex<PersistedHandleState<T>>,
    load_gate: Option<Arc<LoadGate>>,
}

impl<T: Clone + Send + Sync + 'static> PersistedHandleInner<T> {
    fn apply_write(&self, mutate: QueuedWrite<T>) -> Result<(), String> {
        let snapshot = {
            let mut guard = self.store.lock().unwrap();
            let mut draft = guard.clone();
            mutate(&mut draft)?;
            *guard = draft.clone();
            draft
        };
        if let Some(ref set_cb) = self.set {
            set_cb(&snapshot);
        }
        Ok(())
    }

    fn finish_init(&self, init_outcome: Result<(), String>) -> Result<(), String> {
        if let Err(err) = init_outcome {
            if let Some(ref gate) = self.load_gate {
                gate.settle(Err(err.clone()));
            }
            return Err(err);
        }

        let queued = {
            let mut state = self.state.lock().unwrap();
            std::mem::take(&mut state.queue)
        };

        for apply in queued {
            if let Err(err) = self.apply_write(apply) {
                if let Some(ref gate) = self.load_gate {
                    gate.settle(Err(err.clone()));
                }
                return Err(err);
            }
        }

        self.state.lock().unwrap().loaded = true;
        if let Some(ref gate) = self.load_gate {
            gate.settle(Ok(()));
        }
        Ok(())
    }
}

/// Input to [`persisted_handle`].
pub struct PersistedHandleInput<T> {
    pub store: Arc<Mutex<T>>,
    /// Optional persistence setter invoked after every applied mutation or replacement.
    pub set: Option<SetStoreCallback<T>>,
    /// The storage read; `None` when storage answered synchronously.
    pub init: Option<InitLoadFuture>,
}

/// What `Storage.store` returns: a `Persisted` whose `update` and `set` wait for load, then apply
/// in call order (`persistedHandle`).
pub struct PersistedHandle<T> {
    inner: Arc<PersistedHandleInner<T>>,
}

impl<T> Clone for PersistedHandle<T> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<T: Clone + Send + Sync + 'static> PersistedHandle<T> {
    pub fn value(&self) -> Option<T> {
        if !self.inner.state.lock().unwrap().loaded {
            return None;
        }
        Some(self.inner.store.lock().unwrap().clone())
    }

    pub fn ready(&self) -> bool {
        self.inner.state.lock().unwrap().loaded
    }

    /// Mutates the store in place (or queues the mutation in call order until load finishes).
    pub fn update(&self, mutate: impl FnOnce(&mut T) + Send + 'static) {
        let _ = self.update_checked(move |draft| {
            mutate(draft);
            Ok(())
        });
    }

    /// Mutates the store in place, enforcing the SDK contract that `update` must not return a
    /// replacement value (returning [`UPDATE_RETURN_ERROR`] immediately when loaded, or rejecting
    /// [`when_loaded`] when queued before load).
    pub fn update_checked(
        &self,
        mutate: impl FnOnce(&mut T) -> Result<(), String> + Send + 'static,
    ) -> Result<(), String> {
        {
            let mut state = self.inner.state.lock().unwrap();
            if !state.loaded {
                state.queue.push(Box::new(mutate));
                return Ok(());
            }
        }
        self.inner.apply_write(Box::new(mutate))
    }

    /// Helper mirroring JS `handle.update((draft) => maybeReplacement)`: rejects with
    /// [`UPDATE_RETURN_ERROR`] when the callback returns `Some(_)`.
    pub fn update_returning<R>(
        &self,
        mutate: impl FnOnce(&mut T) -> Option<R> + Send + 'static,
    ) -> Result<(), String> {
        self.update_checked(move |draft| {
            if mutate(draft).is_some() {
                return Err(UPDATE_RETURN_ERROR.to_owned());
            }
            Ok(())
        })
    }

    /// Replaces the entire stored value (or queues the replacement in call order until load finishes).
    pub fn set(&self, next: T) {
        let _ = self.update_checked(move |draft| {
            *draft = next;
            Ok(())
        });
    }
}

impl<T: Clone + Send + Sync + 'static> Persisted<T> for PersistedHandle<T> {
    fn value(&self) -> Option<T> {
        PersistedHandle::value(self)
    }

    fn ready(&self) -> bool {
        PersistedHandle::ready(self)
    }

    fn update(&self, mutate: Box<dyn FnOnce(&mut T)>) {
        let snapshot = {
            let mut guard = self.inner.store.lock().unwrap();
            mutate(&mut guard);
            guard.clone()
        };
        if self.inner.state.lock().unwrap().loaded
            && let Some(ref set_cb) = self.inner.set
        {
            set_cb(&snapshot);
        }
    }

    fn set(&self, next: T) {
        PersistedHandle::set(self, next);
    }
}

/// Builds a [`PersistedHandle`] whose `update` and `set` wait for `init`, then apply in call order
/// (`persistedHandle`).
pub fn persisted_handle<T: Clone + Send + Sync + 'static>(
    input: PersistedHandleInput<T>,
) -> PersistedHandle<T> {
    let sync_ready = input.init.is_none();
    let load_gate = if sync_ready {
        None
    } else {
        Some(LoadGate::new())
    };

    let mut init_fut = input.init;
    let inner = Arc::new(PersistedHandleInner {
        store: input.store,
        set: input.set,
        state: Mutex::new(PersistedHandleState {
            loaded: sync_ready,
            queue: Vec::new(),
            pending_init: None,
        }),
        load_gate,
    });

    if let Some(fut) = init_fut.take() {
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            let inner_for_task = Arc::clone(&inner);
            rt.spawn(async move {
                let outcome = fut.await;
                let _ = inner_for_task.finish_init(outcome);
            });
        } else {
            inner.state.lock().unwrap().pending_init = Some(fut);
        }
    }

    PersistedHandle { inner }
}

/// Settles once a handle from [`persisted_handle`] has loaded; returns `Err` when its storage read
/// or a queued contract-violating mutation failed (`whenLoaded`).
pub async fn when_loaded<T: Clone + Send + Sync + 'static>(
    handle: &PersistedHandle<T>,
) -> Result<(), String> {
    let pending = handle.inner.state.lock().unwrap().pending_init.take();
    if let Some(fut) = pending {
        let outcome = fut.await;
        return handle.inner.finish_init(outcome);
    }

    let gate = handle.inner.load_gate.clone();
    match gate {
        Some(gate) => gate.wait().await,
        None => Ok(()),
    }
}

// ---------------------------------------------------------------------------
// deferredHandle
// ---------------------------------------------------------------------------

/// A `Persisted` over a store that opens later: `value()` is `None` and `ready()` is `false` until
/// `source` returns one, and changes made before then wait and apply in order (`deferredHandle`).
pub struct DeferredHandle<T> {
    source: DeferredStoreSource<T>,
    queue: Arc<Mutex<Vec<DeferredOp<T>>>>,
}

impl<T> Clone for DeferredHandle<T> {
    fn clone(&self) -> Self {
        Self {
            source: Arc::clone(&self.source),
            queue: Arc::clone(&self.queue),
        }
    }
}

impl<T: Clone + Send + Sync + 'static> DeferredHandle<T> {
    /// Checks `source` and hands any queued pre-open writes to it in call order.
    pub fn sync(&self) -> Option<PersistedHandle<T>> {
        let current = (self.source)()?;
        let pending = {
            let mut guard = self.queue.lock().unwrap();
            if guard.is_empty() {
                Vec::new()
            } else {
                std::mem::take(&mut *guard)
            }
        };
        for apply in pending {
            apply(&current);
        }
        Some(current)
    }

    pub fn value(&self) -> Option<T> {
        self.sync().and_then(|current| current.value())
    }

    pub fn ready(&self) -> bool {
        self.sync().is_some_and(|current| current.ready())
    }

    pub fn update(&self, mutate: impl FnOnce(&mut T) + Send + 'static) {
        if let Some(current) = self.sync() {
            current.update(mutate);
            return;
        }
        self.queue
            .lock()
            .unwrap()
            .push(Box::new(move |opened| opened.update(mutate)));
    }

    pub fn update_checked(
        &self,
        mutate: impl FnOnce(&mut T) -> Result<(), String> + Send + 'static,
    ) -> Result<(), String> {
        if let Some(current) = self.sync() {
            return current.update_checked(mutate);
        }
        self.queue.lock().unwrap().push(Box::new(move |opened| {
            let _ = opened.update_checked(mutate);
        }));
        Ok(())
    }

    pub fn update_returning<R>(
        &self,
        mutate: impl FnOnce(&mut T) -> Option<R> + Send + 'static,
    ) -> Result<(), String> {
        self.update_checked(move |draft| {
            if mutate(draft).is_some() {
                return Err(UPDATE_RETURN_ERROR.to_owned());
            }
            Ok(())
        })
    }

    pub fn set(&self, next: T) {
        if let Some(current) = self.sync() {
            current.set(next);
            return;
        }
        self.queue
            .lock()
            .unwrap()
            .push(Box::new(move |opened| opened.set(next)));
    }
}

impl<T: Clone + Send + Sync + 'static> Persisted<T> for DeferredHandle<T> {
    fn value(&self) -> Option<T> {
        DeferredHandle::value(self)
    }

    fn ready(&self) -> bool {
        DeferredHandle::ready(self)
    }

    fn update(&self, mutate: Box<dyn FnOnce(&mut T)>) {
        if let Some(current) = self.sync() {
            Persisted::update(&current, mutate);
        }
    }

    fn set(&self, next: T) {
        DeferredHandle::set(self, next);
    }
}

/// Builds a [`DeferredHandle`] over a store accessor that may return `None` initially
/// (`deferredHandle`).
pub fn deferred_handle<T: Clone + Send + Sync + 'static>(
    source: DeferredStoreSource<T>,
) -> DeferredHandle<T> {
    let handle = DeferredHandle {
        source,
        queue: Arc::new(Mutex::new(Vec::new())),
    };
    let _ = handle.sync();
    handle
}

// ---------------------------------------------------------------------------
// locatedHandle
// ---------------------------------------------------------------------------

struct LocatedState<T> {
    last_directory: Option<String>,
    current: Option<PersistedHandle<T>>,
    dispose: Option<OwnerDispose>,
}

/// A store of one session, which needs the session's location: it opens once the location is
/// known, and again in a new directory (`locatedHandle`).
pub struct LocatedHandle<T> {
    deferred: DeferredHandle<T>,
    located_state: Arc<Mutex<LocatedState<T>>>,
}

impl<T> Clone for LocatedHandle<T> {
    fn clone(&self) -> Self {
        Self {
            deferred: self.deferred.clone(),
            located_state: Arc::clone(&self.located_state),
        }
    }
}

impl<T: Clone + Send + Sync + 'static> LocatedHandle<T> {
    /// Synchronizes with the session's current directory and hands over queued writes.
    pub fn sync(&self) {
        let _ = self.deferred.sync();
    }

    pub fn value(&self) -> Option<T> {
        self.deferred.value()
    }

    pub fn ready(&self) -> bool {
        self.deferred.ready()
    }

    pub fn update(&self, mutate: impl FnOnce(&mut T) + Send + 'static) {
        self.deferred.update(mutate);
    }

    pub fn update_checked(
        &self,
        mutate: impl FnOnce(&mut T) -> Result<(), String> + Send + 'static,
    ) -> Result<(), String> {
        self.deferred.update_checked(mutate)
    }

    pub fn update_returning<R>(
        &self,
        mutate: impl FnOnce(&mut T) -> Option<R> + Send + 'static,
    ) -> Result<(), String> {
        self.deferred.update_returning(mutate)
    }

    pub fn set(&self, next: T) {
        self.deferred.set(next);
    }

    /// Disposes the currently open directory store, if any.
    pub fn dispose(&self) {
        let dispose = {
            let mut state = self.located_state.lock().unwrap();
            state.last_directory = None;
            state.current = None;
            state.dispose.take()
        };
        if let Some(d) = dispose {
            d.dispose();
        }
    }
}

impl<T: Clone + Send + Sync + 'static> Persisted<T> for LocatedHandle<T> {
    fn value(&self) -> Option<T> {
        LocatedHandle::value(self)
    }

    fn ready(&self) -> bool {
        LocatedHandle::ready(self)
    }

    fn update(&self, mutate: Box<dyn FnOnce(&mut T)>) {
        Persisted::update(&self.deferred, mutate);
    }

    fn set(&self, next: T) {
        LocatedHandle::set(self, next);
    }
}

/// Builds a [`LocatedHandle`] for one session (`locatedHandle`).
/// When called inside [`crate::runtime::extension::host_apis::create_root`], disposes with the owner.
pub fn located_handle<T: Clone + Send + Sync + 'static>(
    session: LiveSessionRef,
    open: OpenLocatedStoreFn<T>,
) -> LocatedHandle<T> {
    let located_state = Arc::new(Mutex::new(LocatedState {
        last_directory: None,
        current: None,
        dispose: None,
    }));

    let state_for_source = Arc::clone(&located_state);
    let source: DeferredStoreSource<T> = Arc::new(move || {
        let dir = session
            .location()
            .map(|loc| loc.directory.as_str().to_owned());

        let (needs_update, prev_dispose) = {
            let mut state = state_for_source.lock().unwrap();
            if state.last_directory == dir {
                return state.current.clone();
            }
            state.last_directory = dir.clone();
            state.current = None;
            (dir.is_some(), state.dispose.take())
        };

        if let Some(old_dispose) = prev_dispose {
            old_dispose.dispose();
        }

        if !needs_update {
            return None;
        }

        let (opened, owner_dispose) = create_root(|dispose| (open(), dispose));
        let mut state = state_for_source.lock().unwrap();
        state.current = Some(opened.clone());
        state.dispose = Some(owner_dispose);
        Some(opened)
    });

    let deferred = deferred_handle(source);
    let handle = LocatedHandle {
        deferred,
        located_state,
    };

    if has_owner() {
        let cleanup_handle = handle.clone();
        on_cleanup(move || cleanup_handle.dispose());
    }

    handle
}

// ---------------------------------------------------------------------------
// createSessionStore
// ---------------------------------------------------------------------------

/// Reactive session-list inputs to [`create_session_store`].
#[derive(Clone)]
pub struct SessionStoreSessions {
    pub list: SessionsListAccessor,
    pub current: CurrentSessionAccessor,
}

/// Input to [`create_session_store`].
#[derive(Clone)]
pub struct SessionStoreInput<T> {
    pub open: OpenSessionStoreFn<T>,
    pub sessions: SessionStoreSessions,
}

struct SessionStoreEntry<T> {
    handle: Arc<LocatedHandle<T>>,
    dispose: OwnerDispose,
}

struct SessionStoreInner<T> {
    open: OpenSessionStoreFn<T>,
    sessions: SessionStoreSessions,
    entries: Mutex<HashMap<String, SessionStoreEntry<T>>>,
    /// Keys a tab has listed while their store was open; only these can close.
    listed: Mutex<HashSet<String>>,
}

/// A declared session store: one handle per session, opened through [`located_handle`]
/// (`createSessionStore`).
pub struct SessionStore<T> {
    inner: Arc<SessionStoreInner<T>>,
}

impl<T> Clone for SessionStore<T> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<T: Clone + Send + Sync + 'static> SessionStore<T> {
    /// Returns the per-session handle for `session`, reusing an existing handle for the same key.
    pub fn get(&self, session: LiveSessionRef) -> Arc<LocatedHandle<T>> {
        let key = session.key().to_owned();
        if let Some(existing) = self.inner.entries.lock().unwrap().get(&key) {
            return Arc::clone(&existing.handle);
        }

        let id = session.id().to_owned();
        let list_fn = Arc::clone(&self.inner.sessions.list);
        let fallback = session;
        let key_for_read = key.clone();
        // The first ref stands in until the host lists the key, and again if its tab closes before
        // the store drops.
        let live_ref = LiveSessionRef::new(key.clone(), id, move || {
            list_fn()
                .into_iter()
                .find(|item| item.key() == key_for_read)
                .unwrap_or_else(|| fallback.clone())
                .snapshot()
        });

        let open_fn = Arc::clone(&self.inner.open);
        let live_for_open = live_ref.clone();
        let (handle, dispose) = create_root(|dispose| {
            let located = located_handle(
                live_ref,
                Arc::new(move || open_fn(&live_for_open)),
            );
            (Arc::new(located), dispose)
        });

        {
            let mut entries = self.inner.entries.lock().unwrap();
            if let Some(existing) = entries.get(&key) {
                let existing_handle = Arc::clone(&existing.handle);
                drop(entries);
                dispose.dispose();
                return existing_handle;
            }
            entries.insert(
                key.clone(),
                SessionStoreEntry {
                    handle: Arc::clone(&handle),
                    dispose,
                },
            );
        }

        // Listed already, it closes with its tab.
        if (self.inner.sessions.list)()
            .iter()
            .any(|item| item.key() == key)
        {
            self.inner.listed.lock().unwrap().insert(key);
        }

        handle
    }

    /// Drops the stores of sessions whose tabs closed, keeping the routed session and any session
    /// no tab has listed yet; also synchronizes all remaining session handles with their locations.
    pub fn sync(&self) {
        let keys: HashSet<String> = (self.inner.sessions.list)()
            .into_iter()
            .map(|session| session.key().to_owned())
            .collect();
        let routed = (self.inner.sessions.current)().map(|session| session.key().to_owned());

        let (to_dispose, remaining_handles): (Vec<OwnerDispose>, Vec<Arc<LocatedHandle<T>>>) = {
            let mut entries = self.inner.entries.lock().unwrap();
            let mut listed = self.inner.listed.lock().unwrap();
            let mut dropped_keys = Vec::new();

            for key in entries.keys() {
                if keys.contains(key) {
                    listed.insert(key.clone());
                    continue;
                }
                if routed.as_deref() == Some(key.as_str()) || !listed.contains(key) {
                    continue;
                }
                dropped_keys.push(key.clone());
            }

            let mut disposes = Vec::with_capacity(dropped_keys.len());
            for key in dropped_keys {
                if let Some(entry) = entries.remove(&key) {
                    disposes.push(entry.dispose);
                }
                listed.remove(&key);
            }

            let remaining = entries
                .values()
                .map(|entry| Arc::clone(&entry.handle))
                .collect();
            (disposes, remaining)
        };

        for dispose in to_dispose {
            dispose.dispose();
        }
        for handle in remaining_handles {
            handle.sync();
        }
    }

    /// Disposes every open session store and clears all tracking state.
    pub fn dispose(&self) {
        let disposes: Vec<OwnerDispose> = {
            let mut entries = self.inner.entries.lock().unwrap();
            let mut listed = self.inner.listed.lock().unwrap();
            listed.clear();
            entries.drain().map(|(_, entry)| entry.dispose).collect()
        };
        for dispose in disposes {
            dispose.dispose();
        }
    }
}

/// Builds a declared session store (`createSessionStore`).
/// When called inside [`crate::runtime::extension::host_apis::create_root`], disposes with the owner.
pub fn create_session_store<T: Clone + Send + Sync + 'static>(
    input: SessionStoreInput<T>,
) -> SessionStore<T> {
    let store = SessionStore {
        inner: Arc::new(SessionStoreInner {
            open: input.open,
            sessions: input.sessions,
            entries: Mutex::new(HashMap::new()),
            listed: Mutex::new(HashSet::new()),
        }),
    };
    if has_owner() {
        let cleanup_store = store.clone();
        on_cleanup(move || cleanup_store.dispose());
    }
    store
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::persistence::storage::{
        KvStorage, MemoryKvStorage, PersistencePlatformHost, SyncStorage, persisted, remove_persisted,
    };
    use crate::runtime::platform::platform::PlatformKind;
    use crate::runtime::server::scope::{ServerScope, SessionRouteKey};
    use crate::schema::schema::AbsolutePath;
    use serde::{Deserialize, Serialize};
    use serde_json::json;
    use tokio::sync::oneshot;

    fn loc(dir: &str) -> LocationRef {
        LocationRef {
            directory: AbsolutePath::new(dir),
            workspace_id: None,
        }
    }

    fn reactive_session(
        key: &str,
        location: Arc<Mutex<Option<LocationRef>>>,
    ) -> LiveSessionRef {
        let key_owned = key.to_owned();
        let id = key
            .split_once('\n')
            .map_or_else(|| key.to_owned(), |(_, id)| id.to_owned());
        let id_owned = id.clone();
        let key_for_snap = key_owned.clone();
        LiveSessionRef::new(key_owned, id, move || LiveSessionSnapshot {
            key: key_for_snap.clone(),
            id: id_owned.clone(),
            tab: String::new(),
            server_id: "server".to_owned(),
            pending: false,
            location: location.lock().unwrap().clone(),
        })
    }

    #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
    struct Items {
        items: Vec<String>,
    }

    #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
    struct Noted {
        items: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    }

    #[test]
    fn store_name_and_session_imports_match_ts_specification() {
        assert_eq!(store_name("details", "prefs"), "extension.details.prefs");

        let route = SessionRouteKey::from_route(Some("cmVwbw"), Some("ses_1")).unwrap();
        let session_key = SessionStateKey::from(&ServerScope::local(), &route).unwrap();

        let from = vec![
            StoreFrom::Key("legacy.plain".to_owned()),
            StoreFrom::Picked {
                key: "layout".to_owned(),
                sessions: Some("bySession".to_owned()),
                pick: Arc::new(|entry| entry.and_then(|v| v.get("scroll")).cloned()),
            },
        ];

        let imports = store_imports(Some(&from), Some(&session_key));
        assert_eq!(imports.len(), 2);
        assert_eq!(imports[0].key, "legacy.plain");
        assert_eq!(imports[0].storage, None);
        assert!(imports[0].pick.is_none());

        assert_eq!(imports[1].key, "layout");
        assert_eq!(imports[1].storage.as_deref(), Some("opencode.global.dat"));
        let pick = imports[1].pick.as_ref().unwrap();
        let picked = pick(&json!({
            "bySession": {
                session_key.as_str(): { "scroll": 42 }
            }
        }));
        assert_eq!(picked, Some(json!(42)));
        assert_eq!(pick(&json!({ "bySession": {} })), None);
        assert_eq!(pick(&json!("not-an-object")), None);
    }

    // 1:1 port of the globalStoreTarget migration rows in `packages/app/test-browser/extension-migrations.test.ts`
    #[test]
    fn global_store_target_imports_legacy_built_in_extension_stores() {
        let kv = Arc::new(MemoryKvStorage::new());
        let host = PersistencePlatformHost {
            kind: PlatformKind::Web,
            window_id: None,
            local_storage: Arc::clone(&kv) as Arc<dyn KvStorage>,
            draft_remove: None,
        };

        let run_import = |extension: &str,
                          name: &str,
                          from: &[StoreFrom],
                          home: &str,
                          seed: &[(&str, Value)]|
         -> Value {
            kv.clear();
            remove_persisted(&global_store_target(extension, name, None), &host);
            for (k, v) in seed {
                kv.set_raw(*k, serde_json::to_string(v).unwrap());
            }
            let target = global_store_target(extension, name, Some(from));
            let (cfg, storage) = persisted(target, &host, |raw| {
                serde_json::from_str::<Value>(raw)
                    .ok()
                    .and_then(|v| serde_json::to_string(&v).ok())
            })
            .unwrap();
            let _ = storage.get_item(&cfg.key);
            kv.get_raw(home)
                .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
                .unwrap_or(Value::Null)
        };

        // 1. namespace extension.summary.* -> extension.details.*
        assert_eq!(
            run_import(
                "details",
                "prefs",
                &[StoreFrom::Key("extension.summary.prefs".to_owned())],
                "opencode.global.dat:extension.details.prefs",
                &[(
                    "opencode.global.dat:extension.summary.prefs",
                    json!({ "projectExpanded": false, "serverExpanded": false }),
                )],
            ),
            json!({ "projectExpanded": false, "serverExpanded": false })
        );

        // 2. settings sessionSummary -> extension.details.prefs
        assert_eq!(
            run_import(
                "details",
                "prefs",
                &[StoreFrom::Picked {
                    key: "settings.v3".to_owned(),
                    sessions: None,
                    pick: Arc::new(|v| v.and_then(|o| o.get("sessionSummary")).cloned()),
                }],
                "opencode.global.dat:extension.details.prefs",
                &[(
                    "settings.v3",
                    json!({ "sessionSummary": { "projectExpanded": false, "serverExpanded": true } }),
                )],
            ),
            json!({ "projectExpanded": false, "serverExpanded": true })
        );

        // 3. layout review.diffStyle from unprefixed layout when newer lacks it -> extension.review.diff
        assert_eq!(
            run_import(
                "review",
                "diff",
                &[StoreFrom::Picked {
                    key: "layout".to_owned(),
                    sessions: None,
                    pick: Arc::new(|v| {
                        v.and_then(|o| o.get("review"))
                            .and_then(|r| r.get("diffStyle"))
                            .map(|style| json!({ "diffStyle": style }))
                    }),
                }],
                "opencode.global.dat:extension.review.diff",
                &[
                    (
                        "opencode.global.dat:layout",
                        json!({ "fileTree": { "opened": true } }),
                    ),
                    ("layout", json!({ "review": { "diffStyle": "unified" } })),
                ],
            ),
            json!({ "diffStyle": "unified" })
        );

        // 4. Preferences releaseNotes -> extension.updater.releaseNotes
        assert_eq!(
            run_import(
                "updater",
                "releaseNotes",
                &[StoreFrom::Picked {
                    key: "settings.v3".to_owned(),
                    sessions: None,
                    pick: Arc::new(|v| {
                        v.and_then(|o| o.get("general"))
                            .and_then(|g| g.get("releaseNotes"))
                            .map(|enabled| json!({ "enabled": enabled }))
                    }),
                }],
                "opencode.global.dat:extension.updater.releaseNotes",
                &[("settings.v3", json!({ "general": { "releaseNotes": false } }))],
            ),
            json!({ "enabled": false })
        );

        // 5. Preferences mobileDiffWrap -> extension.review.mobileDiff
        assert_eq!(
            run_import(
                "review",
                "mobileDiff",
                &[StoreFrom::Picked {
                    key: "settings.v3".to_owned(),
                    sessions: None,
                    pick: Arc::new(|v| {
                        v.and_then(|o| o.get("general"))
                            .and_then(|g| g.get("mobileDiffWrap"))
                            .map(|wrap| json!({ "wrap": wrap }))
                    }),
                }],
                "opencode.global.dat:extension.review.mobileDiff",
                &[("settings.v3", json!({ "general": { "mobileDiffWrap": false } }))],
            ),
            json!({ "wrap": false })
        );

        // 6. What's New highlights.v1 -> extension.updater.seen
        assert_eq!(
            run_import(
                "updater",
                "seen",
                &[StoreFrom::Key("highlights.v1".to_owned())],
                "opencode.global.dat:extension.updater.seen",
                &[("highlights.v1", json!({ "version": "2.0.20" }))],
            ),
            json!({ "version": "2.0.20" })
        );
    }

    // 1:1 port of `packages/app/test-browser/extension-primitives.test.ts` (lines 251-329)
    #[tokio::test]
    async fn store_writes_made_while_held_or_unlocated_apply_in_order_and_reject_invalid_replacement()
    {
        for (initial_location, invalid) in [
            (Some(loc("/repo")), false),
            (None, false),
            (Some(loc("/repo")), true),
        ] {
            let (held_tx, held_rx) = oneshot::channel::<()>();
            let held_rx = Arc::new(Mutex::new(Some(held_rx)));
            let location = Arc::new(Mutex::new(initial_location));
            let opened = Arc::new(Mutex::new(Vec::<PersistedHandle<Items>>::new()));
            let opened_for_open = Arc::clone(&opened);
            let rx_for_open = Arc::clone(&held_rx);

            let store = create_session_store(SessionStoreInput {
                open: Arc::new(move |_| {
                    let data = Arc::new(Mutex::new(Items::default()));
                    let data_for_init = Arc::clone(&data);
                    let rx = rx_for_open.lock().unwrap().take();
                    let handle = persisted_handle(PersistedHandleInput {
                        store: data,
                        set: None,
                        init: Some(Box::pin(async move {
                            if let Some(rx) = rx {
                                let _ = rx.await;
                            }
                            *data_for_init.lock().unwrap() = Items {
                                items: vec!["stored".to_owned()],
                            };
                            Ok(())
                        })),
                    });
                    opened_for_open.lock().unwrap().push(handle.clone());
                    handle
                }),
                sessions: SessionStoreSessions {
                    list: Arc::new(Vec::new),
                    current: Arc::new(|| None),
                },
            });

            let handle = store.get(reactive_session("server\nses_store", Arc::clone(&location)));

            if invalid {
                handle
                    .update_returning(|_| Some(Items { items: vec!["wrong".to_owned()] }))
                    .unwrap();
                let _ = held_tx.send(());
                let handles = opened.lock().unwrap().clone();
                assert_eq!(handles.len(), 1);
                let err = when_loaded(&handles[0]).await.unwrap_err();
                assert!(err.contains("Use set"), "unexpected error: {err}");
                store.dispose();
                continue;
            }

            handle.update(|draft| draft.items.push("discarded".to_owned()));
            handle.set(Items {
                items: vec!["replacement".to_owned()],
            });
            handle.update(|draft| draft.items.push("first".to_owned()));
            handle.update(|draft| draft.items.push("second".to_owned()));

            assert_eq!(handle.value(), None);
            assert!(!handle.ready());

            *location.lock().unwrap() = Some(loc("/repo"));
            store.sync();
            let _ = held_tx.send(());

            let handles = opened.lock().unwrap().clone();
            assert_eq!(handles.len(), 1);
            when_loaded(&handles[0]).await.unwrap();

            assert_eq!(
                handle.value(),
                Some(Items {
                    items: vec![
                        "replacement".to_owned(),
                        "first".to_owned(),
                        "second".to_owned(),
                    ],
                })
            );
            assert!(handle.ready());
            store.dispose();
        }
    }

    // 1:1 port of `packages/app/test-browser/extension-primitives.test.ts` (lines 331-369)
    #[test]
    fn store_writes_edit_replace_and_reject_returned_replacement_synchronously() {
        let kv = Arc::new(MemoryKvStorage::new());
        let storage_key = "opencode.global.dat:extension-update-test";
        let initial = Noted {
            items: vec!["a".to_owned()],
            note: Some("kept".to_owned()),
        };

        let make_handle = || {
            kv.set_raw(storage_key, serde_json::to_string(&initial).unwrap());
            let data = Arc::new(Mutex::new(initial.clone()));
            let kv_write = Arc::clone(&kv);
            persisted_handle(PersistedHandleInput {
                store: data,
                set: Some(Arc::new(move |next: &Noted| {
                    kv_write.set_raw(storage_key, serde_json::to_string(next).unwrap());
                })),
                init: None,
            })
        };

        // 1. Draft edit preserves sibling fields.
        let handle = make_handle();
        handle.update(|draft| draft.items.push("b".to_owned()));
        let expected_edit = Noted {
            items: vec!["a".to_owned(), "b".to_owned()],
            note: Some("kept".to_owned()),
        };
        assert_eq!(handle.value(), Some(expected_edit.clone()));
        assert_eq!(
            serde_json::from_str::<Noted>(&kv.get_raw(storage_key).unwrap()).unwrap(),
            expected_edit
        );

        // 2. set replaces whole value, dropping omitted optional fields.
        let handle = make_handle();
        handle.set(Noted {
            items: vec!["b".to_owned()],
            note: None,
        });
        let expected_set = Noted {
            items: vec!["b".to_owned()],
            note: None,
        };
        assert_eq!(handle.value(), Some(expected_set.clone()));
        assert_eq!(
            serde_json::from_str::<Noted>(&kv.get_raw(storage_key).unwrap()).unwrap(),
            expected_set
        );

        // 3. update_returning rejects a returned replacement without mutating stored value.
        let handle = make_handle();
        let err = handle
            .update_returning(|_| {
                Some(Noted {
                    items: vec!["wrong".to_owned()],
                    note: None,
                })
            })
            .unwrap_err();
        assert!(err.contains("Use set"), "unexpected error: {err}");
        assert_eq!(handle.value(), Some(initial.clone()));
        assert_eq!(
            serde_json::from_str::<Noted>(&kv.get_raw(storage_key).unwrap()).unwrap(),
            initial
        );
    }

    // 1:1 port of `packages/app/test-browser/extension-primitives.test.ts` (lines 371-413)
    #[test]
    fn store_remove_reinitializes_and_never_reimports_older_key() {
        let kv = Arc::new(MemoryKvStorage::new());
        let host = PersistencePlatformHost {
            kind: PlatformKind::Web,
            window_id: None,
            local_storage: Arc::clone(&kv) as Arc<dyn KvStorage>,
            draft_remove: None,
        };

        let open_items = |ext: &str, from: &[StoreFrom]| -> Vec<String> {
            let target = global_store_target(ext, "items", Some(from));
            let (cfg, storage) = persisted(target, &host, |raw| {
                serde_json::from_str::<Items>(raw)
                    .ok()
                    .and_then(|v| serde_json::to_string(&v).ok())
            })
            .unwrap();
            storage
                .get_item(&cfg.key)
                .and_then(|raw| serde_json::from_str::<Items>(&raw).ok())
                .map_or_else(Vec::new, |v| v.items)
        };

        // Case 1: store whose older key was never imported -> older key removed too.
        kv.clear();
        kv.set_raw("old-ext1", serde_json::to_string(&json!({ "items": ["old"] })).unwrap());
        let from_plain = vec![StoreFrom::Key("old-ext1".to_owned())];
        remove_persisted(&global_store_target("ext1", "items", Some(&from_plain)), &host);
        assert_eq!(open_items("ext1", &from_plain), Vec::<String>::new());
        assert_eq!(kv.get_raw("old-ext1"), None);

        // Case 2: store that picked from a shared key -> shared key kept, tombstone blocks reimport.
        kv.clear();
        let shared_seed = json!({ "prefs": { "items": ["old"] }, "other": 1 });
        kv.set_raw("shared-ext2", serde_json::to_string(&shared_seed).unwrap());
        let from_shared = vec![StoreFrom::Picked {
            key: "shared-ext2".to_owned(),
            sessions: None,
            pick: Arc::new(|v| v.and_then(|o| o.get("prefs")).cloned()),
        }];
        let imported = open_items("ext2", &from_shared);
        assert_eq!(imported, vec!["old".to_owned()]);
        remove_persisted(&global_store_target("ext2", "items", Some(&from_shared)), &host);
        assert_eq!(open_items("ext2", &from_shared), Vec::<String>::new());
        assert_eq!(
            serde_json::from_str::<Value>(&kv.get_raw("shared-ext2").unwrap()).unwrap(),
            shared_seed
        );
    }

    // 1:1 port of `packages/app/test-browser/extension-primitives.test.ts` (lines 415-446)
    #[test]
    fn a_session_store_follows_the_hosts_live_ref_for_its_key_not_the_object_it_first_opened_with()
    {
        let first_loc = Arc::new(Mutex::new(Some(loc("/before"))));
        let first = reactive_session("server\nses_live", first_loc);

        let live_loc = Arc::new(Mutex::new(Some(loc("/before"))));
        let listed = reactive_session("server\nses_live", Arc::clone(&live_loc));
        let opened = Arc::new(Mutex::new(Vec::<String>::new()));
        let opened_cb = Arc::clone(&opened);

        let listed_for_sessions = listed.clone();
        let first_for_sessions = first.clone();
        let store = create_session_store(SessionStoreInput {
            open: Arc::new(move |target| {
                let dir = target
                    .location()
                    .map(|l| l.directory.as_str().to_owned())
                    .unwrap_or_default();
                opened_cb.lock().unwrap().push(dir.clone());
                persisted_handle(PersistedHandleInput {
                    store: Arc::new(Mutex::new(dir)),
                    set: None,
                    init: None,
                })
            }),
            sessions: SessionStoreSessions {
                list: Arc::new(move || vec![listed_for_sessions.clone()]),
                current: Arc::new(move || Some(first_for_sessions.clone())),
            },
        });

        let handle = store.get(first);
        assert_eq!(handle.value().as_deref(), Some("/before"));

        *live_loc.lock().unwrap() = Some(loc("/after"));
        store.sync();
        assert_eq!(handle.value().as_deref(), Some("/after"));
        assert_eq!(
            *opened.lock().unwrap(),
            vec!["/before".to_owned(), "/after".to_owned()]
        );
        store.dispose();
    }

    // 1:1 port of `packages/app/test-browser/extension-primitives.test.ts` (lines 448-509)
    #[test]
    fn a_session_store_opened_through_each_routed_session_reads_that_session_a_to_b_to_a() {
        let routed = Arc::new(Mutex::new("a".to_owned()));
        let located = Arc::new(Mutex::new(HashSet::from(["a".to_owned()])));

        let make_view = |id: &str| {
            let id_owned = id.to_owned();
            let located_ref = Arc::clone(&located);
            let key = format!("server\n{id}");
            let key_for_snap = key.clone();
            let id_for_snap = id_owned.clone();
            LiveSessionRef::new(key, id_owned, move || {
                let has_loc = located_ref.lock().unwrap().contains(&id_for_snap);
                LiveSessionSnapshot {
                    key: key_for_snap.clone(),
                    id: id_for_snap.clone(),
                    tab: String::new(),
                    server_id: "server".to_owned(),
                    pending: false,
                    location: has_loc.then(|| loc(&format!("/{id_for_snap}"))),
                }
            })
        };

        let view_a = make_view("a");
        let view_b = make_view("b");
        let current_view = {
            let routed = Arc::clone(&routed);
            let va = view_a.clone();
            let vb = view_b.clone();
            Arc::new(move || match routed.lock().unwrap().as_str() {
                "a" => Some(va.clone()),
                "b" => Some(vb.clone()),
                _ => None,
            })
        };

        let opened = Arc::new(Mutex::new(Vec::<String>::new()));
        let opened_cb = Arc::clone(&opened);
        let store = create_session_store(SessionStoreInput {
            open: Arc::new(move |target| {
                let dir = target
                    .location()
                    .map(|l| l.directory.as_str().to_owned())
                    .unwrap_or_default();
                opened_cb.lock().unwrap().push(dir.clone());
                persisted_handle(PersistedHandleInput {
                    store: Arc::new(Mutex::new(dir)),
                    set: None,
                    init: None,
                })
            }),
            sessions: SessionStoreSessions {
                list: Arc::new(Vec::new),
                current: current_view.clone(),
            },
        });

        let a = store.get(current_view().unwrap());
        *routed.lock().unwrap() = "b".to_owned();
        let b = store.get(current_view().unwrap());
        let pending = vec![a.value(), b.value()];

        located.lock().unwrap().insert("b".to_owned());
        store.sync();
        let known = vec![a.value(), b.value()];

        *routed.lock().unwrap() = "a".to_owned();
        let again = store.get(current_view().unwrap());
        let back = vec![again.value(), b.value()];

        assert_eq!(pending, vec![Some("/a".to_owned()), None]);
        assert_eq!(known, vec![Some("/a".to_owned()), Some("/b".to_owned())]);
        assert_eq!(back, vec![Some("/a".to_owned()), Some("/b".to_owned())]);
        assert!(Arc::ptr_eq(&again, &a));
        assert_eq!(
            *opened.lock().unwrap(),
            vec!["/a".to_owned(), "/b".to_owned()]
        );
        store.dispose();
    }

    // 1:1 port of `packages/app/test-browser/extension-primitives.test.ts` (lines 511-558)
    #[test]
    fn a_routed_session_store_survives_before_its_tab_is_listed_while_a_closed_tabs_store_is_dropped()
    {
        let v_routed = reactive_session(
            "server\nrouted",
            Arc::new(Mutex::new(Some(loc("/routed")))),
        );
        let v_closed = reactive_session(
            "server\nclosed",
            Arc::new(Mutex::new(Some(loc("/closed")))),
        );
        let v_new = reactive_session("server\nnew", Arc::new(Mutex::new(Some(loc("/new")))));

        let listed = Arc::new(Mutex::new(vec![v_closed.clone()]));
        let current = Arc::new(Mutex::new(Some(v_routed.clone())));
        let ended = Arc::new(Mutex::new(Vec::<String>::new()));

        let listed_reader = Arc::clone(&listed);
        let current_reader = Arc::clone(&current);
        let ended_cb = Arc::clone(&ended);
        let store = create_session_store(SessionStoreInput {
            open: Arc::new(move |target| {
                let key = target.key().to_owned();
                let ended_cleanup = Arc::clone(&ended_cb);
                let key_for_cleanup = key.clone();
                on_cleanup(move || {
                    ended_cleanup.lock().unwrap().push(key_for_cleanup);
                });
                persisted_handle(PersistedHandleInput {
                    store: Arc::new(Mutex::new(key)),
                    set: None,
                    init: None,
                })
            }),
            sessions: SessionStoreSessions {
                list: Arc::new(move || listed_reader.lock().unwrap().clone()),
                current: Arc::new(move || current_reader.lock().unwrap().clone()),
            },
        });

        let routed = store.get(v_routed.clone());
        let closed = store.get(v_closed.clone());
        let fresh = store.get(v_new.clone());

        // Deep link preloads before titlebar lists its tab; another tab closes in that window.
        listed.lock().unwrap().clear();
        store.sync();
        assert!(Arc::ptr_eq(&store.get(v_routed.clone()), &routed));
        assert!(Arc::ptr_eq(&store.get(v_new.clone()), &fresh));
        assert_eq!(*ended.lock().unwrap(), vec![v_closed.key().to_owned()]);
        assert!(!Arc::ptr_eq(&store.get(v_closed.clone()), &closed));

        // Once listed, the routed store still survives its tab closing until the route leaves it.
        *listed.lock().unwrap() = vec![v_routed.clone()];
        store.sync();
        listed.lock().unwrap().clear();
        store.sync();
        assert!(Arc::ptr_eq(&store.get(v_routed.clone()), &routed));

        *current.lock().unwrap() = None;
        store.sync();
        assert_eq!(
            *ended.lock().unwrap(),
            vec![v_closed.key().to_owned(), v_routed.key().to_owned()]
        );
        assert!(!Arc::ptr_eq(&store.get(v_routed.clone()), &routed));

        store.dispose();
    }
}
