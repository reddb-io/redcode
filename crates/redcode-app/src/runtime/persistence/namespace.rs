//! 1:1 port of `packages/app/src/runtime/persistence/namespace.ts`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;
use tokio::task::JoinHandle;

pub const NAMESPACE_FLUSH_DELAY: u64 = 100;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NamespaceSnapshot {
    pub items: BTreeMap<String, String>,
    pub revision: i64,
}

/// Host-side store for one namespace: one bulk read, one bulk write.
/// The host stamps every update with a monotonic revision and reports it with reads, acks, and change events.
pub trait NamespaceDriver: Send + Sync {
    fn items(&self, name: &str) -> BoxFuture<Result<NamespaceSnapshot, String>>;
    fn update(
        &self,
        name: &str,
        insert: BTreeMap<String, String>,
        remove: Vec<String>,
    ) -> BoxFuture<Result<i64, String>>;
    fn clear(&self, name: &str) -> BoxFuture<Result<(), String>>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NamespaceStorageOptions {
    pub delay: Option<u64>,
}

struct LocalEntry {
    seq: u64,
    value: Option<String>,
}

struct DeferredEntry {
    revision: i64,
    value: Option<String>,
}

enum LoadState {
    Idle,
    Loading(Arc<Notify>),
    Loaded,
}

struct Inner {
    cache: BTreeMap<String, String>,
    local: HashMap<String, LocalEntry>,
    dirty: HashSet<String>,
    inflight: HashMap<u64, Arc<Notify>>,
    next_inflight_id: u64,
    applied: HashMap<String, i64>,
    floor: i64,
    deferred: HashMap<String, DeferredEntry>,
    seq: u64,
    load_state: LoadState,
    timer: Option<JoinHandle<()>>,
}

impl Inner {
    fn place(&mut self, key: String, value: Option<String>, revision: i64) {
        match value {
            None => {
                self.cache.remove(&key);
            }
            Some(v) => {
                self.cache.insert(key.clone(), v);
            }
        }
        self.applied.insert(key, revision);
    }

    fn acknowledge(&mut self, key: &str, revision: i64) {
        self.local.remove(key);
        let later = self.deferred.remove(key);
        if let Some(later) = later
            && later.revision > revision
        {
            self.place(key.to_string(), later.value, later.revision);
            return;
        }
        self.applied.insert(key.to_string(), revision);
    }
}

#[derive(Clone)]
pub struct NamespaceStorage {
    driver: Arc<dyn NamespaceDriver>,
    name: String,
    delay: u64,
    inner: Arc<Mutex<Inner>>,
}

impl NamespaceStorage {
    fn start_load(&self) -> Option<Arc<Notify>> {
        let mut inner = self.inner.lock().unwrap();
        match &inner.load_state {
            LoadState::Loaded => return None,
            LoadState::Loading(notify) => return Some(notify.clone()),
            LoadState::Idle => {}
        }
        let notify = Arc::new(Notify::new());
        inner.load_state = LoadState::Loading(notify.clone());
        drop(inner);

        let fut = self.driver.items(&self.name);
        let this = self.clone();
        let done_notify = notify.clone();
        tokio::spawn(async move {
            if let Ok(loaded) = fut.await {
                let mut inner = this.inner.lock().unwrap();
                // If `clear()` ran while the load was in flight, `load_state` is already `Loaded`.
                if matches!(inner.load_state, LoadState::Loading(_)) {
                    inner.floor = loaded.revision;
                    let existing_keys: Vec<String> = inner.cache.keys().cloned().collect();
                    for key in existing_keys {
                        let is_stale = !inner.local.contains_key(&key)
                            && *inner.applied.get(&key).unwrap_or(&-1) <= loaded.revision;
                        if !loaded.items.contains_key(&key) && is_stale {
                            inner.place(key, None, loaded.revision);
                        }
                    }
                    for (key, value) in loaded.items {
                        let is_stale = !inner.local.contains_key(&key)
                            && *inner.applied.get(&key).unwrap_or(&-1) <= loaded.revision;
                        if is_stale {
                            inner.place(key, Some(value), loaded.revision);
                        }
                    }
                    inner.load_state = LoadState::Loaded;
                }
            } else {
                let mut inner = this.inner.lock().unwrap();
                if matches!(inner.load_state, LoadState::Loading(_)) {
                    inner.load_state = LoadState::Idle;
                }
            }
            done_notify.notify_waiters();
        });

        Some(notify)
    }

    async fn wait_load(&self, notify: Option<Arc<Notify>>) {
        if let Some(notify) = notify {
            loop {
                let notified = notify.notified();
                if !matches!(self.inner.lock().unwrap().load_state, LoadState::Loading(_)) {
                    break;
                }
                notified.await;
            }
        }
    }

    fn write(&self, key: String, value: Option<String>) {
        let mut inner = self.inner.lock().unwrap();
        match &value {
            None => {
                inner.cache.remove(&key);
            }
            Some(v) => {
                inner.cache.insert(key.clone(), v.clone());
            }
        }
        inner.seq += 1;
        let seq = inner.seq;
        inner.local.insert(key.clone(), LocalEntry { seq, value });
        inner.dirty.insert(key);
        if inner.timer.is_none()
            && let Ok(handle) = tokio::runtime::Handle::try_current()
        {
            let this = self.clone();
            let delay = self.delay;
            inner.timer = Some(handle.spawn(async move {
                tokio::time::sleep(Duration::from_millis(delay)).await;
                this.flush().await;
            }));
        }
    }

    /// Reads an item, initiating a single namespace load synchronously on first access.
    pub fn get_item(&self, key: impl Into<String>) -> BoxFuture<Option<String>> {
        let key = key.into();
        let notify = self.start_load();
        let this = self.clone();
        Box::pin(async move {
            this.wait_load(notify).await;
            this.inner.lock().unwrap().cache.get(&key).cloned()
        })
    }

    /// Sets an item immediately in cache and queues it for the next batched flush.
    pub fn set_item(&self, key: impl Into<String>, value: impl Into<String>) {
        self.write(key.into(), Some(value.into()));
    }

    /// Removes an item immediately from cache and queues the removal for the next batched flush.
    pub fn remove_item(&self, key: impl Into<String>) {
        self.write(key.into(), None);
    }

    /// Clears cache, pending local changes, and the underlying driver namespace.
    pub async fn clear(&self) {
        {
            let mut inner = self.inner.lock().unwrap();
            if let Some(timer) = inner.timer.take() {
                timer.abort();
            }
            inner.cache.clear();
            inner.local.clear();
            inner.dirty.clear();
            inner.applied.clear();
            inner.deferred.clear();
            inner.load_state = LoadState::Loaded;
        }
        let _ = self.driver.clear(&self.name).await;
    }

    pub async fn key(&self, index: usize) -> Option<String> {
        let notify = self.start_load();
        self.wait_load(notify).await;
        self.inner.lock().unwrap().cache.keys().nth(index).cloned()
    }

    pub async fn get_length(&self) -> usize {
        let notify = self.start_load();
        self.wait_load(notify).await;
        self.inner.lock().unwrap().cache.len()
    }

    /// Hands any queued dirty changes to the driver synchronously and returns a future
    /// that resolves once all currently in-flight batches have completed.
    pub fn flush(&self) -> BoxFuture<()> {
        let batch_to_send = {
            let mut inner = self.inner.lock().unwrap();
            if let Some(timer) = inner.timer.take() {
                timer.abort();
            }
            if inner.dirty.is_empty() {
                None
            } else {
                let mut batch: Vec<(String, u64, Option<String>)> = Vec::new();
                let dirty_keys: Vec<String> = inner.dirty.drain().collect();
                for key in dirty_keys {
                    if let Some(entry) = inner.local.get(&key) {
                        batch.push((key, entry.seq, entry.value.clone()));
                    }
                }
                let mut insert = BTreeMap::new();
                let mut remove = Vec::new();
                for (key, _, value) in &batch {
                    match value {
                        Some(v) => {
                            insert.insert(key.clone(), v.clone());
                        }
                        None => {
                            remove.push(key.clone());
                        }
                    }
                }
                remove.sort();
                inner.next_inflight_id += 1;
                let id = inner.next_inflight_id;
                let notify = Arc::new(Notify::new());
                inner.inflight.insert(id, notify.clone());
                Some((id, notify, batch, insert, remove))
            }
        };

        if let Some((id, notify, batch, insert, remove)) = batch_to_send {
            // Invoke `driver.update` synchronously before spawning so batches reach the driver immediately.
            let request = self.driver.update(&self.name, insert, remove);
            let this = self.clone();
            tokio::spawn(async move {
                match request.await {
                    Ok(revision) => {
                        let mut inner = this.inner.lock().unwrap();
                        for (key, seq, _) in batch {
                            let is_current = inner.local.get(&key).is_some_and(|e| e.seq == seq);
                            if is_current {
                                inner.acknowledge(&key, revision);
                            }
                        }
                        inner.inflight.remove(&id);
                    }
                    Err(_error) => {
                        let mut inner = this.inner.lock().unwrap();
                        for (key, seq, _) in batch {
                            let is_current = inner.local.get(&key).is_some_and(|e| e.seq == seq);
                            if is_current {
                                inner.dirty.insert(key);
                            }
                        }
                        inner.inflight.remove(&id);
                    }
                }
                notify.notify_waiters();
            });
        }

        let waits: Vec<(u64, Arc<Notify>)> = self
            .inner
            .lock()
            .unwrap()
            .inflight
            .iter()
            .map(|(&id, n)| (id, n.clone()))
            .collect();
        let this = self.clone();
        Box::pin(async move {
            for (id, notify) in waits {
                loop {
                    let notified = notify.notified();
                    if !this.inner.lock().unwrap().inflight.contains_key(&id) {
                        break;
                    }
                    notified.await;
                }
            }
        })
    }

    /// Apply a change another window made at `revision`, unless this window already holds something newer.
    pub fn accept(&self, insert: BTreeMap<String, String>, remove: Vec<String>, revision: i64) {
        let mut inner = self.inner.lock().unwrap();
        if revision <= inner.floor {
            return;
        }
        let mut changes: Vec<(String, Option<String>)> = insert
            .into_iter()
            .map(|(k, v)| (k, Some(v)))
            .collect();
        changes.extend(remove.into_iter().map(|k| (k, None)));

        for (key, value) in changes {
            if inner.local.contains_key(&key) {
                let replace = inner
                    .deferred
                    .get(&key)
                    .is_none_or(|held| revision > held.revision);
                if replace {
                    inner
                        .deferred
                        .insert(key, DeferredEntry { revision, value });
                }
                continue;
            }
            let current_rev = *inner.applied.get(&key).unwrap_or(&inner.floor);
            if revision <= current_rev {
                continue;
            }
            inner.place(key, value, revision);
        }
    }
}

pub fn create_namespace_storage(
    driver: Arc<dyn NamespaceDriver>,
    name: impl Into<String>,
    options: NamespaceStorageOptions,
) -> NamespaceStorage {
    NamespaceStorage {
        driver,
        name: name.into(),
        delay: options.delay.unwrap_or(NAMESPACE_FLUSH_DELAY),
        inner: Arc::new(Mutex::new(Inner {
            cache: BTreeMap::new(),
            local: HashMap::new(),
            dirty: HashSet::new(),
            inflight: HashMap::new(),
            next_inflight_id: 0,
            applied: HashMap::new(),
            floor: -1,
            deferred: HashMap::new(),
            seq: 0,
            load_state: LoadState::Idle,
            timer: None,
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::oneshot;

    async fn wait_ms(ms: u64) {
        tokio::time::sleep(Duration::from_millis(ms)).await;
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Call {
        kind: String,
        name: String,
        insert: Option<BTreeMap<String, String>>,
        remove: Option<Vec<String>>,
    }

    #[derive(Clone, Debug)]
    struct HostEvent {
        insert: BTreeMap<String, String>,
        remove: Vec<String>,
        revision: i64,
    }

    type FailPredicate = Arc<dyn Fn(&BTreeMap<String, String>) -> bool + Send + Sync>;

    struct HostState {
        data: BTreeMap<String, BTreeMap<String, String>>,
        calls: Vec<Call>,
        events: Vec<HostEvent>,
        revision: i64,
        fail: FailPredicate,
        gate: Option<Arc<Notify>>,
        gate_open: bool,
    }

    #[derive(Clone)]
    struct MockHost {
        state: Arc<Mutex<HostState>>,
    }

    impl MockHost {
        fn new(initial: BTreeMap<String, BTreeMap<String, String>>) -> Self {
            Self {
                state: Arc::new(Mutex::new(HostState {
                    data: initial,
                    calls: Vec::new(),
                    events: Vec::new(),
                    revision: 0,
                    fail: Arc::new(|_| false),
                    gate: None,
                    gate_open: true,
                })),
            }
        }

        fn empty() -> Self {
            Self::new(BTreeMap::new())
        }

        fn driver(&self) -> Arc<dyn NamespaceDriver> {
            Arc::new(self.clone())
        }

        fn updates(&self) -> Vec<Call> {
            self.state
                .lock()
                .unwrap()
                .calls
                .iter()
                .filter(|c| c.kind == "update")
                .cloned()
                .collect()
        }

        fn set_fail_bool(&self, value: bool) {
            self.state.lock().unwrap().fail = Arc::new(move |_| value);
        }

        fn lock_gate(&self) -> Arc<Notify> {
            let notify = Arc::new(Notify::new());
            let mut s = self.state.lock().unwrap();
            s.gate = Some(notify.clone());
            s.gate_open = false;
            notify
        }

        fn unlock_gate(&self) {
            let mut s = self.state.lock().unwrap();
            s.gate_open = true;
            if let Some(notify) = s.gate.take() {
                notify.notify_waiters();
            }
        }

        fn deliver(&self, target: &NamespaceStorage, index: usize) {
            let event = self.state.lock().unwrap().events[index].clone();
            target.accept(event.insert, event.remove, event.revision);
        }
    }

    impl NamespaceDriver for MockHost {
        fn items(&self, name: &str) -> BoxFuture<Result<NamespaceSnapshot, String>> {
            let name = name.to_string();
            let state = self.state.clone();
            Box::pin(async move {
                let mut s = state.lock().unwrap();
                s.calls.push(Call {
                    kind: "items".into(),
                    name: name.clone(),
                    insert: None,
                    remove: None,
                });
                let items = s.data.get(&name).cloned().unwrap_or_default();
                let revision = s.revision;
                Ok(NamespaceSnapshot { items, revision })
            })
        }

        fn update(
            &self,
            name: &str,
            insert: BTreeMap<String, String>,
            remove: Vec<String>,
        ) -> BoxFuture<Result<i64, String>> {
            let name = name.to_string();
            let state = self.state.clone();
            // Record the call synchronously so tests can observe dispatch before awaiting.
            let gate = {
                let mut s = state.lock().unwrap();
                s.calls.push(Call {
                    kind: "update".into(),
                    name: name.clone(),
                    insert: Some(insert.clone()),
                    remove: Some(remove.clone()),
                });
                if s.gate_open {
                    None
                } else {
                    s.gate.clone()
                }
            };
            Box::pin(async move {
                if let Some(gate) = gate {
                    loop {
                        let notified = gate.notified();
                        if state.lock().unwrap().gate_open {
                            break;
                        }
                        notified.await;
                    }
                }
                let mut s = state.lock().unwrap();
                if (s.fail)(&insert) {
                    return Err("disk full".into());
                }
                let entry = s.data.entry(name).or_default();
                for (k, v) in &insert {
                    entry.insert(k.clone(), v.clone());
                }
                for k in &remove {
                    entry.remove(k);
                }
                s.revision += 1;
                let rev = s.revision;
                s.events.push(HostEvent {
                    insert,
                    remove,
                    revision: rev,
                });
                Ok(rev)
            })
        }

        fn clear(&self, name: &str) -> BoxFuture<Result<(), String>> {
            let name = name.to_string();
            let state = self.state.clone();
            Box::pin(async move {
                let mut s = state.lock().unwrap();
                s.calls.push(Call {
                    kind: "clear".into(),
                    name: name.clone(),
                    insert: None,
                    remove: None,
                });
                s.data.remove(&name);
                Ok(())
            })
        }
    }

    fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    }

    #[tokio::test]
    async fn loads_the_namespace_once_and_serves_reads_from_memory() {
        let h = MockHost::new(BTreeMap::from([(
            "w".to_string(),
            map(&[("tabs", "[]"), ("recent", "{}")]),
        )]));
        let storage = create_namespace_storage(
            h.driver(),
            "w",
            NamespaceStorageOptions { delay: Some(10) },
        );
        assert_eq!(storage.get_item("tabs").await.as_deref(), Some("[]"));
        assert_eq!(storage.get_item("recent").await.as_deref(), Some("{}"));
        assert_eq!(storage.get_item("missing").await, None);
        assert_eq!(storage.get_length().await, 2);
        let item_calls = h
            .state
            .lock()
            .unwrap()
            .calls
            .iter()
            .filter(|c| c.kind == "items")
            .count();
        assert_eq!(item_calls, 1);
    }

    #[tokio::test]
    async fn reads_its_own_writes_immediately_and_coalesces_them_into_one_update() {
        let h = MockHost::empty();
        let storage = create_namespace_storage(
            h.driver(),
            "w",
            NamespaceStorageOptions { delay: Some(15) },
        );
        storage.set_item("tabs", "[1]");
        storage.set_item("recent", "{}");
        storage.set_item("tabs", "[1,2]");
        storage.remove_item("recent");
        assert_eq!(storage.get_item("tabs").await.as_deref(), Some("[1,2]"));
        assert_eq!(storage.get_item("recent").await, None);
        assert!(h.updates().is_empty());
        wait_ms(45).await;
        assert_eq!(
            h.updates(),
            vec![Call {
                kind: "update".into(),
                name: "w".into(),
                insert: Some(map(&[("tabs", "[1,2]")])),
                remove: Some(vec!["recent".into()]),
            }]
        );
    }

    #[tokio::test]
    async fn writes_made_while_loading_win_over_the_loaded_snapshot() {
        let h = MockHost::new(BTreeMap::from([("w".to_string(), map(&[("tabs", "old")]))]));
        let storage = create_namespace_storage(
            h.driver(),
            "w",
            NamespaceStorageOptions { delay: Some(10) },
        );
        let read = storage.get_item("tabs");
        storage.set_item("tabs", "new");
        assert_eq!(read.await.as_deref(), Some("new"));
    }

    #[tokio::test]
    async fn flush_writes_now_and_resolves_after_the_driver_accepted_the_batch() {
        let h = MockHost::empty();
        let storage = create_namespace_storage(
            h.driver(),
            "w",
            NamespaceStorageOptions { delay: Some(10_000) },
        );
        storage.set_item("tabs", "[1]");
        storage.flush().await;
        assert_eq!(
            h.state
                .lock()
                .unwrap()
                .data
                .get("w")
                .and_then(|m| m.get("tabs"))
                .map(String::as_str),
            Some("[1]")
        );
        storage.flush().await;
        assert_eq!(h.updates().len(), 1);
    }

    #[tokio::test]
    async fn a_failed_update_keeps_unsuperseded_changes_queued_for_the_next_flush() {
        let h = MockHost::empty();
        let storage = create_namespace_storage(
            h.driver(),
            "w",
            NamespaceStorageOptions { delay: Some(10_000) },
        );
        h.set_fail_bool(true);
        storage.set_item("tabs", "[1]");
        storage.set_item("recent", "{}");
        storage.flush().await;
        assert!(!h.state.lock().unwrap().data.contains_key("w"));
        h.set_fail_bool(false);
        storage.set_item("tabs", "[2]");
        storage.flush().await;
        assert_eq!(
            h.state.lock().unwrap().data.get("w").cloned(),
            Some(map(&[("tabs", "[2]"), ("recent", "{}")]))
        );
    }

    #[tokio::test]
    async fn a_batch_is_handed_to_the_driver_synchronously_not_behind_an_earlier_reply() {
        let h = MockHost::empty();
        let _gate = h.lock_gate();
        let storage = create_namespace_storage(
            h.driver(),
            "w",
            NamespaceStorageOptions { delay: Some(10_000) },
        );
        storage.set_item("tabs", "[1]");
        let _f1 = storage.flush();
        storage.set_item("tabs", "[2]");
        let _f2 = storage.flush();
        assert_eq!(
            h.updates()
                .into_iter()
                .map(|c| c.insert.unwrap())
                .collect::<Vec<_>>(),
            vec![map(&[("tabs", "[1]")]), map(&[("tabs", "[2]")])]
        );
        h.unlock_gate();
        storage.flush().await;
    }

    struct DeferredDriver {
        items_rx: Mutex<Option<oneshot::Receiver<NamespaceSnapshot>>>,
        update_rx: Mutex<Option<oneshot::Receiver<i64>>>,
    }

    impl NamespaceDriver for DeferredDriver {
        fn items(&self, _name: &str) -> BoxFuture<Result<NamespaceSnapshot, String>> {
            let rx = self.items_rx.lock().unwrap().take().unwrap();
            Box::pin(async move { rx.await.map_err(|e| e.to_string()) })
        }

        fn update(
            &self,
            _name: &str,
            _insert: BTreeMap<String, String>,
            _remove: Vec<String>,
        ) -> BoxFuture<Result<i64, String>> {
            let rx = self.update_rx.lock().unwrap().take().unwrap();
            Box::pin(async move { rx.await.map_err(|e| e.to_string()) })
        }

        fn clear(&self, _name: &str) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }
    }

    #[tokio::test]
    async fn a_pending_load_or_an_external_change_cannot_overwrite_a_value_that_is_in_flight() {
        let (load_tx, load_rx) = oneshot::channel();
        let (acc_tx, acc_rx) = oneshot::channel();
        let driver = Arc::new(DeferredDriver {
            items_rx: Mutex::new(Some(load_rx)),
            update_rx: Mutex::new(Some(acc_rx)),
        });
        let storage = create_namespace_storage(
            driver,
            "g",
            NamespaceStorageOptions { delay: Some(10_000) },
        );
        let read = storage.get_item("model");
        storage.set_item("model", "local");
        let _f = storage.flush();
        storage.accept(map(&[("model", "other-window-older")]), Vec::new(), 1);
        load_tx
            .send(NamespaceSnapshot {
                items: map(&[("model", "snapshot-older")]),
                revision: 0,
            })
            .unwrap();
        assert_eq!(read.await.as_deref(), Some("local"));
        acc_tx.send(2).unwrap();
        storage.flush().await;
        assert_eq!(storage.get_item("model").await.as_deref(), Some("local"));
        storage.accept(map(&[("model", "other-window-newer")]), Vec::new(), 3);
        assert_eq!(
            storage.get_item("model").await.as_deref(),
            Some("other-window-newer")
        );
    }

    #[tokio::test]
    async fn a_failed_batch_does_not_requeue_a_value_a_later_batch_already_replaced() {
        let (first_tx, first_rx) = oneshot::channel::<()>();
        let updates = Arc::new(Mutex::new(Vec::<BTreeMap<String, String>>::new()));
        let data = Arc::new(Mutex::new(BTreeMap::<String, String>::new()));
        let rev = Arc::new(Mutex::new(0i64));

        struct PerBatchDriver {
            first_rx: Mutex<Option<oneshot::Receiver<()>>>,
            updates: Arc<Mutex<Vec<BTreeMap<String, String>>>>,
            data: Arc<Mutex<BTreeMap<String, String>>>,
            rev: Arc<Mutex<i64>>,
        }
        impl NamespaceDriver for PerBatchDriver {
            fn items(&self, _name: &str) -> BoxFuture<Result<NamespaceSnapshot, String>> {
                let d = self.data.lock().unwrap().clone();
                let r = *self.rev.lock().unwrap();
                Box::pin(async move {
                    Ok(NamespaceSnapshot {
                        items: d,
                        revision: r,
                    })
                })
            }
            fn update(
                &self,
                _name: &str,
                insert: BTreeMap<String, String>,
                _remove: Vec<String>,
            ) -> BoxFuture<Result<i64, String>> {
                self.updates.lock().unwrap().push(insert.clone());
                let is_old = insert.get("tabs").map(String::as_str) == Some("old");
                let rx = if is_old {
                    self.first_rx.lock().unwrap().take()
                } else {
                    None
                };
                let data = self.data.clone();
                let rev = self.rev.clone();
                Box::pin(async move {
                    if let Some(rx) = rx {
                        let _ = rx.await;
                    }
                    if is_old {
                        return Err("disk full".into());
                    }
                    for (k, v) in insert {
                        data.lock().unwrap().insert(k, v);
                    }
                    let mut r = rev.lock().unwrap();
                    *r += 1;
                    Ok(*r)
                })
            }
            fn clear(&self, _name: &str) -> BoxFuture<Result<(), String>> {
                Box::pin(async { Ok(()) })
            }
        }

        let driver = Arc::new(PerBatchDriver {
            first_rx: Mutex::new(Some(first_rx)),
            updates: updates.clone(),
            data: data.clone(),
            rev,
        });
        let storage = create_namespace_storage(
            driver,
            "w",
            NamespaceStorageOptions { delay: Some(10_000) },
        );
        storage.set_item("tabs", "old");
        let _f1 = storage.flush();
        storage.set_item("tabs", "new");
        let _f2 = storage.flush();
        wait_ms(10).await;
        assert_eq!(data.lock().unwrap().get("tabs").map(String::as_str), Some("new"));
        first_tx.send(()).unwrap();
        storage.flush().await;
        storage.flush().await;
        assert_eq!(
            *updates.lock().unwrap(),
            vec![map(&[("tabs", "old")]), map(&[("tabs", "new")])]
        );
        assert_eq!(data.lock().unwrap().get("tabs").map(String::as_str), Some("new"));
        assert_eq!(storage.get_item("tabs").await.as_deref(), Some("new"));
    }

    #[tokio::test]
    async fn an_event_that_reaches_a_window_after_a_newer_ack_for_the_same_key_is_ignored() {
        let h = MockHost::new(BTreeMap::from([(
            "g".to_string(),
            map(&[("model", "start")]),
        )]));
        let one = create_namespace_storage(
            h.driver(),
            "g",
            NamespaceStorageOptions { delay: Some(10_000) },
        );
        let two = create_namespace_storage(
            h.driver(),
            "g",
            NamespaceStorageOptions { delay: Some(10_000) },
        );
        one.get_item("model").await;
        two.get_item("model").await;
        one.set_item("model", "A");
        one.flush().await;
        two.set_item("model", "B");
        two.flush().await;

        h.deliver(&two, 0);
        assert_eq!(two.get_item("model").await.as_deref(), Some("B"));
        assert_eq!(
            h.state
                .lock()
                .unwrap()
                .data
                .get("g")
                .and_then(|m| m.get("model"))
                .map(String::as_str),
            Some("B")
        );
        h.deliver(&one, 1);
        assert_eq!(one.get_item("model").await.as_deref(), Some("B"));
    }

    #[tokio::test]
    async fn an_event_held_back_during_an_in_flight_write_wins_after_the_ack_if_host_applied_it_later()
    {
        let h = MockHost::empty();
        let _gate = h.lock_gate();
        let storage = create_namespace_storage(
            h.driver(),
            "g",
            NamespaceStorageOptions { delay: Some(10_000) },
        );
        storage.set_item("model", "mine");
        let _f = storage.flush();
        storage.accept(map(&[("model", "theirs")]), Vec::new(), 2);
        assert_eq!(storage.get_item("model").await.as_deref(), Some("mine"));
        h.unlock_gate();
        storage.flush().await;
        assert_eq!(storage.get_item("model").await.as_deref(), Some("theirs"));
    }

    #[tokio::test]
    async fn the_initial_load_removes_a_key_an_older_event_inserted_while_the_load_was_in_flight() {
        let (tx1, rx1) = oneshot::channel();
        let (_, upd1) = oneshot::channel();
        let driver1 = Arc::new(DeferredDriver {
            items_rx: Mutex::new(Some(rx1)),
            update_rx: Mutex::new(Some(upd1)),
        });
        let storage = create_namespace_storage(
            driver1,
            "g",
            NamespaceStorageOptions { delay: Some(10_000) },
        );
        let read = storage.get_item("model");
        storage.accept(map(&[("model", "inserted")]), Vec::new(), 41);
        tx1.send(NamespaceSnapshot {
            items: BTreeMap::new(),
            revision: 42,
        })
        .unwrap();
        assert_eq!(read.await, None);
        storage.accept(BTreeMap::new(), vec!["model".into()], 42);
        assert_eq!(storage.get_item("model").await, None);

        let (tx2, rx2) = oneshot::channel();
        let (_, upd2) = oneshot::channel();
        let driver2 = Arc::new(DeferredDriver {
            items_rx: Mutex::new(Some(rx2)),
            update_rx: Mutex::new(Some(upd2)),
        });
        let other = create_namespace_storage(
            driver2,
            "g",
            NamespaceStorageOptions { delay: Some(10_000) },
        );
        let pending = other.get_item("model");
        other.accept(map(&[("model", "after-snapshot")]), Vec::new(), 43);
        tx2.send(NamespaceSnapshot {
            items: BTreeMap::new(),
            revision: 42,
        })
        .unwrap();
        assert_eq!(pending.await.as_deref(), Some("after-snapshot"));
    }

    #[tokio::test]
    async fn an_event_older_than_the_initial_load_is_ignored() {
        let h = MockHost::new(BTreeMap::from([(
            "g".to_string(),
            map(&[("model", "loaded")]),
        )]));
        let _ = h.driver().update("g", map(&[("model", "loaded")]), Vec::new()).await;
        let storage = create_namespace_storage(
            h.driver(),
            "g",
            NamespaceStorageOptions { delay: Some(10_000) },
        );
        storage.get_item("model").await;
        storage.accept(map(&[("model", "before-load")]), Vec::new(), 1);
        assert_eq!(storage.get_item("model").await.as_deref(), Some("loaded"));
        storage.accept(BTreeMap::new(), vec!["model".into()], 2);
        assert_eq!(storage.get_item("model").await, None);
    }

    #[tokio::test]
    async fn clear_drops_the_cache_and_queued_changes_and_clears_the_driver() {
        let h = MockHost::new(BTreeMap::from([("w".to_string(), map(&[("tabs", "[]")]))]));
        let storage = create_namespace_storage(
            h.driver(),
            "w",
            NamespaceStorageOptions { delay: Some(10_000) },
        );
        storage.get_item("tabs").await;
        storage.set_item("recent", "{}");
        storage.clear().await;
        assert_eq!(storage.get_item("tabs").await, None);
        assert_eq!(storage.get_item("recent").await, None);
        let kinds: Vec<String> = h
            .state
            .lock()
            .unwrap()
            .calls
            .iter()
            .map(|c| c.kind.clone())
            .collect();
        assert_eq!(kinds, vec!["items".to_string(), "clear".to_string()]);
    }
}
