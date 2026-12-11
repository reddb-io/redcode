//! 1:1 port of `packages/app/src/session/session-resolution.ts`.

use crate::runtime::server::errors::{ServerErrorValue, session_not_found_error};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

pub type SessionIdAccessor = Arc<dyn Fn() -> Option<String> + Send + Sync>;
pub type ConnectedAccessor = Arc<dyn Fn() -> bool + Send + Sync>;
pub type SessionStoreAccessor<T> = Arc<dyn Fn() -> Arc<dyn SessionStore<T>> + Send + Sync>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionSyncOptions {
    pub children: bool,
}

/// Store surface required by [`create_session_resolution`].
pub trait SessionStore<T>: Send + Sync {
    fn get(&self, id: &str) -> Option<T>;
    fn sync(&self, id: &str, options: SessionSyncOptions)
    -> BoxFuture<Result<(), ServerErrorValue>>;
    fn message_sync(&self, id: &str) -> BoxFuture<Result<(), ServerErrorValue>>;
    fn pending_sync(&self, id: &str) -> BoxFuture<Result<(), ServerErrorValue>>;
}

#[derive(Clone, Default)]
pub struct SessionResolutionOptions {
    pub children: bool,
    pub connected: Option<ConnectedAccessor>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResolutionKind {
    Pending,
    Settled,
    Failed,
}

enum ResolutionState {
    Pending,
    Settled,
    Failed(ServerErrorValue),
}

struct Resolution<T> {
    id: String,
    store: Arc<dyn SessionStore<T>>,
    state: ResolutionState,
}

struct ResolutionInner<T> {
    status: Option<Resolution<T>>,
    generation: u64,
}

/// Reactive target session resolution controller matching `createSessionResolution`.
///
/// The sync cache is authoritative, and resolution status only applies while it matches the
/// current target `(store + session_id)`. Resolve failures and post-settlement misses surface
/// as `Err(ServerErrorValue)` on [`Self::read`].
#[derive(Clone)]
pub struct SessionResolution<T: Clone + Send + Sync + 'static> {
    session_id: SessionIdAccessor,
    sessions: SessionStoreAccessor<T>,
    options: SessionResolutionOptions,
    inner: Arc<Mutex<ResolutionInner<T>>>,
}

impl<T: Clone + Send + Sync + 'static> SessionResolution<T> {
    pub fn new(
        session_id: SessionIdAccessor,
        sessions: SessionStoreAccessor<T>,
        options: Option<SessionResolutionOptions>,
    ) -> Self {
        Self {
            session_id,
            sessions,
            options: options.unwrap_or_default(),
            inner: Arc::new(Mutex::new(ResolutionInner {
                status: None,
                generation: 0,
            })),
        }
    }

    /// Cancels any currently in-flight resolution run so late results are dropped
    /// (mirrors Solid's `onCleanup(() => { stale = true })`).
    pub fn cancel(&self) {
        self.inner.lock().unwrap().generation += 1;
    }

    /// Returns the cached session for the current target, if present.
    pub fn cached(&self) -> Option<T> {
        let id = (self.session_id)().filter(|s| !s.is_empty())?;
        (self.sessions)().get(&id)
    }

    /// Returns the current resolution state kind when it matches the active target.
    pub fn status_kind(&self) -> Option<ResolutionKind> {
        let id = (self.session_id)().filter(|s| !s.is_empty())?;
        let current_store = (self.sessions)();
        let guard = self.inner.lock().unwrap();
        let state = guard.status.as_ref()?;
        if state.id != id || !Arc::ptr_eq(&state.store, &current_store) {
            return None;
        }
        Some(match &state.state {
            ResolutionState::Pending => ResolutionKind::Pending,
            ResolutionState::Settled => ResolutionKind::Settled,
            ResolutionState::Failed(_) => ResolutionKind::Failed,
        })
    }

    /// Triggers resolution for the current `(session_id, sessions, connected)` tuple,
    /// cancelling any prior in-flight run.
    pub async fn sync_current(&self) {
        let generation = {
            let mut guard = self.inner.lock().unwrap();
            guard.generation += 1;
            guard.generation
        };

        let Some(id) = (self.session_id)().filter(|s| !s.is_empty()) else {
            return;
        };
        let connected = self.options.connected.as_ref().is_none_or(|f| f());
        if !connected {
            return;
        }

        let store = (self.sessions)();

        // The timeline owns message errors; metadata resolution stays independent.
        // Queued inputs ride along so a reconnect refreshes them with the transcript.
        let message_fut = store.message_sync(&id);
        let pending_fut = store.pending_sync(&id);
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                let _ = message_fut.await;
            });
            handle.spawn(async move {
                let _ = pending_fut.await;
            });
        } else {
            let _ = message_fut.await;
            let _ = pending_fut.await;
        }

        let has_connected = self.options.connected.is_some();
        if store.get(&id).is_some() && !self.options.children && !has_connected {
            let mut guard = self.inner.lock().unwrap();
            if guard.generation == generation {
                guard.status = Some(Resolution {
                    id,
                    store,
                    state: ResolutionState::Settled,
                });
            }
            return;
        }

        {
            let mut guard = self.inner.lock().unwrap();
            if guard.generation != generation {
                return;
            }
            guard.status = Some(Resolution {
                id: id.clone(),
                store: Arc::clone(&store),
                state: ResolutionState::Pending,
            });
        }

        let outcome = store
            .sync(
                &id,
                SessionSyncOptions {
                    children: self.options.children,
                },
            )
            .await;

        let mut guard = self.inner.lock().unwrap();
        if guard.generation != generation {
            return;
        }
        guard.status = Some(Resolution {
            id,
            store,
            state: match outcome {
                Ok(()) => ResolutionState::Settled,
                Err(failure) => ResolutionState::Failed(failure),
            },
        });
    }

    /// Pure derivation returning the current session, `Ok(None)` while unresolved/empty,
    /// or `Err(...)` when resolution failed or settled without a cached session.
    pub fn read(&self) -> Result<Option<T>, ServerErrorValue> {
        let Some(id) = (self.session_id)().filter(|s| !s.is_empty()) else {
            return Ok(None);
        };
        let current_store = (self.sessions)();
        if let Some(value) = current_store.get(&id) {
            return Ok(Some(value));
        }

        let guard = self.inner.lock().unwrap();
        let Some(state) = guard.status.as_ref() else {
            return Ok(None);
        };
        if state.id != id || !Arc::ptr_eq(&state.store, &current_store) {
            return Ok(None);
        }

        match &state.state {
            ResolutionState::Failed(failure) => Err(failure.clone()),
            ResolutionState::Settled => Err(session_not_found_error(&id)),
            ResolutionState::Pending => Ok(None),
        }
    }
}

pub fn create_session_resolution<T: Clone + Send + Sync + 'static>(
    session_id: SessionIdAccessor,
    sessions: SessionStoreAccessor<T>,
    options: Option<SessionResolutionOptions>,
) -> SessionResolution<T> {
    SessionResolution::new(session_id, sessions, options)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::errors::is_local_session_not_found_error;
    use std::collections::HashMap;
    use tokio::sync::Notify;

    struct MockStore {
        items: Mutex<HashMap<String, String>>,
        sync_calls: Mutex<Vec<(String, SessionSyncOptions)>>,
        message_sync_calls: Mutex<Vec<String>>,
        pending_sync_calls: Mutex<Vec<String>>,
        sync_result: Mutex<Option<Result<(), ServerErrorValue>>>,
        sync_gate: Option<Arc<Notify>>,
        populate_on_sync: Mutex<Option<(String, String)>>,
    }

    impl MockStore {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                items: Mutex::new(HashMap::new()),
                sync_calls: Mutex::new(Vec::new()),
                message_sync_calls: Mutex::new(Vec::new()),
                pending_sync_calls: Mutex::new(Vec::new()),
                sync_result: Mutex::new(Some(Ok(()))),
                sync_gate: None,
                populate_on_sync: Mutex::new(None),
            })
        }

        fn with_gate(gate: Arc<Notify>) -> Arc<Self> {
            Arc::new(Self {
                items: Mutex::new(HashMap::new()),
                sync_calls: Mutex::new(Vec::new()),
                message_sync_calls: Mutex::new(Vec::new()),
                pending_sync_calls: Mutex::new(Vec::new()),
                sync_result: Mutex::new(Some(Ok(()))),
                sync_gate: Some(gate),
                populate_on_sync: Mutex::new(None),
            })
        }

        fn insert(&self, id: &str, value: &str) {
            self.items
                .lock()
                .unwrap()
                .insert(id.to_owned(), value.to_owned());
        }
    }

    impl SessionStore<String> for MockStore {
        fn get(&self, id: &str) -> Option<String> {
            self.items.lock().unwrap().get(id).cloned()
        }

        fn sync(
            &self,
            id: &str,
            options: SessionSyncOptions,
        ) -> BoxFuture<Result<(), ServerErrorValue>> {
            self.sync_calls.lock().unwrap().push((id.to_owned(), options));
            let gate = self.sync_gate.clone();
            let result = self
                .sync_result
                .lock()
                .unwrap()
                .clone()
                .unwrap_or(Ok(()));
            let populate = self.populate_on_sync.lock().unwrap().clone();
            if let Some((k, v)) = populate {
                self.items.lock().unwrap().insert(k, v);
            }
            Box::pin(async move {
                if let Some(notify) = gate {
                    notify.notified().await;
                }
                result
            })
        }

        fn message_sync(&self, id: &str) -> BoxFuture<Result<(), ServerErrorValue>> {
            self.message_sync_calls.lock().unwrap().push(id.to_owned());
            Box::pin(async { Err(ServerErrorValue::Text("timeline owns errors".to_owned())) })
        }

        fn pending_sync(&self, id: &str) -> BoxFuture<Result<(), ServerErrorValue>> {
            self.pending_sync_calls.lock().unwrap().push(id.to_owned());
            Box::pin(async { Ok(()) })
        }
    }

    #[tokio::test]
    async fn returns_cached_without_metadata_sync_unless_children_or_connected_option_is_set() {
        let store = MockStore::new();
        store.insert("ses_1", "cached-session");
        let store_dyn: Arc<dyn SessionStore<String>> = store.clone();

        let res = create_session_resolution(
            Arc::new(|| Some("ses_1".to_owned())),
            Arc::new(move || Arc::clone(&store_dyn)),
            None,
        );
        res.sync_current().await;
        tokio::task::yield_now().await;

        assert_eq!(res.read().unwrap().as_deref(), Some("cached-session"));
        assert_eq!(res.status_kind(), Some(ResolutionKind::Settled));
        assert!(store.sync_calls.lock().unwrap().is_empty());
        assert_eq!(*store.message_sync_calls.lock().unwrap(), vec!["ses_1"]);
        assert_eq!(*store.pending_sync_calls.lock().unwrap(), vec!["ses_1"]);

        // With `children: true`, `store.sync` runs even when cached.
        let store_dyn2: Arc<dyn SessionStore<String>> = store.clone();
        let res_children = create_session_resolution(
            Arc::new(|| Some("ses_1".to_owned())),
            Arc::new(move || Arc::clone(&store_dyn2)),
            Some(SessionResolutionOptions {
                children: true,
                connected: None,
            }),
        );
        res_children.sync_current().await;
        assert_eq!(
            *store.sync_calls.lock().unwrap(),
            vec![("ses_1".to_owned(), SessionSyncOptions { children: true })]
        );

        // With `connected` callback, `store.sync` skips while offline and runs when connected.
        let online = Arc::new(Mutex::new(false));
        let online_cb = Arc::clone(&online);
        let store_dyn3: Arc<dyn SessionStore<String>> = store.clone();
        let res_conn = create_session_resolution(
            Arc::new(|| Some("ses_1".to_owned())),
            Arc::new(move || Arc::clone(&store_dyn3)),
            Some(SessionResolutionOptions {
                children: false,
                connected: Some(Arc::new(move || *online_cb.lock().unwrap())),
            }),
        );
        res_conn.sync_current().await;
        assert_eq!(store.sync_calls.lock().unwrap().len(), 1);

        *online.lock().unwrap() = true;
        res_conn.sync_current().await;
        assert_eq!(store.sync_calls.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn throws_not_found_after_settlement_when_missing_and_surfaces_sync_failures() {
        let store = MockStore::new();
        let store_dyn: Arc<dyn SessionStore<String>> = store.clone();
        let res = create_session_resolution(
            Arc::new(|| Some("ses_deleted".to_owned())),
            Arc::new(move || Arc::clone(&store_dyn)),
            None,
        );

        assert_eq!(res.read().unwrap(), None);
        res.sync_current().await;
        let err = res.read().unwrap_err();
        assert!(is_local_session_not_found_error(&err, "ses_deleted"));

        // Propagates explicit sync failure.
        let failure = ServerErrorValue::Text("503 service unavailable".to_owned());
        *store.sync_result.lock().unwrap() = Some(Err(failure.clone()));
        res.sync_current().await;
        assert_eq!(res.read().unwrap_err(), failure);
    }

    #[tokio::test]
    async fn ignores_previous_target_settlement_on_navigation_or_store_replacement_and_drops_stale_runs()
    {
        let gate = Arc::new(Notify::new());
        let store_a = MockStore::with_gate(Arc::clone(&gate));
        let store_b = MockStore::new();

        let current_id = Arc::new(Mutex::new(Some("ses_a".to_owned())));
        let current_store: Arc<Mutex<Arc<dyn SessionStore<String>>>> =
            Arc::new(Mutex::new(store_a.clone()));

        let id_reader = Arc::clone(&current_id);
        let store_reader = Arc::clone(&current_store);
        let res = create_session_resolution(
            Arc::new(move || id_reader.lock().unwrap().clone()),
            Arc::new(move || Arc::clone(&store_reader.lock().unwrap())),
            None,
        );

        let res_bg = res.clone();
        let handle = tokio::spawn(async move {
            res_bg.sync_current().await;
        });
        while res.status_kind() != Some(ResolutionKind::Pending) {
            tokio::task::yield_now().await;
        }
        assert_eq!(res.status_kind(), Some(ResolutionKind::Pending));

        // Navigating to ses_b before ses_a settles must not trust ses_a's status.
        *current_id.lock().unwrap() = Some("ses_b".to_owned());
        res.cancel();
        assert_eq!(res.read().unwrap(), None);
        assert_eq!(res.status_kind(), None);

        // Completing the abandoned ses_a sync must be dropped as stale.
        gate.notify_one();
        handle.await.unwrap();
        *current_id.lock().unwrap() = Some("ses_a".to_owned());
        assert_eq!(res.status_kind(), Some(ResolutionKind::Pending));

        // Replacing the store invalidates settlement from the previous store instance.
        *current_store.lock().unwrap() = store_b.clone();
        res.sync_current().await;
        assert!(res.read().is_err());

        let store_c = MockStore::new();
        *current_store.lock().unwrap() = store_c;
        assert_eq!(res.read().unwrap(), None);

        // Clearing session_id returns Ok(None).
        *current_id.lock().unwrap() = None;
        assert_eq!(res.read().unwrap(), None);
    }
}
