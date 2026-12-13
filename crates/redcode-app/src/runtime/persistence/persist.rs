//! 1:1 port of `packages/app/src/runtime/persistence/persist.ts`.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tokio::task::JoinHandle;

pub const PERSIST_SAVE_DELAY: u64 = 100;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

pub type SaveFn = Arc<dyn Fn() + Send + Sync>;
pub type NotifyFn = Arc<dyn Fn(&str, &str) + Send + Sync>;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static PENDING: LazyLock<Mutex<HashMap<u64, SaveFn>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Serialize and write every store with unsaved changes now.
pub fn flush_persisted() {
    let callbacks: Vec<Arc<dyn Fn() + Send + Sync>> = PENDING
        .lock()
        .unwrap()
        .values()
        .cloned()
        .collect();
    for save in callbacks {
        save();
    }
}

pub enum StorageRead {
    Sync(Option<String>),
    Async(BoxFuture<Option<String>>),
}

pub trait PersistStorage: Send + Sync {
    fn get_item(&self, key: &str) -> StorageRead;
    fn set_item(&self, key: &str, value: String);
    fn remove_item(&self, key: &str);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistSyncData {
    pub key: String,
    pub new_value: Option<String>,
    pub url: Option<String>,
    pub time_stamp: u64,
}

pub type PersistSyncCallback = Arc<dyn Fn(PersistSyncData) + Send + Sync>;

pub struct PersistSyncApi {
    pub subscribe: Arc<dyn Fn(PersistSyncCallback) + Send + Sync>,
    pub notify: NotifyFn,
    pub current_url: Option<String>,
}

pub type WriteOverride<T> = Arc<dyn Fn(&T, &str) + Send + Sync>;

pub struct PersistStoreInput<T: Send + Sync + 'static> {
    pub store: Arc<Mutex<T>>,
    pub name: String,
    pub storage: Arc<dyn PersistStorage>,
    pub serialize: Arc<dyn Fn(&T) -> String + Send + Sync>,
    pub deserialize: Arc<dyn Fn(&str) -> T + Send + Sync>,
    pub sync: Option<PersistSyncApi>,
    pub delay: Option<u64>,
    /// Replaces `storage.set_item` for stores whose storage can take the value itself.
    pub write: Option<WriteOverride<T>>,
}

struct PersistState<T> {
    store: Arc<Mutex<T>>,
    name: String,
    storage: Arc<dyn PersistStorage>,
    serialize: Arc<dyn Fn(&T) -> String + Send + Sync>,
    deserialize: Arc<dyn Fn(&str) -> T + Send + Sync>,
    notify: Option<NotifyFn>,
    write: Option<WriteOverride<T>>,
    delay: u64,
    id: u64,
    dirty: bool,
    touched: bool,
    last: Option<String>,
    remote: Option<String>,
    timer: Option<JoinHandle<()>>,
}

impl<T: Send + Sync + 'static> PersistState<T> {
    fn hydrate(&mut self, raw: String) {
        let decoded = (self.deserialize)(&raw);
        self.last = Some(raw);
        *self.store.lock().unwrap() = decoded;
    }

    fn save(&mut self) {
        if let Some(timer) = self.timer.take() {
            timer.abort();
        }
        PENDING.lock().unwrap().remove(&self.id);

        if !self.dirty {
            return;
        }
        self.dirty = false;
        let held = self.remote.take();
        let next = {
            let guard = self.store.lock().unwrap();
            (self.serialize)(&guard)
        };

        if self.last.as_deref() == Some(next.as_str()) {
            if let Some(held) = held
                && self.last.as_deref() != Some(held.as_str())
            {
                self.hydrate(held);
            }
            return;
        }

        self.last = Some(next.clone());
        if let Some(notify) = &self.notify {
            notify(&self.name, &next);
        }

        if let Some(write) = &self.write {
            let guard = self.store.lock().unwrap();
            write(&guard, &next);
            return;
        }
        self.storage.set_item(&self.name, next);
    }
}

pub struct PersistedStore<T: Send + Sync + 'static> {
    inner: Arc<Mutex<PersistState<T>>>,
    save_fn: Arc<dyn Fn() + Send + Sync>,
}

impl<T: Send + Sync + 'static> PersistedStore<T> {
    pub fn store(&self) -> Arc<Mutex<T>> {
        self.inner.lock().unwrap().store.clone()
    }

    pub fn update(&self, mutate: impl FnOnce(&mut T)) {
        let (id, delay) = {
            let mut state = self.inner.lock().unwrap();
            {
                let mut guard = state.store.lock().unwrap();
                mutate(&mut guard);
            }
            state.dirty = true;
            state.touched = true;
            (state.id, state.delay)
        };

        PENDING.lock().unwrap().insert(id, self.save_fn.clone());

        let mut state = self.inner.lock().unwrap();
        if state.timer.is_none()
            && let Ok(handle) = tokio::runtime::Handle::try_current()
        {
            let save_fn = self.save_fn.clone();
            state.timer = Some(handle.spawn(async move {
                tokio::time::sleep(Duration::from_millis(delay)).await;
                save_fn();
            }));
        }
    }

    pub fn flush(&self) {
        (self.save_fn)();
    }
}

impl<T: Send + Sync + 'static> Drop for PersistedStore<T> {
    fn drop(&mut self) {
        (self.save_fn)();
    }
}

pub fn persist_store<T: Send + Sync + 'static>(input: PersistStoreInput<T>) -> PersistedStore<T> {
    let delay = input.delay.unwrap_or(PERSIST_SAVE_DELAY);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let sync_subscribe = input.sync.as_ref().map(|s| s.subscribe.clone());
    let sync_notify = input.sync.as_ref().map(|s| s.notify.clone());
    let current_url = input
        .sync
        .as_ref()
        .and_then(|s| s.current_url.clone())
        .unwrap_or_default();
    let name = input.name.clone();
    let storage = input.storage.clone();

    let inner = Arc::new(Mutex::new(PersistState {
        store: input.store,
        name: input.name,
        storage: input.storage,
        serialize: input.serialize,
        deserialize: input.deserialize,
        notify: sync_notify,
        write: input.write,
        delay,
        id,
        dirty: false,
        touched: false,
        last: None,
        remote: None,
        timer: None,
    }));

    let inner_for_save = inner.clone();
    let save_fn: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        inner_for_save.lock().unwrap().save();
    });

    match storage.get_item(&name) {
        StorageRead::Sync(Some(raw)) if !raw.is_empty() => {
            inner.lock().unwrap().hydrate(raw);
        }
        StorageRead::Sync(_) => {}
        StorageRead::Async(fut) => {
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                let inner_ref = inner.clone();
                handle.spawn(async move {
                    if let Some(raw) = fut.await
                        && !raw.is_empty()
                    {
                        let mut state = inner_ref.lock().unwrap();
                        if !state.touched {
                            state.hydrate(raw);
                        }
                    }
                });
            }
        }
    }

    if let Some(subscribe) = sync_subscribe {
        let inner_ref = inner.clone();
        let expected_name = name;
        subscribe(Arc::new(move |data: PersistSyncData| {
            let incoming_url = data.url.as_deref().unwrap_or(current_url.as_str());
            if data.key != expected_name || incoming_url != current_url {
                return;
            }
            let Some(new_value) = data.new_value.filter(|v| !v.is_empty()) else {
                return;
            };
            let mut state = inner_ref.lock().unwrap();
            if state.dirty {
                state.remote = Some(new_value);
                return;
            }
            if state.last.as_deref() == Some(new_value.as_str()) {
                return;
            }
            state.hydrate(new_value);
        }));
    }

    PersistedStore { inner, save_fn }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};

    async fn wait_ms(ms: u64) {
        tokio::time::sleep(Duration::from_millis(ms)).await;
    }

    #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
    struct State {
        count: i64,
        label: String,
    }

    struct MemStorage {
        initial: Option<String>,
        writes: Arc<Mutex<Vec<String>>>,
    }

    impl PersistStorage for MemStorage {
        fn get_item(&self, _key: &str) -> StorageRead {
            StorageRead::Sync(self.initial.clone())
        }

        fn set_item(&self, _key: &str, value: String) {
            self.writes.lock().unwrap().push(value);
        }

        fn remove_item(&self, _key: &str) {}
    }

    struct Harness {
        store: Arc<Mutex<State>>,
        persist: PersistedStore<State>,
        writes: Arc<Mutex<Vec<String>>>,
    }

    fn setup(initial: Option<String>, delay: Option<u64>, sync: Option<PersistSyncApi>) -> Harness {
        let writes = Arc::new(Mutex::new(Vec::new()));
        let store = Arc::new(Mutex::new(State {
            count: 0,
            label: String::new(),
        }));
        let storage = Arc::new(MemStorage {
            initial,
            writes: writes.clone(),
        });
        let persist = persist_store(PersistStoreInput {
            store: store.clone(),
            name: "state".into(),
            storage,
            serialize: Arc::new(|v| serde_json::to_string(v).unwrap()),
            deserialize: Arc::new(|raw| serde_json::from_str(raw).unwrap()),
            sync,
            delay: Some(delay.unwrap_or(10)),
            write: None,
        });
        Harness {
            store,
            persist,
            writes,
        }
    }

    fn json_state(count: i64, label: &str) -> String {
        serde_json::to_string(&State {
            count,
            label: label.to_string(),
        })
        .unwrap()
    }

    type SyncListeners = Arc<Mutex<Vec<PersistSyncCallback>>>;

    fn make_sync() -> (PersistSyncApi, SyncListeners, Arc<Mutex<Vec<String>>>) {
        let listeners = Arc::new(Mutex::new(Vec::<PersistSyncCallback>::new()));
        let sent = Arc::new(Mutex::new(Vec::<String>::new()));
        let l_ref = listeners.clone();
        let s_ref = sent.clone();
        let api = PersistSyncApi {
            subscribe: Arc::new(move |cb| l_ref.lock().unwrap().push(cb)),
            notify: Arc::new(move |_key, next| s_ref.lock().unwrap().push(next.to_string())),
            current_url: None,
        };
        (api, listeners, sent)
    }

    fn emit(listeners: &Arc<Mutex<Vec<PersistSyncCallback>>>, new_value: String) {
        let cb = listeners.lock().unwrap()[0].clone();
        cb(PersistSyncData {
            key: "state".into(),
            new_value: Some(new_value),
            url: None,
            time_stamp: 0,
        });
    }

    static GLOBAL_FLUSH_LOCK: LazyLock<tokio::sync::Mutex<()>> =
        LazyLock::new(|| tokio::sync::Mutex::new(()));

    #[tokio::test(start_paused = true)]
    async fn marks_the_store_dirty_on_set_and_writes_once_after_the_delay() {
        let _guard = GLOBAL_FLUSH_LOCK.lock().await;
        let h = setup(None, Some(15), None);
        h.persist.update(|s| s.count = 1);
        h.persist.update(|s| s.count = 2);
        h.persist.update(|s| s.label = "a".into());
        assert_eq!(h.store.lock().unwrap().count, 2);
        assert!(h.writes.lock().unwrap().is_empty());
        wait_ms(45).await;
        let writes = h.writes.lock().unwrap().clone();
        assert_eq!(writes, vec![json_state(2, "a")]);
        drop(h);
    }

    #[test]
    fn skips_the_write_when_the_serialized_value_did_not_change() {
        let h = setup(None, Some(10_000), None);
        h.persist.update(|s| s.count = 1);
        h.persist.flush();
        h.persist.update(|s| s.count = 1);
        h.persist.flush();
        assert_eq!(h.writes.lock().unwrap().len(), 1);
    }

    #[test]
    fn hydrates_synchronously_from_sync_storage_without_writing_back() {
        let h = setup(Some(json_state(5, "saved")), Some(10_000), None);
        assert_eq!(
            *h.store.lock().unwrap(),
            State {
                count: 5,
                label: "saved".into()
            }
        );
        h.persist.flush();
        assert!(h.writes.lock().unwrap().is_empty());
    }

    #[test]
    fn applies_another_windows_value_when_clean_and_ignores_it_while_dirty() {
        let (sync, listeners, sent) = make_sync();
        let h = setup(None, Some(10_000), Some(sync));

        emit(&listeners, json_state(3, "remote"));
        assert_eq!(
            *h.store.lock().unwrap(),
            State {
                count: 3,
                label: "remote".into()
            }
        );
        h.persist.update(|s| s.label = "local".into());
        emit(&listeners, json_state(4, "remote-2"));
        assert_eq!(
            *h.store.lock().unwrap(),
            State {
                count: 3,
                label: "local".into()
            }
        );
        h.persist.flush();
        assert_eq!(*sent.lock().unwrap(), vec![json_state(3, "local")]);
    }

    #[test]
    fn a_remote_value_arriving_during_a_no_op_local_set_is_adopted_when_the_save_finds_no_change() {
        let (sync, listeners, sent) = make_sync();
        let h = setup(None, Some(10_000), Some(sync));

        h.persist.update(|s| s.count = 1);
        h.persist.flush();
        h.persist.update(|s| s.count = 1);
        emit(&listeners, json_state(1, "remote"));
        assert_eq!(h.store.lock().unwrap().label, "");
        h.persist.flush();
        assert_eq!(
            *h.store.lock().unwrap(),
            State {
                count: 1,
                label: "remote".into()
            }
        );
        assert_eq!(h.writes.lock().unwrap().len(), 1);
        assert_eq!(sent.lock().unwrap().len(), 1);
        h.persist.update(|s| s.count = 1);
        h.persist.flush();
        assert_eq!(h.writes.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_remote_revert_to_the_saved_value_during_a_no_op_local_set_clears_an_earlier_held_change() {
        let (sync, listeners, _sent) = make_sync();
        let h = setup(None, Some(10_000), Some(sync));

        h.persist.update(|s| s.label = "saved".into());
        h.persist.flush();
        h.persist.update(|s| s.label = "saved".into());
        emit(&listeners, json_state(0, "changed"));
        emit(&listeners, json_state(0, "saved"));
        h.persist.flush();
        assert_eq!(
            *h.store.lock().unwrap(),
            State {
                count: 0,
                label: "saved".into()
            }
        );
        assert_eq!(h.writes.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_remote_value_arriving_during_a_real_local_change_is_dropped_in_favour_of_the_local_one() {
        let (sync, listeners, _sent) = make_sync();
        let h = setup(None, Some(10_000), Some(sync));

        h.persist.update(|s| s.count = 1);
        emit(&listeners, json_state(9, "remote"));
        h.persist.flush();
        assert_eq!(
            *h.store.lock().unwrap(),
            State {
                count: 1,
                label: String::new()
            }
        );
        assert_eq!(*h.writes.lock().unwrap(), vec![json_state(1, "")]);
    }

    #[tokio::test]
    async fn disposing_the_owner_and_flush_persisted_both_save_pending_changes() {
        let _guard = GLOBAL_FLUSH_LOCK.lock().await;
        let first = setup(None, Some(10_000), None);
        let first_writes = first.writes.clone();
        first.persist.update(|s| s.count = 1);
        drop(first);
        assert_eq!(first_writes.lock().unwrap().len(), 1);

        let second = setup(None, Some(10_000), None);
        let second_writes = second.writes.clone();
        second.persist.update(|s| s.count = 2);
        flush_persisted();
        assert_eq!(*second_writes.lock().unwrap(), vec![json_state(2, "")]);
        drop(second);
        assert_eq!(second_writes.lock().unwrap().len(), 1);
    }
}
