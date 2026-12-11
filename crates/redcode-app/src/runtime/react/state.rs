//! 1:1 port of `packages/app/src/runtime/react/state.ts`.
//!
//! One state store shared by renderer adapters and native React consumers.

use super::source::{Listener, SharedSource, Unsubscribe};
use std::sync::{Arc, Mutex};

struct SharedStateInner<S> {
    value: S,
    next_id: u64,
    listeners: Vec<(u64, Listener)>,
}

/// Mutable state store implementing [`SharedSource`] with shallow/value change deduplication.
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

impl<S: Clone + PartialEq + Send + Sync + 'static> SharedState<S> {
    pub fn new(initial: S) -> Self {
        Self {
            inner: Arc::new(Mutex::new(SharedStateInner {
                value: initial,
                next_id: 1,
                listeners: Vec::new(),
            })),
        }
    }

    /// Returns a snapshot clone of the current state.
    pub fn get_snapshot(&self) -> S {
        self.inner.lock().unwrap().value.clone()
    }

    /// Subscribes `listener` to state updates and returns a cleanup handle.
    pub fn subscribe(&self, listener: Listener) -> Unsubscribe {
        let id = {
            let mut guard = self.inner.lock().unwrap();
            let id = guard.next_id;
            guard.next_id += 1;
            guard.listeners.push((id, listener));
            id
        };
        let inner = Arc::clone(&self.inner);
        Box::new(move || {
            inner
                .lock()
                .unwrap()
                .listeners
                .retain(|(entry_id, _)| *entry_id != id);
        })
    }

    /// Applies `patch` to a cloned copy of the current state.
    ///
    /// If every field stays equal to the current state, no update occurs and listeners are not notified.
    /// Returns `true` when the state changed and listeners were notified.
    pub fn update(&self, patch: impl FnOnce(&mut S)) -> bool {
        let callbacks: Vec<Listener> = {
            let mut guard = self.inner.lock().unwrap();
            let mut next = guard.value.clone();
            patch(&mut next);
            if next == guard.value {
                return false;
            }
            guard.value = next;
            guard.listeners.iter().map(|(_, cb)| Arc::clone(cb)).collect()
        };
        for listener in callbacks {
            listener();
        }
        true
    }

    /// Replaces the current state if `next != current`, notifying subscribers when changed.
    pub fn set(&self, next: S) -> bool {
        self.update(|state| *state = next)
    }

    pub fn listener_count(&self) -> usize {
        self.inner.lock().unwrap().listeners.len()
    }
}

impl<S: Clone + PartialEq + Send + Sync + 'static> SharedSource<S> for SharedState<S> {
    fn get_snapshot(&self) -> S {
        Self::get_snapshot(self)
    }

    fn subscribe(&self, listener: Listener) -> Unsubscribe {
        Self::subscribe(self, listener)
    }
}

/// One state store shared by renderer adapters and native React consumers.
pub fn shared_state<S: Clone + PartialEq + Send + Sync + 'static>(initial: S) -> SharedState<S> {
    SharedState::new(initial)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::react::source::observe_shared;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct CounterState {
        count: usize,
        label: String,
    }

    #[test]
    fn shared_state_updates_only_on_change_and_notifies_listeners() {
        let store = shared_state(CounterState {
            count: 0,
            label: "idle".to_owned(),
        });

        let notifications = Arc::new(AtomicUsize::new(0));
        let notifications_cb = Arc::clone(&notifications);
        let store_reader = store.clone();
        let unsub = store.subscribe(Arc::new(move || {
            // Re-reading snapshot inside a listener must never deadlock.
            let _ = store_reader.get_snapshot();
            notifications_cb.fetch_add(1, Ordering::SeqCst);
        }));

        // No-op patch does not notify listeners.
        assert!(!store.update(|s| {
            s.count = 0;
        }));
        assert_eq!(notifications.load(Ordering::SeqCst), 0);

        // Real change updates snapshot and notifies listeners.
        assert!(store.update(|s| {
            s.count = 2;
        }));
        assert_eq!(notifications.load(Ordering::SeqCst), 1);
        assert_eq!(
            store.get_snapshot(),
            CounterState {
                count: 2,
                label: "idle".to_owned(),
            }
        );

        // Unsubscribing stops further notifications.
        unsub();
        assert_eq!(store.listener_count(), 0);
        assert!(store.update(|s| {
            s.label = "done".to_owned();
        }));
        assert_eq!(notifications.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn shared_state_works_as_a_shared_source_with_observe_shared() {
        let store = Arc::new(shared_state(CounterState {
            count: 1,
            label: "open".to_owned(),
        }));
        let observer = observe_shared(store.clone());

        assert_eq!(observer.get().count, 1);
        store.set(CounterState {
            count: 5,
            label: "active".to_owned(),
        });
        assert_eq!(
            observer.get(),
            CounterState {
                count: 5,
                label: "active".to_owned(),
            }
        );
    }
}
