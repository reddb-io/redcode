//! 1:1 port of `packages/gui-extensions/src/browser/restore.ts`.

use crate::gui_extensions::sdk::core::{CodecFn, MainStoreFrom, Persisted};
use crate::plugin_browser::rpc::TabID;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const MAX_TAB_URL: usize = 16_384;

/// A persisted browser tab's identity and URL.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredTab {
    pub id: TabID,
    pub url: String,
}

/// Persisted tab URLs and focused tab ID for one `${server}\n${session}` pane.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredRestoreState {
    pub tabs: Vec<StoredTab>,
    #[serde(rename = "focusedTabID")]
    pub focused_tab_id: Option<TabID>,
}

/// Options passed to [`MainStorage::store`], matching `Storage.store` in `sdk/main.ts`.
#[derive(Clone)]
pub struct MainStoreOptions {
    pub schema: CodecFn,
    pub initial: Value,
    pub from: Vec<MainStoreFrom>,
}

/// Options passed to [`MainStorage::remove`], matching `Storage.remove` in `sdk/main.ts`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MainStorageRemoveOptions {
    pub from: Vec<MainStoreFrom>,
}

/// Synchronous main-process storage surface from `packages/gui-extensions/src/sdk/main.ts`.
pub trait MainStorage: Send + Sync {
    fn store(
        &self,
        key: &str,
        options: MainStoreOptions,
    ) -> Arc<dyn Persisted<Value> + Send + Sync>;

    fn remove(&self, key: &str, options: Option<MainStorageRemoveOptions>);
}

fn validate_stored_value(value: Value) -> Result<Value, String> {
    let parsed: StoredRestoreState =
        serde_json::from_value(value).map_err(|e| format!("invalid stored restore state: {e}"))?;
    for tab in &parsed.tabs {
        if tab.url.chars().count() > MAX_TAB_URL {
            return Err(format!("tab url exceeds max length {MAX_TAB_URL}"));
        }
    }
    serde_json::to_value(&parsed).map_err(|e| e.to_string())
}

fn empty_value() -> Value {
    json!({
        "tabs": [],
        "focusedTabID": null
    })
}

fn legacy_from(key: &str) -> MainStoreFrom {
    MainStoreFrom::State {
        state: ("opencode.browser.dat".to_owned(), key.to_owned()),
    }
}

type PersistedValueStore = Arc<dyn Persisted<Value> + Send + Sync>;

/// Tab URLs and focus per `${server}\n${session}`, imported once from the desktop's own `opencode.browser.dat` rows.
#[derive(Clone)]
pub struct BrowserRestoreStore {
    storage: Arc<dyn MainStorage>,
    stores: Arc<Mutex<HashMap<String, PersistedValueStore>>>,
}

impl BrowserRestoreStore {
    fn open(&self, key: &str) -> Arc<dyn Persisted<Value> + Send + Sync> {
        let mut stores = self.stores.lock().unwrap();
        if let Some(existing) = stores.get(key) {
            return Arc::clone(existing);
        }
        let created = self.storage.store(
            &format!("restore:{key}"),
            MainStoreOptions {
                schema: Arc::new(validate_stored_value),
                initial: empty_value(),
                from: vec![legacy_from(key)],
            },
        );
        stores.insert(key.to_owned(), Arc::clone(&created));
        created
    }

    /// Loads the stored restore state for `key`, defaulting to empty tabs and no focus.
    pub fn load(&self, key: &str) -> StoredRestoreState {
        let target = self.open(key);
        target
            .value()
            .and_then(|v| validate_stored_value(v).ok())
            .and_then(|v| serde_json::from_value::<StoredRestoreState>(v).ok())
            .unwrap_or_default()
    }

    /// Saves tab URLs and focus for `key` when the canonical JSON differs from the stored value.
    pub fn save(&self, key: &str, state: &StoredRestoreState) {
        let target = self.open(key);
        let projected = StoredRestoreState {
            tabs: state
                .tabs
                .iter()
                .map(|tab| StoredTab {
                    id: tab.id.clone(),
                    url: tab.url.clone(),
                })
                .collect(),
            focused_tab_id: state.focused_tab_id.clone(),
        };
        let next_value = serde_json::to_value(&projected).unwrap_or_else(|_| empty_value());
        let current_json = target
            .value()
            .and_then(|v| serde_json::to_string(&v).ok())
            .unwrap_or_default();
        let next_json = serde_json::to_string(&next_value).unwrap_or_default();

        if current_json != next_json {
            target.set(next_value);
        }
    }

    /// Deletes the stored restore entry and drops any unimported desktop `opencode.browser.dat` row.
    pub fn remove(&self, key: &str) {
        self.storage.remove(
            &format!("restore:{key}"),
            Some(MainStorageRemoveOptions {
                from: vec![legacy_from(key)],
            }),
        );
        self.stores.lock().unwrap().remove(key);
    }
}

/// Creates a [`BrowserRestoreStore`] backed by `storage`.
pub fn create_browser_restore_store(storage: Arc<dyn MainStorage>) -> BrowserRestoreStore {
    BrowserRestoreStore {
        storage,
        stores: Arc::new(Mutex::new(HashMap::new())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::uuid::uuid;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct MemoryPersisted {
        value: Mutex<Value>,
        writes: AtomicUsize,
    }

    impl Persisted<Value> for MemoryPersisted {
        fn value(&self) -> Option<Value> {
            Some(self.value.lock().unwrap().clone())
        }

        fn ready(&self) -> bool {
            true
        }

        fn update(&self, mutate: Box<dyn FnOnce(&mut Value)>) {
            let mut guard = self.value.lock().unwrap();
            mutate(&mut guard);
            self.writes.fetch_add(1, Ordering::SeqCst);
        }

        fn set(&self, next: Value) {
            *self.value.lock().unwrap() = next;
            self.writes.fetch_add(1, Ordering::SeqCst);
        }
    }

    struct MockMainStorage {
        entries: Mutex<HashMap<String, Arc<MemoryPersisted>>>,
        legacy: Mutex<HashMap<(String, String), Value>>,
        removed: Mutex<Vec<(String, Option<MainStorageRemoveOptions>)>>,
        store_opens: AtomicUsize,
    }

    impl MockMainStorage {
        fn new() -> Self {
            Self {
                entries: Mutex::new(HashMap::new()),
                legacy: Mutex::new(HashMap::new()),
                removed: Mutex::new(Vec::new()),
                store_opens: AtomicUsize::new(0),
            }
        }
    }

    impl MainStorage for MockMainStorage {
        fn store(
            &self,
            key: &str,
            options: MainStoreOptions,
        ) -> Arc<dyn Persisted<Value> + Send + Sync> {
            self.store_opens.fetch_add(1, Ordering::SeqCst);
            let mut entries = self.entries.lock().unwrap();
            if let Some(existing) = entries.get(key) {
                return Arc::clone(existing) as Arc<dyn Persisted<Value> + Send + Sync>;
            }

            let imported = options.from.iter().find_map(|source| match source {
                MainStoreFrom::State { state } => self.legacy.lock().unwrap().remove(state),
                MainStoreFrom::Settings { .. } => None,
            });
            let initial = imported
                .and_then(|v| (options.schema)(v).ok())
                .unwrap_or(options.initial);

            let handle = Arc::new(MemoryPersisted {
                value: Mutex::new(initial),
                writes: AtomicUsize::new(0),
            });
            entries.insert(key.to_owned(), Arc::clone(&handle));
            handle
        }

        fn remove(&self, key: &str, options: Option<MainStorageRemoveOptions>) {
            self.entries.lock().unwrap().remove(key);
            if let Some(ref opts) = options {
                for source in &opts.from {
                    if let MainStoreFrom::State { state } = source {
                        self.legacy.lock().unwrap().remove(state);
                    }
                }
            }
            self.removed.lock().unwrap().push((key.to_owned(), options));
        }
    }

    #[test]
    fn loads_saves_deduplicates_writes_and_removes_including_legacy_rows() {
        let storage = Arc::new(MockMainStorage::new());
        let tab1 = TabID::parse(format!("tab_{}", uuid())).unwrap();
        let key = "sidecar\nses_1";

        storage.legacy.lock().unwrap().insert(
            ("opencode.browser.dat".to_owned(), key.to_owned()),
            json!({
                "tabs": [{ "id": tab1.as_str(), "url": "https://example.com" }],
                "focusedTabID": tab1.as_str()
            }),
        );

        let restore = create_browser_restore_store(Arc::clone(&storage) as Arc<dyn MainStorage>);
        let loaded = restore.load(key);
        assert_eq!(
            loaded,
            StoredRestoreState {
                tabs: vec![StoredTab {
                    id: tab1.clone(),
                    url: "https://example.com".to_owned()
                }],
                focused_tab_id: Some(tab1.clone())
            }
        );

        // Saving identical state does not trigger a write.
        restore.save(key, &loaded);
        assert_eq!(
            storage.entries.lock().unwrap()["restore:sidecar\nses_1"]
                .writes
                .load(Ordering::SeqCst),
            0
        );

        // Saving changed state writes once and caches the opened store handle.
        let mut updated = loaded.clone();
        updated.focused_tab_id = None;
        restore.save(key, &updated);
        assert_eq!(
            storage.entries.lock().unwrap()["restore:sidecar\nses_1"]
                .writes
                .load(Ordering::SeqCst),
            1
        );
        assert_eq!(storage.store_opens.load(Ordering::SeqCst), 1);

        // Remove drops both the store key and the legacy row reference.
        restore.remove(key);
        let removed = storage.removed.lock().unwrap();
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].0, "restore:sidecar\nses_1");
        assert_eq!(
            removed[0].1.as_ref().unwrap().from,
            vec![MainStoreFrom::State {
                state: ("opencode.browser.dat".to_owned(), key.to_owned())
            }]
        );
        drop(removed);

        // Reloading after remove returns the empty default state.
        assert_eq!(restore.load(key), StoredRestoreState::default());
    }
}
