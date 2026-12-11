//! 1:1 port of `packages/gui-extensions/src/sdk/reactive.ts`.
//!
//! Headless reactive helpers for GUI extensions: keyed effect execution with per-run cleanup
//! owners (`create_keyed`), latest-wins async fetching with abort cancellation (`create_latest`),
//! and per-routing-visit state (`create_visit_state`).

use super::AbortSignal;
use super::core::{Live, LiveAccessor};
use super::solid::{LifetimeContext, LifetimeState, use_extension};
use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context as TaskContext, Poll, Waker};

/// Callback registered with [`on_cleanup`] or [`CleanupScope::on_cleanup`].
pub type CleanupCallback = Box<dyn FnOnce() + Send>;

/// Plain reactive reader function returning `Some(value)` while active and `None` when inactive.
pub type KeyedReadFn<T> = Arc<dyn Fn() -> Option<T> + Send + Sync>;

/// Equality predicate used by [`create_keyed`] to decide whether a plain accessor's next value
/// represents the same key as the active run.
pub type KeyedEqualsFn<T> = Arc<dyn Fn(&T, &T) -> bool + Send + Sync>;

/// Fallback callback executed by [`create_keyed`] while the source has no active key.
pub type KeyedOtherwiseFn = Arc<dyn Fn() + Send + Sync>;

/// Effect callback executed once per active key by [`create_keyed`].
pub type KeyedRunFn<T> = Arc<dyn Fn(T) + Send + Sync>;

/// Future returned by the fetcher passed to [`create_latest`].
pub type LatestFuture<T> = Pin<Box<dyn Future<Output = Result<T, String>> + Send>>;

/// Fetcher callback accepted by [`create_latest`].
pub type LatestFetchFn<V, T> = Arc<dyn Fn(V, AbortSignal) -> LatestFuture<T> + Send + Sync>;

/// Getter half of the tuple returned by [`create_visit_state`].
pub type VisitGetter<T> = Arc<dyn Fn() -> T + Send + Sync>;

/// Setter half of the tuple returned by [`create_visit_state`].
pub type VisitSetter<T> = Arc<dyn Fn(T) + Send + Sync>;

// ---------------------------------------------------------------------------
// Per-run cleanup scope (mirrors SolidJS `createRoot` / `onCleanup` / `runWithOwner`)
// ---------------------------------------------------------------------------

struct CleanupScopeInner {
    ended: AtomicBool,
    callbacks: Mutex<Vec<CleanupCallback>>,
}

/// Owner cleanup scope created for each run of [`create_keyed`] (and its `otherwise` branch).
///
/// Mirrors the per-run root in `reactive.ts`: any cleanup registered after the scope has ended
/// runs immediately instead of leaking.
#[derive(Clone)]
pub struct CleanupScope {
    inner: Arc<CleanupScopeInner>,
}

impl Default for CleanupScope {
    fn default() -> Self {
        Self::new()
    }
}

impl CleanupScope {
    /// Creates a fresh open cleanup scope.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(CleanupScopeInner {
                ended: AtomicBool::new(false),
                callbacks: Mutex::new(Vec::new()),
            }),
        }
    }

    /// Whether this scope has already been disposed.
    pub fn ended(&self) -> bool {
        self.inner.ended.load(Ordering::SeqCst)
    }

    /// Registers a teardown callback for this scope, running it immediately if the scope already ended.
    pub fn on_cleanup(&self, cleanup: impl FnOnce() + Send + 'static) {
        let mut guard = self.inner.callbacks.lock().unwrap();
        if self.inner.ended.load(Ordering::SeqCst) {
            drop(guard);
            cleanup();
            return;
        }
        guard.push(Box::new(cleanup));
    }

    /// Marks the scope ended and executes registered cleanups once in reverse order.
    pub fn dispose(&self) {
        let callbacks = {
            let mut guard = self.inner.callbacks.lock().unwrap();
            if self.inner.ended.swap(true, Ordering::SeqCst) {
                return;
            }
            std::mem::take(&mut *guard)
        };
        for callback in callbacks.into_iter().rev() {
            callback();
        }
    }
}

thread_local! {
    static CLEANUP_SLOT: RefCell<Option<CleanupScope>> = const { RefCell::new(None) };
}

struct CleanupSlotGuard {
    previous: Option<CleanupScope>,
}

impl Drop for CleanupSlotGuard {
    fn drop(&mut self) {
        CLEANUP_SLOT.with(|cell| {
            *cell.borrow_mut() = self.previous.take();
        });
    }
}

/// Returns the active [`CleanupScope`] for the current synchronous call stack, if any.
pub fn current_cleanup_scope() -> Option<CleanupScope> {
    CLEANUP_SLOT.with(|cell| cell.borrow().clone())
}

/// Registers a teardown callback on the current [`CleanupScope`], if one is active.
pub fn on_cleanup(cleanup: impl FnOnce() + Send + 'static) {
    if let Some(scope) = current_cleanup_scope() {
        scope.on_cleanup(cleanup);
    }
}

/// Executes `run` with `scope` and `lifetime` bound as the active owner contexts.
pub fn run_with_cleanup_scope<R>(
    scope: CleanupScope,
    lifetime: LifetimeState,
    run: impl FnOnce() -> R,
) -> R {
    LifetimeContext::provide(lifetime, || {
        let previous = CLEANUP_SLOT.with(|cell| cell.borrow_mut().replace(scope));
        let _guard = CleanupSlotGuard { previous };
        run()
    })
}

// ---------------------------------------------------------------------------
// KeyedSource, KeyedValue & createKeyed
// ---------------------------------------------------------------------------

/// What [`create_keyed`] and [`create_latest`] follow: a [`Live`] accessor such as `ctx.uses.name`,
/// followed through its generations, or any plain accessor, followed by the identity/equality of its value.
pub enum KeyedSource<T: 'static> {
    /// A `Live` accessor created by `Live::accessor`, keyed strictly by active generation.
    Live(LiveAccessor<T>),
    /// A plain accessor returning `Some(value)` while active and `None` while inactive.
    Plain {
        read: KeyedReadFn<T>,
        default_eq: Option<KeyedEqualsFn<T>>,
    },
}

impl<T: 'static> Clone for KeyedSource<T> {
    fn clone(&self) -> Self {
        match self {
            Self::Live(accessor) => Self::Live(accessor.clone()),
            Self::Plain { read, default_eq } => Self::Plain {
                read: Arc::clone(read),
                default_eq: default_eq.clone(),
            },
        }
    }
}

impl<T: 'static> KeyedSource<T> {
    /// Wraps a `Live` accessor (`Live::accessor`).
    pub fn live(accessor: LiveAccessor<T>) -> Self {
        Self::Live(accessor)
    }

    /// Wraps a plain accessor whose values compare by `PartialEq` unless `KeyedOptions::equals` is supplied.
    pub fn plain(read: impl Fn() -> Option<T> + Send + Sync + 'static) -> Self
    where
        T: PartialEq,
    {
        Self::Plain {
            read: Arc::new(read),
            default_eq: Some(Arc::new(|prev: &T, next: &T| prev == next)),
        }
    }

    /// Wraps a plain accessor without default equality (every read is a new key unless `KeyedOptions::equals` matches),
    /// mirroring a JS accessor that constructs a fresh object literal on every read.
    pub fn plain_uncompared(read: impl Fn() -> Option<T> + Send + Sync + 'static) -> Self {
        Self::Plain {
            read: Arc::new(read),
            default_eq: None,
        }
    }

    /// Whether this source is a marked `Live` accessor (`Live.is` in `reactive.ts`).
    pub fn is_live(&self) -> bool {
        match self {
            Self::Live(accessor) => Live::is(accessor),
            Self::Plain { .. } => false,
        }
    }
}

impl KeyedSource<bool> {
    /// Wraps a boolean accessor where `false` is inactive and `true` is active, matching JS falsy semantics.
    pub fn from_bool(read: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        Self::plain(move || read().then_some(true))
    }
}

/// What a [`KeyedSource`] yields while it is active (`KeyedValue<S>` in `reactive.ts`).
pub type KeyedValue<T> = T;

/// Options for [`create_keyed`].
pub struct KeyedOptions<T> {
    /// Runs while the source has no key (`Live` pending/inactive, or plain accessor returning `None`/`false`).
    /// Its own owner ends when a key arrives.
    pub otherwise: Option<KeyedOtherwiseFn>,
    /// Decides whether a plain accessor's new value is the same key as the active run.
    /// A `Live` accessor always keys by generation and ignores this predicate.
    pub equals: Option<KeyedEqualsFn<T>>,
}

impl<T> Default for KeyedOptions<T> {
    fn default() -> Self {
        Self {
            otherwise: None,
            equals: None,
        }
    }
}

impl<T> Clone for KeyedOptions<T> {
    fn clone(&self) -> Self {
        Self {
            otherwise: self.otherwise.clone(),
            equals: self.equals.clone(),
        }
    }
}

enum LastKey<T> {
    Inactive,
    LiveGeneration(u64),
    PlainValue(T),
}

enum NextRun<T> {
    Inactive,
    Live { value: T, generation: u64 },
    Plain { value: T },
}

struct ActiveRun {
    lifetime: LifetimeState,
    scope: CleanupScope,
}

struct KeyedState<T> {
    initialized: bool,
    last_key: LastKey<T>,
    active_run: Option<ActiveRun>,
}

struct KeyedInner<T: 'static> {
    source: KeyedSource<T>,
    run: KeyedRunFn<T>,
    otherwise: Option<KeyedOtherwiseFn>,
    equals: Option<KeyedEqualsFn<T>>,
    disposed: AtomicBool,
    state: Mutex<KeyedState<T>>,
}

trait KeyedDriver: Send + Sync {
    fn sync(&self);
    fn dispose(&self);
    fn is_disposed(&self) -> bool;
}

impl<T: Clone + Send + Sync + 'static> KeyedDriver for KeyedInner<T> {
    fn sync(&self) {
        if self.disposed.load(Ordering::SeqCst) {
            return;
        }

        let next = match &self.source {
            KeyedSource::Live(accessor) if Live::is(accessor) => match accessor.get() {
                Live::Active { value, generation } => NextRun::Live { value, generation },
                Live::Pending | Live::Inactive { .. } => NextRun::Inactive,
            },
            KeyedSource::Live(accessor) => match accessor.get() {
                Live::Active { value, .. } => NextRun::Plain { value },
                Live::Pending | Live::Inactive { .. } => NextRun::Inactive,
            },
            KeyedSource::Plain { read, .. } => match read() {
                Some(value) => NextRun::Plain { value },
                None => NextRun::Inactive,
            },
        };

        let transition = {
            let mut state = self.state.lock().unwrap();
            if self.disposed.load(Ordering::SeqCst) {
                return;
            }

            let unchanged = if !state.initialized {
                false
            } else {
                match (&state.last_key, &next) {
                    (LastKey::Inactive, NextRun::Inactive) => true,
                    (LastKey::LiveGeneration(prev_gen), NextRun::Live { generation, .. }) => {
                        *prev_gen == *generation
                    }
                    (LastKey::PlainValue(prev_val), NextRun::Plain { value }) => {
                        if let Some(custom_eq) = &self.equals {
                            custom_eq(prev_val, value)
                        } else if let KeyedSource::Plain {
                            default_eq: Some(eq),
                            ..
                        } = &self.source
                        {
                            eq(prev_val, value)
                        } else {
                            false
                        }
                    }
                    _ => false,
                }
            };

            if unchanged {
                return;
            }

            state.initialized = true;
            let previous = state.active_run.take();

            let next_value = match next {
                NextRun::Inactive => {
                    state.last_key = LastKey::Inactive;
                    None
                }
                NextRun::Live { value, generation } => {
                    state.last_key = LastKey::LiveGeneration(generation);
                    Some(value)
                }
                NextRun::Plain { value } => {
                    state.last_key = LastKey::PlainValue(value.clone());
                    Some(value)
                }
            };

            let should_run = next_value.is_some() || self.otherwise.is_some();
            let next_owner = if should_run {
                let lifetime = LifetimeState::new();
                let scope = CleanupScope::new();
                state.active_run = Some(ActiveRun {
                    lifetime: lifetime.clone(),
                    scope: scope.clone(),
                });
                Some((lifetime, scope))
            } else {
                None
            };

            (previous, next_value, next_owner)
        };

        let (previous, next_value, next_owner) = transition;

        if let Some(prev) = previous {
            prev.lifetime.end();
            prev.scope.dispose();
        }

        if let Some((lifetime, scope)) = next_owner {
            match next_value {
                Some(value) => {
                    run_with_cleanup_scope(scope, lifetime, || (self.run)(value));
                }
                None => {
                    if let Some(otherwise) = &self.otherwise {
                        run_with_cleanup_scope(scope, lifetime, || otherwise());
                    }
                }
            }
        }
    }

    fn dispose(&self) {
        if self.disposed.swap(true, Ordering::SeqCst) {
            return;
        }
        let active = self.state.lock().unwrap().active_run.take();
        if let Some(active) = active {
            active.lifetime.end();
            active.scope.dispose();
        }
    }

    fn is_disposed(&self) -> bool {
        self.disposed.load(Ordering::SeqCst)
    }
}

/// Handle controlling a [`create_keyed`] effect.
#[derive(Clone)]
pub struct KeyedHandle {
    driver: Arc<dyn KeyedDriver>,
}

impl KeyedHandle {
    /// Re-evaluates the source and transitions runs if the active key changed.
    pub fn sync(&self) {
        self.driver.sync();
    }

    /// Ends the currently active run (marking its `LifetimeContext` ended and running its cleanups)
    /// and prevents any subsequent runs.
    pub fn dispose(&self) {
        self.driver.dispose();
    }

    /// Whether this keyed effect has been disposed.
    pub fn is_disposed(&self) -> bool {
        self.driver.is_disposed()
    }
}

/// Runs `f` once per key: each active generation of a `Live` accessor, or each distinct value of a
/// plain accessor (`createKeyed` in `reactive.ts`).
///
/// Each run, and each run of `options.otherwise` while there is no key, receives its own
/// [`LifetimeContext`] and [`CleanupScope`]. If called inside an outer [`CleanupScope`], this
/// effect automatically disposes when that parent scope ends.
pub fn create_keyed<T, F>(
    source: KeyedSource<T>,
    f: F,
    options: KeyedOptions<T>,
) -> KeyedHandle
where
    T: Clone + Send + Sync + 'static,
    F: Fn(KeyedValue<T>) + Send + Sync + 'static,
{
    let inner = Arc::new(KeyedInner {
        source,
        run: Arc::new(f),
        otherwise: options.otherwise,
        equals: options.equals,
        disposed: AtomicBool::new(false),
        state: Mutex::new(KeyedState {
            initialized: false,
            last_key: LastKey::Inactive,
            active_run: None,
        }),
    });

    let handle = KeyedHandle { driver: inner };

    if let Some(parent_scope) = current_cleanup_scope() {
        let handle_for_cleanup = handle.clone();
        parent_scope.on_cleanup(move || handle_for_cleanup.dispose());
    }

    handle.sync();
    handle
}

// ---------------------------------------------------------------------------
// createLatest
// ---------------------------------------------------------------------------

/// Point-in-time snapshot of [`LatestHandle`], matching the reactive store returned by `createLatest`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LatestState<T> {
    /// The last result; kept while a newer request runs and while the source has no value.
    pub latest: Option<T>,
    /// A request for the current value is in flight.
    pub loading: bool,
    /// The current request's rejection; `None` while loading, after a result, and while inactive.
    pub error: Option<String>,
}

impl<T> Default for LatestState<T> {
    fn default() -> Self {
        Self {
            latest: None,
            loading: false,
            error: None,
        }
    }
}

/// Handle returned by [`create_latest`], exposing `latest`, `loading`, and `error` plus source sync/dispose.
#[derive(Clone)]
pub struct LatestHandle<T> {
    state: Arc<Mutex<LatestState<T>>>,
    keyed: KeyedHandle,
}

impl<T> LatestHandle<T> {
    /// Whether a request for the current key is in flight.
    pub fn loading(&self) -> bool {
        self.state.lock().unwrap().loading
    }

    /// The current request's error, cleared while loading, on success, or while inactive.
    pub fn error(&self) -> Option<String> {
        self.state.lock().unwrap().error.clone()
    }

    /// Re-reads the underlying source; a new key aborts any in-flight request and starts a new one.
    pub fn sync(&self) {
        self.keyed.sync();
    }

    /// Aborts any in-flight request and disposes the underlying keyed effect.
    pub fn dispose(&self) {
        self.keyed.dispose();
    }
}

impl<T: Clone> LatestHandle<T> {
    /// The last resolved result, kept across reloads and inactive periods.
    pub fn latest(&self) -> Option<T> {
        self.state.lock().unwrap().latest.clone()
    }

    /// Reads `{ latest, loading, error }` atomically.
    pub fn snapshot(&self) -> LatestState<T> {
        self.state.lock().unwrap().clone()
    }
}

fn poll_once_ready<F: Future + ?Sized>(mut future: Pin<Box<F>>) -> Option<F::Output> {
    let mut cx = TaskContext::from_waker(Waker::noop());
    match future.as_mut().poll(&mut cx) {
        Poll::Ready(output) => Some(output),
        Poll::Pending => None,
    }
}

fn apply_latest_result<T>(
    state: &Mutex<LatestState<T>>,
    signal: &AbortSignal,
    result: Result<T, String>,
) {
    if signal.is_aborted() {
        return;
    }
    let mut guard = state.lock().unwrap();
    if signal.is_aborted() {
        return;
    }
    match result {
        Ok(value) => {
            guard.latest = Some(value);
            guard.loading = false;
            guard.error = None;
        }
        Err(cause) => {
            guard.loading = false;
            guard.error = Some(cause);
        }
    }
}

/// The latest result of `fetch` for the source's current value (`createLatest` in `reactive.ts`).
///
/// A new value aborts the previous request through its [`AbortSignal`] and drops its reply;
/// so does disposing the handle or its parent [`CleanupScope`]. `latest` keeps the last result meanwhile.
pub fn create_latest<V, T, F>(source: KeyedSource<V>, fetch: F) -> LatestHandle<T>
where
    V: Clone + Send + Sync + 'static,
    T: Clone + Send + Sync + 'static,
    F: Fn(KeyedValue<V>, AbortSignal) -> LatestFuture<T> + Send + Sync + 'static,
{
    let state = Arc::new(Mutex::new(LatestState::<T>::default()));
    let state_for_run = Arc::clone(&state);
    let state_for_otherwise = Arc::clone(&state);
    let fetch: LatestFetchFn<V, T> = Arc::new(fetch);

    let keyed = create_keyed(
        source,
        move |value| {
            let signal = AbortSignal::new();
            let signal_for_cleanup = signal.clone();
            on_cleanup(move || signal_for_cleanup.abort());

            {
                let mut guard = state_for_run.lock().unwrap();
                guard.loading = true;
                guard.error = None;
            }

            let future = fetch(value, signal.clone());
            let state_for_task = Arc::clone(&state_for_run);

            if let Ok(rt) = tokio::runtime::Handle::try_current() {
                rt.spawn(async move {
                    let result = future.await;
                    apply_latest_result(&state_for_task, &signal, result);
                });
            } else if let Some(result) = poll_once_ready(future) {
                apply_latest_result(&state_for_task, &signal, result);
            }
        },
        KeyedOptions {
            otherwise: Some(Arc::new(move || {
                let mut guard = state_for_otherwise.lock().unwrap();
                guard.loading = false;
                guard.error = None;
            })),
            equals: None,
        },
    );

    LatestHandle { state, keyed }
}

// ---------------------------------------------------------------------------
// createVisitState
// ---------------------------------------------------------------------------

struct VisitSlot<V, T> {
    visit: Option<V>,
    value: T,
}

/// State that returns to `initial` whenever `visit()` changes or is `None`.
///
/// Generalizes [`create_visit_state`] for any routing visit identity (e.g., `VisitToken` from
/// `MountedSession.visit`).
pub fn create_visit_state_for_visit<V, T>(
    visit: impl Fn() -> Option<V> + Send + Sync + 'static,
    initial: T,
) -> (VisitGetter<T>, VisitSetter<T>)
where
    V: PartialEq + Send + Sync + 'static,
    T: Clone + Send + Sync + 'static,
{
    let visit = Arc::new(visit);
    let slot = Arc::new(Mutex::new(VisitSlot {
        visit: None,
        value: initial.clone(),
    }));

    let visit_for_get = Arc::clone(&visit);
    let slot_for_get = Arc::clone(&slot);
    let initial_for_get = initial;
    let get: VisitGetter<T> = Arc::new(move || {
        let current_visit = visit_for_get();
        let guard = slot_for_get.lock().unwrap();
        if guard.visit.is_some() && guard.visit == current_visit {
            guard.value.clone()
        } else {
            initial_for_get.clone()
        }
    });

    let set: VisitSetter<T> = Arc::new(move |next: T| {
        let current_visit = visit();
        let mut guard = slot.lock().unwrap();
        guard.visit = current_visit;
        guard.value = next;
    });

    (get, set)
}

/// State that returns to `initial` on every routing visit of the current session
/// (`createVisitState` in `reactive.ts`).
///
/// Must be called inside an extension contribution or setup so [`use_extension`] resolves.
pub fn create_visit_state<T>(initial: T) -> Result<(VisitGetter<T>, VisitSetter<T>), String>
where
    T: Clone + Send + Sync + 'static,
{
    let ctx = use_extension()?;
    Ok(create_visit_state_for_visit(
        move || ctx.sessions().current().map(|session| session.key),
        initial,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::context::{
        Appearance, Context, Desktop, DialogHandle, DialogOpenOptions, DialogRenderFn, Dialogs,
        FontKind, HostBoolFuture, HostVoidFuture, KeyEventInput, Keybinds, Layout, LinkExistsFuture,
        Links, Locale, RemoveStoreOptions, Review, Router, SaveFileInput, Screen, ServerRef,
        Servers, SessionRef, Sessions, Storage, StoreOptions, System, Workspaces, WritingDirection,
    };
    use crate::gui_extensions::sdk::core::{
        BaseContext, Build, Cleanup, InactiveReason, Params, Persisted, Token,
    };
    use crate::gui_extensions::sdk::host_apis::VisitToken;
    use crate::gui_extensions::sdk::registries::Link;
    use crate::gui_extensions::sdk::solid::ExtensionContext;
    use crate::gui_extensions::sdk::{Embeds, MountedSession, SessionScreen};
    use crate::runtime::extension::embeds::{EmbedsInput, create_embeds};
    use crate::runtime::extension::host_apis::{
        DockPlacement, OpenOptions, PanelState, ReviewAction, ReviewAnnotationSource, ReviewLens,
        ScrollOffset, WorkspaceRemovedHandler,
    };
    use crate::schema::session::Info as SessionInfo;
    use serde_json::Value;
    use std::any::Any;
    use std::sync::atomic::AtomicUsize;
    use tokio::sync::oneshot;

    #[test]
    fn create_keyed_follows_live_generations_and_ignores_custom_equals() {
        let state: Arc<Mutex<Live<String>>> = Arc::new(Mutex::new(Live::Pending));
        let state_read = Arc::clone(&state);
        let live_source = KeyedSource::live(Live::accessor(move || state_read.lock().unwrap().clone()));
        assert!(live_source.is_live());

        let events: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let captured_scopes: Arc<Mutex<Vec<(CleanupScope, LifetimeState)>>> =
            Arc::new(Mutex::new(Vec::new()));

        let events_run = Arc::clone(&events);
        let scopes_run = Arc::clone(&captured_scopes);
        let events_other = Arc::clone(&events);

        let handle = create_keyed(
            live_source,
            move |value| {
                let life = LifetimeContext::current().expect("lifetime context present");
                let scope = current_cleanup_scope().expect("cleanup scope present");
                assert!(!life.ended());
                scopes_run.lock().unwrap().push((scope, life.clone()));

                events_run.lock().unwrap().push(format!("start:{value}"));
                let events_cleanup = Arc::clone(&events_run);
                let value_cleanup = value.clone();
                on_cleanup(move || {
                    assert!(life.ended(), "lifetime ends before scope cleanups run");
                    events_cleanup
                        .lock()
                        .unwrap()
                        .push(format!("end:{value_cleanup}"));
                });
            },
            KeyedOptions {
                otherwise: Some(Arc::new(move || {
                    events_other.lock().unwrap().push("otherwise:start".to_owned());
                    let events_other_end = Arc::clone(&events_other);
                    on_cleanup(move || {
                        events_other_end
                            .lock()
                            .unwrap()
                            .push("otherwise:end".to_owned());
                    });
                })),
                // Live sources must ignore `equals` and key strictly by generation.
                equals: Some(Arc::new(|_, _| true)),
            },
        );

        assert_eq!(*events.lock().unwrap(), vec!["otherwise:start"]);

        // Pending -> Inactive stays inactive, so `otherwise` does not re-run.
        *state.lock().unwrap() = Live::inactive(InactiveReason::Disabled);
        handle.sync();
        assert_eq!(*events.lock().unwrap(), vec!["otherwise:start"]);

        // Generation 1 activates: `otherwise` ends, run 1 starts.
        *state.lock().unwrap() = Live::Active {
            value: "v1".to_owned(),
            generation: 1,
        };
        handle.sync();
        assert_eq!(
            *events.lock().unwrap(),
            vec!["otherwise:start", "otherwise:end", "start:v1"]
        );

        // Same generation does not re-run even if value changed.
        *state.lock().unwrap() = Live::Active {
            value: "v1-mut".to_owned(),
            generation: 1,
        };
        handle.sync();
        assert_eq!(
            *events.lock().unwrap(),
            vec!["otherwise:start", "otherwise:end", "start:v1"]
        );

        // Generation 2 re-runs even though custom `equals` returns true.
        *state.lock().unwrap() = Live::Active {
            value: "v1".to_owned(),
            generation: 2,
        };
        handle.sync();
        assert_eq!(
            *events.lock().unwrap(),
            vec![
                "otherwise:start",
                "otherwise:end",
                "start:v1",
                "end:v1",
                "start:v1"
            ]
        );

        // A cleanup registered on the ended generation-1 scope disposes at once.
        let late_hits = Arc::new(AtomicUsize::new(0));
        let late_hits_clone = Arc::clone(&late_hits);
        let (first_scope, first_life) = captured_scopes.lock().unwrap()[0].clone();
        assert!(first_life.ended());
        first_scope.on_cleanup(move || {
            late_hits_clone.fetch_add(1, Ordering::SeqCst);
        });
        assert_eq!(late_hits.load(Ordering::SeqCst), 1);

        handle.dispose();
        assert_eq!(
            *events.lock().unwrap(),
            vec![
                "otherwise:start",
                "otherwise:end",
                "start:v1",
                "end:v1",
                "start:v1",
                "end:v1"
            ]
        );
    }

    #[test]
    fn create_keyed_supports_plain_accessors_custom_equals_bool_and_parent_scope_cleanup() {
        #[derive(Clone, Debug)]
        struct Key {
            dir: String,
            tab: String,
            nonce: usize,
        }

        let current = Arc::new(Mutex::new(Some(Key {
            dir: "/a".to_owned(),
            tab: "all".to_owned(),
            nonce: 1,
        })));
        let current_read = Arc::clone(&current);

        let runs = Arc::new(Mutex::new(Vec::<String>::new()));
        let runs_cb = Arc::clone(&runs);

        let parent = CleanupScope::new();
        let handle = run_with_cleanup_scope(parent.clone(), LifetimeState::new(), || {
            create_keyed(
                KeyedSource::plain_uncompared(move || current_read.lock().unwrap().clone()),
                move |key| {
                    runs_cb
                        .lock()
                        .unwrap()
                        .push(format!("{}:{}#{}", key.dir, key.tab, key.nonce));
                },
                KeyedOptions {
                    otherwise: None,
                    equals: Some(Arc::new(|prev: &Key, next: &Key| {
                        prev.dir == next.dir && prev.tab == next.tab
                    })),
                },
            )
        });

        assert_eq!(*runs.lock().unwrap(), vec!["/a:all#1"]);

        // Only `nonce` changed -> equal by custom `equals`, does not re-run.
        *current.lock().unwrap() = Some(Key {
            dir: "/a".to_owned(),
            tab: "all".to_owned(),
            nonce: 2,
        });
        handle.sync();
        assert_eq!(*runs.lock().unwrap(), vec!["/a:all#1"]);

        // `tab` changed -> re-runs.
        *current.lock().unwrap() = Some(Key {
            dir: "/a".to_owned(),
            tab: "changes".to_owned(),
            nonce: 3,
        });
        handle.sync();
        assert_eq!(*runs.lock().unwrap(), vec!["/a:all#1", "/a:changes#3"]);

        // Disposing parent scope disposes nested `create_keyed`.
        parent.dispose();
        assert!(handle.is_disposed());
        *current.lock().unwrap() = Some(Key {
            dir: "/b".to_owned(),
            tab: "changes".to_owned(),
            nonce: 4,
        });
        handle.sync();
        assert_eq!(*runs.lock().unwrap(), vec!["/a:all#1", "/a:changes#3"]);

        // Boolean source treats `false` as inactive and `true` as active.
        let visible = Arc::new(AtomicBool::new(false));
        let visible_read = Arc::clone(&visible);
        let bool_log = Arc::new(Mutex::new(Vec::<&'static str>::new()));
        let log_on = Arc::clone(&bool_log);
        let log_off = Arc::clone(&bool_log);
        let bool_handle = create_keyed(
            KeyedSource::from_bool(move || visible_read.load(Ordering::SeqCst)),
            move |_| log_on.lock().unwrap().push("on"),
            KeyedOptions {
                otherwise: Some(Arc::new(move || log_off.lock().unwrap().push("off"))),
                equals: None,
            },
        );
        assert_eq!(*bool_log.lock().unwrap(), vec!["off"]);
        visible.store(true, Ordering::SeqCst);
        bool_handle.sync();
        assert_eq!(*bool_log.lock().unwrap(), vec!["off", "on"]);
        visible.store(false, Ordering::SeqCst);
        bool_handle.sync();
        assert_eq!(*bool_log.lock().unwrap(), vec!["off", "on", "off"]);
    }

    #[tokio::test]
    async fn create_latest_aborts_stale_requests_keeps_latest_and_clears_error_on_inactive() {
        let key: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let key_read = Arc::clone(&key);

        type PendingTx = oneshot::Sender<Result<String, String>>;
        let pending: Arc<Mutex<Vec<(String, AbortSignal, PendingTx)>>> =
            Arc::new(Mutex::new(Vec::new()));
        let pending_fetch = Arc::clone(&pending);

        let latest = create_latest(
            KeyedSource::plain(move || key_read.lock().unwrap().clone()),
            move |value, signal| {
                let (tx, rx) = oneshot::channel();
                pending_fetch
                    .lock()
                    .unwrap()
                    .push((value, signal, tx));
                Box::pin(async move { rx.await.unwrap_or_else(|_| Err("dropped".to_owned())) })
            },
        );

        assert_eq!(
            latest.snapshot(),
            LatestState {
                latest: None,
                loading: false,
                error: None,
            }
        );

        // Start request 1.
        *key.lock().unwrap() = Some("req-1".to_owned());
        latest.sync();
        assert!(latest.loading());
        assert_eq!(latest.latest(), None);
        assert_eq!(latest.error(), None);

        let (k1, sig1, tx1) = pending.lock().unwrap().remove(0);
        assert_eq!(k1, "req-1");
        assert!(!sig1.is_aborted());
        tx1.send(Ok("reply-1".to_owned())).unwrap();
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
        assert_eq!(
            latest.snapshot(),
            LatestState {
                latest: Some("reply-1".to_owned()),
                loading: false,
                error: None,
            }
        );

        // Start request 2, then supersede it with request 3 before 2 finishes.
        *key.lock().unwrap() = Some("req-2".to_owned());
        latest.sync();
        assert!(latest.loading());
        assert_eq!(latest.latest().as_deref(), Some("reply-1"));

        let (k2, sig2, tx2) = pending.lock().unwrap().remove(0);
        assert_eq!(k2, "req-2");

        *key.lock().unwrap() = Some("req-3".to_owned());
        latest.sync();
        assert!(sig2.is_aborted(), "superseded request must be aborted");

        // Late resolution of req-2 must be ignored.
        tx2.send(Ok("stale-reply-2".to_owned())).unwrap();
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
        assert_eq!(latest.latest().as_deref(), Some("reply-1"));
        assert!(latest.loading());

        // Request 3 fails -> error is surfaced while `latest` keeps "reply-1".
        let (k3, sig3, tx3) = pending.lock().unwrap().remove(0);
        assert_eq!(k3, "req-3");
        assert!(!sig3.is_aborted());
        tx3.send(Err("network down".to_owned())).unwrap();
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
        assert_eq!(
            latest.snapshot(),
            LatestState {
                latest: Some("reply-1".to_owned()),
                loading: false,
                error: Some("network down".to_owned()),
            }
        );

        // Becoming inactive clears `loading` and `error` while preserving `latest`.
        *key.lock().unwrap() = None;
        latest.sync();
        assert_eq!(
            latest.snapshot(),
            LatestState {
                latest: Some("reply-1".to_owned()),
                loading: false,
                error: None,
            }
        );

        // Disposing aborts an in-flight request and ignores its later result.
        *key.lock().unwrap() = Some("req-4".to_owned());
        latest.sync();
        let (_, sig4, tx4) = pending.lock().unwrap().remove(0);
        latest.dispose();
        assert!(sig4.is_aborted());
        tx4.send(Ok("after-dispose".to_owned())).unwrap();
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
        assert_eq!(latest.latest().as_deref(), Some("reply-1"));
    }

    // Minimal Context mock for `create_visit_state` tests.
    struct DummyLayout;
    impl Layout for DummyLayout {
        fn narrow(&self) -> bool { false }
        fn ready(&self) -> bool { false }
        fn open(&self, _: &str, _: &SessionRef, _: Option<OpenOptions>) {}
        fn close(&self, _: &str, _: &SessionRef) {}
        fn toggle(&self, _: &str, _: &SessionRef) {}
        fn state(&self, _: &str, _: &SessionRef) -> PanelState { PanelState::Closed }
        fn stored(&self, _: &SessionRef) -> Vec<String> { Vec::new() }
        fn side_opened(&self, _: &SessionRef) -> bool { false }
        fn side_toggle(&self, _: &SessionRef) {}
        fn sidebar_opened(&self) -> bool { true }
        fn dock_opened(&self, _: &SessionRef) -> bool { false }
        fn dock_placement(&self) -> DockPlacement { DockPlacement::Side }
        fn scroll_get(&self, _: &SessionRef, _: &str) -> Option<ScrollOffset> { None }
        fn scroll_set(&self, _: &SessionRef, _: &str, _: ScrollOffset) {}
        fn settings(&self, _: Option<&str>) {}
        fn project(&self, _: &str, _: &str) {}
    }

    struct MockSessions {
        current: Mutex<Option<MountedSession>>,
    }

    impl Sessions for MockSessions {
        fn list(&self) -> Vec<SessionRef> { Vec::new() }
        fn current(&self) -> Option<MountedSession> {
            self.current.lock().unwrap().clone()
        }
        fn open(&self, _: &str, _: &SessionInfo) {}
    }

    struct DummyScreen;
    impl Screen for DummyScreen {
        fn current(&self) -> Option<SessionScreen> { None }
    }

    struct DummyPersisted;
    impl Persisted<Value> for DummyPersisted {
        fn value(&self) -> Option<Value> { None }
        fn ready(&self) -> bool { false }
        fn update(&self, _: Box<dyn FnOnce(&mut Value)>) {}
        fn set(&self, _: Value) {}
    }

    struct DummyStorage;
    impl Storage for DummyStorage {
        fn store(&self, _: &str, _: StoreOptions) -> Arc<dyn Persisted<Value> + Send + Sync> {
            Arc::new(DummyPersisted)
        }
        fn memory(&self, _: &str, initial: Value) -> Arc<Mutex<Value>> {
            Arc::new(Mutex::new(initial))
        }
        fn remove(&self, _: &str, _: Option<RemoveStoreOptions>) {}
    }

    struct DummySystem;
    impl System for DummySystem {
        fn copy(&self, _: &str) -> HostVoidFuture { Box::pin(async { Ok(()) }) }
        fn save(&self, _: SaveFileInput) -> HostBoolFuture { Box::pin(async { Ok(true) }) }
        fn open_external(&self, _: &str) {}
    }

    struct DummyDialogHandle;
    impl DialogHandle for DummyDialogHandle {
        fn close(&self) {}
    }

    struct DummyDialogs;
    impl Dialogs for DummyDialogs {
        fn open(&self, _: DialogRenderFn, _: Option<DialogOpenOptions>) -> Arc<dyn DialogHandle> {
            Arc::new(DummyDialogHandle)
        }
        fn active(&self) -> bool { false }
    }

    struct DummyLinks;
    impl Links for DummyLinks {
        fn open(&self, _: &Link) -> bool { false }
        fn exists(&self, _: &Link) -> LinkExistsFuture { Box::pin(async { false }) }
    }

    struct DummyLocale;
    impl Locale for DummyLocale {
        fn locale(&self) -> String { "en".to_owned() }
        fn direction(&self) -> WritingDirection { WritingDirection::Ltr }
        fn set_direction(&self, _: WritingDirection) {}
    }

    struct DummyAppearance;
    impl Appearance for DummyAppearance {
        fn font(&self, _: FontKind) -> String { "monospace".to_owned() }
    }

    struct DummyRouter;
    impl Router for DummyRouter {
        fn routing(&self) -> bool { false }
        fn path(&self) -> String { String::new() }
    }

    struct DummyKeybinds;
    impl Keybinds for DummyKeybinds {
        fn keybind(&self, _: &str) -> Vec<String> { Vec::new() }
        fn keys(&self, _: &str) -> Vec<String> { Vec::new() }
        fn matches(&self, _: &str, _: &KeyEventInput) -> bool { false }
    }

    struct DummyServers;
    impl Servers for DummyServers {
        fn list(&self) -> Vec<String> { Vec::new() }
        fn get(&self, _: &str) -> Option<ServerRef> { None }
    }

    struct DummyWorkspaces;
    impl Workspaces for DummyWorkspaces {
        fn on_remove(&self, _: WorkspaceRemovedHandler) -> Cleanup { Box::new(|| {}) }
    }

    struct DummyReview;
    impl Review for DummyReview {
        fn lens(&self, _: ReviewLens) -> Cleanup { Box::new(|| {}) }
        fn annotations(&self, _: ReviewAnnotationSource) -> Cleanup { Box::new(|| {}) }
        fn action(&self, _: ReviewAction) -> Cleanup { Box::new(|| {}) }
    }

    struct FakeContext {
        id: String,
        signal: AbortSignal,
        layout: DummyLayout,
        sessions: MockSessions,
        screen: DummyScreen,
        storage: DummyStorage,
        system: DummySystem,
        dialogs: DummyDialogs,
        links: DummyLinks,
        embeds: Embeds,
        build: Build,
        locale: DummyLocale,
        appearance: DummyAppearance,
        router: DummyRouter,
        keybinds: DummyKeybinds,
        servers: DummyServers,
        workspaces: DummyWorkspaces,
        review: DummyReview,
    }

    impl FakeContext {
        fn with_session(current: Option<MountedSession>) -> Arc<Self> {
            Arc::new(Self {
                id: "reactive-test".to_owned(),
                signal: AbortSignal::new(),
                layout: DummyLayout,
                sessions: MockSessions {
                    current: Mutex::new(current),
                },
                screen: DummyScreen,
                storage: DummyStorage,
                system: DummySystem,
                dialogs: DummyDialogs,
                links: DummyLinks,
                embeds: create_embeds(EmbedsInput {
                    bridge: None,
                    zoom: Arc::new(|| 1.0),
                    dialog: Arc::new(|| false),
                    resolve_color: None,
                    snapshot_codec: None,
                }),
                build: Build::default(),
                locale: DummyLocale,
                appearance: DummyAppearance,
                router: DummyRouter,
                keybinds: DummyKeybinds,
                servers: DummyServers,
                workspaces: DummyWorkspaces,
                review: DummyReview,
            })
        }
    }

    impl BaseContext for FakeContext {
        fn id(&self) -> &str { &self.id }
        fn t(&self, key: &str, _: Option<&Params>) -> String { key.to_owned() }
        fn plural(&self, key: &str, _: u64, _: Option<&Params>) -> String { key.to_owned() }
    }

    impl Context for FakeContext {
        fn signal(&self) -> &AbortSignal { &self.signal }
        fn provide_erased(&self, _: &Token, _: Arc<dyn Any + Send + Sync>) -> Result<Cleanup, String> {
            Ok(Box::new(|| {}))
        }
        fn layout(&self) -> &dyn Layout { &self.layout }
        fn sessions(&self) -> &dyn Sessions { &self.sessions }
        fn screen(&self) -> &dyn Screen { &self.screen }
        fn storage(&self) -> &dyn Storage { &self.storage }
        fn system(&self) -> &dyn System { &self.system }
        fn desktop(&self) -> Option<&dyn Desktop> { None }
        fn dialogs(&self) -> &dyn Dialogs { &self.dialogs }
        fn links(&self) -> &dyn Links { &self.links }
        fn embeds(&self) -> &Embeds { &self.embeds }
        fn build(&self) -> &Build { &self.build }
        fn locale(&self) -> &dyn Locale { &self.locale }
        fn appearance(&self) -> &dyn Appearance { &self.appearance }
        fn router(&self) -> &dyn Router { &self.router }
        fn keybinds(&self) -> &dyn Keybinds { &self.keybinds }
        fn servers(&self) -> &dyn Servers { &self.servers }
        fn workspaces(&self) -> &dyn Workspaces { &self.workspaces }
        fn review(&self) -> &dyn Review { &self.review }
    }

    #[test]
    fn create_visit_state_resets_across_visits_and_requires_extension_context() {
        assert_eq!(
            create_visit_state(false).err().as_deref(),
            Some("useExtension must run inside an extension contribution")
        );

        let ctx = FakeContext::with_session(Some(MountedSession {
            key: "srv\nses-a".to_owned(),
        }));
        let ctx_dyn: Arc<dyn Context> = ctx.clone();

        let (expanded, set_expanded) =
            ExtensionContext::provide(ctx_dyn, || create_visit_state(false).unwrap());

        assert!(!expanded());
        set_expanded(true);
        assert!(expanded());

        // Navigating to Home (no current session) resets to initial.
        *ctx.sessions.current.lock().unwrap() = None;
        assert!(!expanded());

        // Writing while there is no active visit does not stick.
        set_expanded(true);
        assert!(!expanded());

        // Switching to another session starts at initial.
        *ctx.sessions.current.lock().unwrap() = Some(MountedSession {
            key: "srv\nses-b".to_owned(),
        });
        assert!(!expanded());
        set_expanded(true);
        assert!(expanded());

        // Explicit VisitToken resets even when returning to the same session after Home.
        let v1 = VisitToken::next();
        let v2 = VisitToken::next();
        let visit = Arc::new(Mutex::new(Some(v1)));
        let visit_read = Arc::clone(&visit);
        let (selected, set_selected) =
            create_visit_state_for_visit(move || *visit_read.lock().unwrap(), "none".to_owned());

        assert_eq!(selected(), "none");
        set_selected("item-1".to_owned());
        assert_eq!(selected(), "item-1");

        *visit.lock().unwrap() = None;
        assert_eq!(selected(), "none");

        *visit.lock().unwrap() = Some(v2);
        assert_eq!(selected(), "none");
    }
}
