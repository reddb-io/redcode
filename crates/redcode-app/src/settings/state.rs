//! 1:1 port of `packages/app/src/settings/state.ts` (re-exporting `sharedState` as `settingsState`).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

pub type StateListener = Arc<dyn Fn() + Send + Sync>;
pub type UnsubscribeFn = Box<dyn FnOnce() + Send>;

struct SharedStateInner<S> {
    value: S,
    next_id: u64,
    listeners: BTreeMap<u64, StateListener>,
}

/// One state store shared by renderer adapters and native consumers (`sharedState`).
pub struct SharedState<S> {
    inner: Arc<Mutex<SharedStateInner<S>>>,
}

impl<S> Clone for SharedState<S> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<S> SharedState<S> {
    pub fn new(initial: S) -> Self {
        Self {
            inner: Arc::new(Mutex::new(SharedStateInner {
                value: initial,
                next_id: 1,
                listeners: BTreeMap::new(),
            })),
        }
    }

    pub fn get_snapshot(&self) -> S
    where
        S: Clone,
    {
        self.inner.lock().unwrap().value.clone()
    }

    pub fn subscribe(&self, listener: impl Fn() + Send + Sync + 'static) -> UnsubscribeFn
    where
        S: Send + 'static,
    {
        let mut inner = self.inner.lock().unwrap();
        let id = inner.next_id;
        inner.next_id += 1;
        inner.listeners.insert(id, Arc::new(listener));
        drop(inner);

        let shared = Arc::clone(&self.inner);
        Box::new(move || {
            shared.lock().unwrap().listeners.remove(&id);
        })
    }

    /// Applies an in-place patch and notifies subscribers only if the resulting state changed.
    pub fn update(&self, patch: impl FnOnce(&mut S))
    where
        S: Clone + PartialEq,
    {
        let listeners = {
            let mut inner = self.inner.lock().unwrap();
            let mut next = inner.value.clone();
            patch(&mut next);
            if next == inner.value {
                return;
            }
            inner.value = next;
            inner
                .listeners
                .values()
                .cloned()
                .collect::<Vec<StateListener>>()
        };

        for listener in listeners {
            listener();
        }
    }

    /// Replaces the state and notifies subscribers only if `next` differs from the current value.
    pub fn set(&self, next: S)
    where
        S: PartialEq,
    {
        let listeners = {
            let mut inner = self.inner.lock().unwrap();
            if next == inner.value {
                return;
            }
            inner.value = next;
            inner
                .listeners
                .values()
                .cloned()
                .collect::<Vec<StateListener>>()
        };

        for listener in listeners {
            listener();
        }
    }
}

pub type SettingsState<S> = SharedState<S>;

pub fn settings_state<S>(initial: S) -> SettingsState<S> {
    SharedState::new(initial)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct SearchBoxState {
        query: String,
        open: bool,
    }

    #[test]
    fn notifies_subscribers_only_when_patched_state_changes() {
        let store = settings_state(SearchBoxState {
            query: String::new(),
            open: false,
        });
        assert_eq!(
            store.get_snapshot(),
            SearchBoxState {
                query: String::new(),
                open: false,
            }
        );

        let hits = Arc::new(AtomicUsize::new(0));
        let hits_cb = Arc::clone(&hits);
        let unsubscribe = store.subscribe(move || {
            hits_cb.fetch_add(1, Ordering::SeqCst);
        });

        // No-op patch does not notify.
        store.update(|state| {
            state.open = false;
        });
        assert_eq!(hits.load(Ordering::SeqCst), 0);

        // Real change notifies once.
        store.update(|state| {
            state.query = "models".to_string();
            state.open = true;
        });
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        assert_eq!(store.get_snapshot().query, "models");
        assert!(store.get_snapshot().open);

        // Unsubscribed listener no longer receives updates.
        unsubscribe();
        store.set(SearchBoxState {
            query: "fonts".to_string(),
            open: true,
        });
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        assert_eq!(store.get_snapshot().query, "fonts");
    }
}
