//! 1:1 port of `packages/app/src/runtime/react/source.ts`.
//!
//! Headless snapshot-and-subscription bridge between application-service state
//! and external UI observers (`SharedSource`, `sharedSource`, `observeShared`).

use std::sync::{Arc, Mutex};

/// Callback invoked when a [`SharedSource`] snapshot may have changed.
pub type Listener = Arc<dyn Fn() + Send + Sync>;

/// Cleanup closure returned by [`SharedSource::subscribe`].
pub type Unsubscribe = Box<dyn FnOnce() + Send>;

/// Value reader passed to [`shared_source`].
pub type ReaderFn<V> = Arc<dyn Fn() -> V + Send + Sync>;

/// Disposer returned by an upstream reactive root attached to [`ReactiveSharedSource`].
pub type AttachDispose = Box<dyn FnOnce() + Send>;

/// Optional reactive root binder: receives a refresh trigger and returns its cleanup handle.
pub type AttachFn = Arc<dyn Fn(Listener) -> AttachDispose + Send + Sync>;

/// External snapshot source matching `SharedSource<Value>` in `source.ts`.
pub trait SharedSource<V>: Send + Sync {
    /// Returns the latest cached snapshot.
    fn get_snapshot(&self) -> V;

    /// Subscribes `listener` to snapshot updates and returns an unsubscribe cleanup closure.
    fn subscribe(&self, listener: Listener) -> Unsubscribe;
}

struct ReactiveSharedSourceInner<V> {
    value: V,
    next_id: u64,
    listeners: Vec<(u64, Listener)>,
    active: bool,
    closed: bool,
    dispose: Option<AttachDispose>,
}

/// Application-service-owned [`SharedSource`] produced by [`shared_source`].
pub struct ReactiveSharedSource<V> {
    read: ReaderFn<V>,
    attach: Option<AttachFn>,
    inner: Arc<Mutex<ReactiveSharedSourceInner<V>>>,
}

impl<V> Clone for ReactiveSharedSource<V> {
    fn clone(&self) -> Self {
        Self {
            read: Arc::clone(&self.read),
            attach: self.attach.clone(),
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<V: Clone + Send + Sync + 'static> ReactiveSharedSource<V> {
    /// Creates a new shared source seeded with `read()`.
    pub fn new(read: impl Fn() -> V + Send + Sync + 'static) -> Self {
        let read: ReaderFn<V> = Arc::new(read);
        let initial = read();
        Self {
            read,
            attach: None,
            inner: Arc::new(Mutex::new(ReactiveSharedSourceInner {
                value: initial,
                next_id: 1,
                listeners: Vec::new(),
                active: false,
                closed: false,
                dispose: None,
            })),
        }
    }

    /// Creates a new shared source with an optional reactive root attachment hook.
    pub fn with_attach(read: impl Fn() -> V + Send + Sync + 'static, attach: AttachFn) -> Self {
        let read: ReaderFn<V> = Arc::new(read);
        let initial = read();
        Self {
            read,
            attach: Some(attach),
            inner: Arc::new(Mutex::new(ReactiveSharedSourceInner {
                value: initial,
                next_id: 1,
                listeners: Vec::new(),
                active: false,
                closed: false,
                dispose: None,
            })),
        }
    }

    /// Returns the latest cached snapshot without re-running `read`.
    pub fn get_snapshot(&self) -> V {
        self.inner.lock().unwrap().value.clone()
    }

    /// Re-evaluates `read()`, stores the new snapshot, and notifies all active subscribers.
    pub fn refresh(&self) {
        let is_closed = self.inner.lock().unwrap().closed;
        if is_closed {
            return;
        }
        let next = (self.read)();
        let callbacks: Vec<Listener> = {
            let mut guard = self.inner.lock().unwrap();
            if guard.closed {
                return;
            }
            guard.value = next;
            guard.listeners.iter().map(|(_, cb)| Arc::clone(cb)).collect()
        };
        for notify in callbacks {
            notify();
        }
    }

    /// Tears down the owning scope: disposes any active observation root, clears all listeners,
    /// and prevents future subscriptions from activating.
    pub fn close(&self) {
        let dispose = {
            let mut guard = self.inner.lock().unwrap();
            guard.closed = true;
            guard.active = false;
            guard.listeners.clear();
            guard.dispose.take()
        };
        if let Some(cleanup) = dispose {
            cleanup();
        }
    }

    pub fn is_closed(&self) -> bool {
        self.inner.lock().unwrap().closed
    }

    pub fn is_active(&self) -> bool {
        self.inner.lock().unwrap().active
    }

    pub fn listener_count(&self) -> usize {
        self.inner.lock().unwrap().listeners.len()
    }

    /// Subscribes `listener` to snapshot updates. Activates the observation root on the first
    /// subscriber and disposes it once the last subscriber unsubscribes.
    pub fn subscribe(&self, listener: Listener) -> Unsubscribe {
        let (id, should_start) = {
            let mut guard = self.inner.lock().unwrap();
            if guard.closed {
                return Box::new(|| {});
            }
            let id = guard.next_id;
            guard.next_id += 1;
            guard.listeners.push((id, listener));
            let start = !guard.active;
            if start {
                guard.active = true;
            }
            (id, start)
        };

        if should_start {
            if let Some(ref attach) = self.attach {
                let this = self.clone();
                let trigger: Listener = Arc::new(move || this.refresh());
                let dispose = attach(trigger);
                let stray = {
                    let mut guard = self.inner.lock().unwrap();
                    if guard.closed || !guard.active {
                        Some(dispose)
                    } else {
                        guard.dispose = Some(dispose);
                        None
                    }
                };
                if let Some(cleanup) = stray {
                    cleanup();
                }
            }
            // Mirrors `createEffect(() => { state.value = read(); listeners.forEach(notify) })`.
            self.refresh();
        }

        let inner = Arc::clone(&self.inner);
        Box::new(move || {
            let dispose = {
                let mut guard = inner.lock().unwrap();
                guard.listeners.retain(|(entry_id, _)| *entry_id != id);
                if !guard.listeners.is_empty() {
                    return;
                }
                guard.active = false;
                guard.dispose.take()
            };
            if let Some(cleanup) = dispose {
                cleanup();
            }
        })
    }
}

impl<V: Clone + Send + Sync + 'static> SharedSource<V> for ReactiveSharedSource<V> {
    fn get_snapshot(&self) -> V {
        Self::get_snapshot(self)
    }

    fn subscribe(&self, listener: Listener) -> Unsubscribe {
        Self::subscribe(self, listener)
    }
}

/// Observe an existing application service without moving its ownership into a React render.
pub fn shared_source<V: Clone + Send + Sync + 'static>(
    read: impl Fn() -> V + Send + Sync + 'static,
) -> ReactiveSharedSource<V> {
    ReactiveSharedSource::new(read)
}

/// Reactive signal-like handle returned by [`observe_shared`]. Unsubscribes on [`Self::dispose`] or drop.
pub struct SharedObserver<V> {
    value: Arc<Mutex<V>>,
    unsubscribe: Mutex<Option<Unsubscribe>>,
}

impl<V: Clone> SharedObserver<V> {
    /// Returns the latest observed snapshot value.
    pub fn get(&self) -> V {
        self.value.lock().unwrap().clone()
    }

    /// Unsubscribes from the underlying [`SharedSource`]. Idempotent.
    pub fn dispose(&self) {
        let unsub = self.unsubscribe.lock().unwrap().take();
        if let Some(stop) = unsub {
            stop();
        }
    }
}

impl<V> Drop for SharedObserver<V> {
    fn drop(&mut self) {
        if let Ok(slot) = self.unsubscribe.get_mut()
            && let Some(stop) = slot.take()
        {
            stop();
        }
    }
}

/// Read the same external snapshot in an existing application-service scope.
pub fn observe_shared<V, S>(source: Arc<S>) -> SharedObserver<V>
where
    V: Clone + Send + Sync + 'static,
    S: SharedSource<V> + ?Sized + 'static,
{
    let value = Arc::new(Mutex::new(source.get_snapshot()));
    let value_cb = Arc::clone(&value);
    let source_cb = Arc::clone(&source);
    let stop = source.subscribe(Arc::new(move || {
        let next = source_cb.get_snapshot();
        *value_cb.lock().unwrap() = next;
    }));
    SharedObserver {
        value,
        unsubscribe: Mutex::new(Some(stop)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn shared_source_seeds_snapshot_activates_on_first_subscribe_and_disposes_on_last() {
        let current = Arc::new(AtomicUsize::new(10));
        let current_read = Arc::clone(&current);
        let attach_count = Arc::new(AtomicUsize::new(0));
        let dispose_count = Arc::new(AtomicUsize::new(0));
        let attach_count_cb = Arc::clone(&attach_count);
        let dispose_count_cb = Arc::clone(&dispose_count);

        let source = ReactiveSharedSource::with_attach(
            move || current_read.load(Ordering::SeqCst),
            Arc::new(move |_trigger| {
                attach_count_cb.fetch_add(1, Ordering::SeqCst);
                let dispose_inner = Arc::clone(&dispose_count_cb);
                Box::new(move || {
                    dispose_inner.fetch_add(1, Ordering::SeqCst);
                })
            }),
        );

        assert_eq!(source.get_snapshot(), 10);
        assert!(!source.is_active());
        assert_eq!(attach_count.load(Ordering::SeqCst), 0);

        current.store(20, Ordering::SeqCst);
        // Cached snapshot does not change until activated or refreshed.
        assert_eq!(source.get_snapshot(), 10);

        let hits_a = Arc::new(AtomicUsize::new(0));
        let hits_a_cb = Arc::clone(&hits_a);
        let unsub_a = source.subscribe(Arc::new(move || {
            hits_a_cb.fetch_add(1, Ordering::SeqCst);
        }));

        assert!(source.is_active());
        assert_eq!(attach_count.load(Ordering::SeqCst), 1);
        assert_eq!(source.get_snapshot(), 20);
        assert_eq!(hits_a.load(Ordering::SeqCst), 1);

        let hits_b = Arc::new(AtomicUsize::new(0));
        let hits_b_cb = Arc::clone(&hits_b);
        let unsub_b = source.subscribe(Arc::new(move || {
            hits_b_cb.fetch_add(1, Ordering::SeqCst);
        }));

        // Second subscriber reuses the existing active root.
        assert_eq!(attach_count.load(Ordering::SeqCst), 1);
        assert_eq!(source.listener_count(), 2);

        current.store(30, Ordering::SeqCst);
        source.refresh();
        assert_eq!(source.get_snapshot(), 30);
        assert_eq!(hits_a.load(Ordering::SeqCst), 2);
        assert_eq!(hits_b.load(Ordering::SeqCst), 1);

        // Unsubscribing one keeps the root alive.
        unsub_a();
        assert!(source.is_active());
        assert_eq!(dispose_count.load(Ordering::SeqCst), 0);

        // Unsubscribing the last disposes the root.
        unsub_b();
        assert!(!source.is_active());
        assert_eq!(dispose_count.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn shared_source_close_disposes_and_rejects_future_subscriptions() {
        let dispose_count = Arc::new(AtomicUsize::new(0));
        let dispose_cb = Arc::clone(&dispose_count);
        let source = ReactiveSharedSource::with_attach(
            || "v1".to_owned(),
            Arc::new(move |_| {
                let d = Arc::clone(&dispose_cb);
                Box::new(move || {
                    d.fetch_add(1, Ordering::SeqCst);
                })
            }),
        );

        let _unsub = source.subscribe(Arc::new(|| {}));
        assert!(source.is_active());

        source.close();
        assert!(source.is_closed());
        assert!(!source.is_active());
        assert_eq!(source.listener_count(), 0);
        assert_eq!(dispose_count.load(Ordering::SeqCst), 1);

        // Subscribing after close is a no-op.
        let called = Arc::new(AtomicUsize::new(0));
        let called_cb = Arc::clone(&called);
        let noop = source.subscribe(Arc::new(move || {
            called_cb.fetch_add(1, Ordering::SeqCst);
        }));
        noop();
        assert_eq!(source.listener_count(), 0);
        assert_eq!(called.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn observe_shared_tracks_updates_and_unsubscribes_on_drop() {
        let current = Arc::new(AtomicUsize::new(1));
        let current_read = Arc::clone(&current);
        let source = Arc::new(shared_source(move || current_read.load(Ordering::SeqCst)));

        {
            let observer = observe_shared(source.clone());
            assert_eq!(observer.get(), 1);
            assert_eq!(source.listener_count(), 1);

            current.store(42, Ordering::SeqCst);
            source.refresh();
            assert_eq!(observer.get(), 42);
        }

        // Observer dropped -> unsubscribed automatically.
        assert_eq!(source.listener_count(), 0);
        assert!(!source.is_active());
    }
}
