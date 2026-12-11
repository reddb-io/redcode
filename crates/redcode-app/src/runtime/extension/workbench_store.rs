//! 1:1 port of `packages/app/src/runtime/extension/workbench-store.ts`.

use crate::runtime::extension::workbench_model::{
    WORKBENCH_RATIO, WorkbenchGroup, WorkbenchState, workbench_initial,
};
use crate::runtime::persistence::schema::{optional, record};
use crate::runtime::persistence::storage::{
    Persist, PersistedSyncStorage, PersistencePlatformHost, SyncStorage, persisted,
};
use serde_json::{Map, Value, json};
use std::sync::{Arc, Mutex};

/// Shell tabs whose workbench is remembered; the oldest written leave first (`KEPT = 64`).
pub const WORKBENCH_KEPT_TABS: usize = 64;

/// Reactive accessor returning the routed shell tab key (`Accessor<string | undefined>`).
pub type TabKeyAccessor = Arc<dyn Fn() -> Option<String> + Send + Sync>;

/// State transition callback passed to [`Workbench::update`].
pub type WorkbenchChangeFn<'a> = &'a mut dyn FnMut(&WorkbenchState) -> WorkbenchState;

/// The workbench state the side region splits into groups with, for the routed shell tab
/// (`Workbench` in `panels.tsx`).
pub trait Workbench: Send + Sync {
    fn state(&self) -> WorkbenchState;
    fn update_with(&self, change: WorkbenchChangeFn<'_>);
}

fn decode_group(raw: &Value) -> Option<WorkbenchGroup> {
    match raw.as_str()? {
        "top" => Some(WorkbenchGroup::Top),
        "bottom" => Some(WorkbenchGroup::Bottom),
        _ => None,
    }
}

/// Decodes one `StoredWorkbench` entry; returns `None` if required fields (`ratio`, `expanded`)
/// are missing or out of bounds.
pub fn decode_workbench_state(raw: &Value) -> Option<WorkbenchState> {
    let obj = raw.as_object()?;
    let ratio = obj
        .get("ratio")
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite() && *n >= WORKBENCH_RATIO.min && *n <= WORKBENCH_RATIO.max)?;
    let expanded = obj.get("expanded").and_then(Value::as_bool)?;
    let placed = record(obj.get("placed"), decode_group);
    let top = optional(obj.get("top"), |v| v.as_str().map(str::to_owned));
    let bottom = optional(obj.get("bottom"), |v| v.as_str().map(str::to_owned));
    let maximized = optional(obj.get("maximized"), decode_group);

    Some(WorkbenchState {
        placed,
        top,
        bottom,
        ratio,
        maximized,
        expanded,
    })
}

/// Ordered per-tab workbench storage (`WorkbenchStorage`), preserving LRU write order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorkbenchStorageData {
    pub tabs: Vec<(String, WorkbenchState)>,
}

impl WorkbenchStorageData {
    pub fn get(&self, key: &str) -> Option<&WorkbenchState> {
        self.tabs
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, state)| state)
    }

    pub fn to_json_value(&self) -> Value {
        let mut tabs_obj = Map::with_capacity(self.tabs.len());
        for (key, state) in &self.tabs {
            let mut placed_obj = Map::with_capacity(state.placed.len());
            for (panel_key, group) in &state.placed {
                placed_obj.insert(
                    panel_key.clone(),
                    Value::String(match group {
                        WorkbenchGroup::Top => "top".to_owned(),
                        WorkbenchGroup::Bottom => "bottom".to_owned(),
                    }),
                );
            }
            let mut entry = Map::new();
            entry.insert("placed".to_owned(), Value::Object(placed_obj));
            if let Some(ref top) = state.top {
                entry.insert("top".to_owned(), Value::String(top.clone()));
            }
            if let Some(ref bottom) = state.bottom {
                entry.insert("bottom".to_owned(), Value::String(bottom.clone()));
            }
            entry.insert("ratio".to_owned(), json!(state.ratio));
            if let Some(maximized) = state.maximized {
                entry.insert(
                    "maximized".to_owned(),
                    Value::String(match maximized {
                        WorkbenchGroup::Top => "top".to_owned(),
                        WorkbenchGroup::Bottom => "bottom".to_owned(),
                    }),
                );
            }
            entry.insert("expanded".to_owned(), Value::Bool(state.expanded));
            tabs_obj.insert(key.clone(), Value::Object(entry));
        }
        let mut root = Map::new();
        root.insert("tabs".to_owned(), Value::Object(tabs_obj));
        Value::Object(root)
    }
}

/// Decodes `WorkbenchStorage`, recovering malformed per-tab entries to [`workbench_initial`].
pub fn decode_workbench_storage(raw: &Value) -> WorkbenchStorageData {
    let Some(tabs_obj) = raw
        .as_object()
        .and_then(|obj| obj.get("tabs"))
        .and_then(Value::as_object)
    else {
        return WorkbenchStorageData::default();
    };

    let mut tabs = Vec::with_capacity(tabs_obj.len());
    for (key, entry_val) in tabs_obj {
        let state = decode_workbench_state(entry_val).unwrap_or_else(workbench_initial);
        tabs.push((key.clone(), state));
    }
    WorkbenchStorageData { tabs }
}

fn normalize_workbench_json(raw: &str) -> Option<String> {
    let parsed: Value = serde_json::from_str(raw).ok()?;
    let decoded = decode_workbench_storage(&parsed);
    serde_json::to_string(&decoded.to_json_value()).ok()
}

/// Persisted per-tab workbench store returned by [`create_workbench`].
#[derive(Clone)]
pub struct WorkbenchStore {
    tab: TabKeyAccessor,
    data: Arc<Mutex<WorkbenchStorageData>>,
    storage: Option<Arc<PersistedSyncStorage>>,
    storage_key: String,
}

impl WorkbenchStore {
    /// Returns the workbench state for the currently routed shell tab, or [`workbench_initial`].
    pub fn state(&self) -> WorkbenchState {
        let key = (self.tab)();
        let Some(key) = key.as_deref().filter(|k| !k.is_empty()) else {
            return workbench_initial();
        };
        self.data
            .lock()
            .unwrap()
            .get(key)
            .cloned()
            .unwrap_or_else(workbench_initial)
    }

    /// Applies `change` to the routed shell tab's workbench state, moving the updated tab to the
    /// most-recently-written position and pruning the oldest entries beyond [`WORKBENCH_KEPT_TABS`].
    pub fn update(&self, change: impl FnOnce(&WorkbenchState) -> WorkbenchState) {
        let Some(key) = (self.tab)().filter(|k| !k.is_empty()) else {
            return;
        };

        let serialized = {
            let mut guard = self.data.lock().unwrap();
            let current = guard
                .get(&key)
                .cloned()
                .unwrap_or_else(workbench_initial);
            let next = change(&current);
            if next == current {
                return;
            }

            // Rewriting the entry moves it last, so the oldest written tabs are the ones pruned.
            let mut kept: Vec<(String, WorkbenchState)> = guard
                .tabs
                .drain(..)
                .filter(|(name, _)| name.as_str() != key)
                .collect();
            let drop_count = kept.len().saturating_sub(WORKBENCH_KEPT_TABS - 1);
            if drop_count > 0 {
                kept.drain(..drop_count);
            }
            kept.push((key, next));
            guard.tabs = kept;
            serde_json::to_string(&guard.to_json_value()).ok()
        };

        if let (Some(storage), Some(payload)) = (&self.storage, serialized) {
            storage.set_item(&self.storage_key, &payload);
        }
    }

    /// Returns the currently remembered tab keys in oldest-to-newest write order.
    pub fn stored_tab_keys(&self) -> Vec<String> {
        self.data
            .lock()
            .unwrap()
            .tabs
            .iter()
            .map(|(k, _)| k.clone())
            .collect()
    }
}

impl Workbench for WorkbenchStore {
    fn state(&self) -> WorkbenchState {
        WorkbenchStore::state(self)
    }

    fn update_with(&self, change: WorkbenchChangeFn<'_>) {
        WorkbenchStore::update(self, |current| change(current));
    }
}

/// The workbench of the routed shell tab, persisted per shell tab under `Persist.global("workbench")`
/// (`createWorkbench`).
pub fn create_workbench(
    tab: TabKeyAccessor,
    host: Option<&PersistencePlatformHost>,
) -> WorkbenchStore {
    let target = Persist::global("workbench");
    let storage_key = target.key.clone();

    if let Some(host) = host
        && let Ok((config, sync_storage)) = persisted(target, host, normalize_workbench_json)
    {
        let initial = sync_storage
            .get_item(&config.key)
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
            .map(|val| decode_workbench_storage(&val))
            .unwrap_or_default();

        return WorkbenchStore {
            tab,
            data: Arc::new(Mutex::new(initial)),
            storage: Some(Arc::new(sync_storage)),
            storage_key: config.key,
        };
    }

    WorkbenchStore {
        tab,
        data: Arc::new(Mutex::new(WorkbenchStorageData::default())),
        storage: None,
        storage_key,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::extension::workbench_model::{
        move_tabs, resize, select, toggle_expanded, toggle_maximized,
    };
    use crate::runtime::persistence::storage::{KvStorage, MemoryKvStorage};
    use crate::runtime::platform::platform::PlatformKind;

    fn test_host(kv: Arc<MemoryKvStorage>) -> PersistencePlatformHost {
        PersistencePlatformHost {
            kind: PlatformKind::Web,
            window_id: None,
            local_storage: kv as Arc<dyn KvStorage>,
            draft_remove: None,
        }
    }

    #[test]
    fn persists_per_tab_state_drops_removed_placements_and_ignores_no_op_or_missing_tab() {
        let kv = Arc::new(MemoryKvStorage::new());
        let host = test_host(Arc::clone(&kv));
        let active_tab = Arc::new(Mutex::new(Option::<String>::None));
        let tab_reader = {
            let t = Arc::clone(&active_tab);
            Arc::new(move || t.lock().unwrap().clone())
        };

        let wb = create_workbench(tab_reader, Some(&host));

        // No active tab -> returns initial and update is a no-op.
        assert_eq!(wb.state(), workbench_initial());
        wb.update(toggle_expanded);
        assert!(wb.stored_tab_keys().is_empty());
        assert!(kv.get_raw("opencode.global.dat:workbench").is_none());

        // Active tab A: update persists to global storage.
        *active_tab.lock().unwrap() = Some("tab-a".to_owned());
        wb.update(|s| {
            let moved = move_tabs(s, &["review:changes"], WorkbenchGroup::Bottom, |_| {
                WorkbenchGroup::Top
            });
            resize(&moved, 0.7, None)
        });
        assert_eq!(
            wb.state().placed.get("review:changes"),
            Some(&WorkbenchGroup::Bottom)
        );
        assert_eq!(wb.state().ratio, 0.7);

        // Moving back home drops the placement cleanly (reconcile semantics).
        wb.update(|s| {
            move_tabs(s, &["review:changes"], WorkbenchGroup::Top, |_| {
                WorkbenchGroup::Top
            })
        });
        assert!(wb.state().placed.is_empty());
        assert_eq!(wb.state().top.as_deref(), Some("review:changes"));

        // Re-opening from storage hydrates the persisted state.
        let hydrated = create_workbench(Arc::new(|| Some("tab-a".to_owned())), Some(&host));
        assert!(hydrated.state().placed.is_empty());
        assert_eq!(hydrated.state().top.as_deref(), Some("review:changes"));
        assert_eq!(hydrated.state().ratio, 0.7);

        // Tab B starts at initial independently of Tab A.
        *active_tab.lock().unwrap() = Some("tab-b".to_owned());
        assert_eq!(wb.state(), workbench_initial());
        wb.update(|s| toggle_maximized(s, WorkbenchGroup::Bottom));
        assert_eq!(wb.state().maximized, Some(WorkbenchGroup::Bottom));

        // No-op update does not reorder tabs.
        assert_eq!(wb.stored_tab_keys(), vec!["tab-a", "tab-b"]);
        *active_tab.lock().unwrap() = Some("tab-a".to_owned());
        wb.update(|s| s.clone());
        assert_eq!(wb.stored_tab_keys(), vec!["tab-a", "tab-b"]);
    }

    #[test]
    fn lru_prunes_oldest_written_tabs_beyond_kept_limit_and_moves_rewritten_tabs_last() {
        let active_tab = Arc::new(Mutex::new(Option::<String>::None));
        let tab_reader = {
            let t = Arc::clone(&active_tab);
            Arc::new(move || t.lock().unwrap().clone())
        };
        let wb = create_workbench(tab_reader, None);

        for i in 0..WORKBENCH_KEPT_TABS {
            *active_tab.lock().unwrap() = Some(format!("tab-{i}"));
            wb.update(|s| select(s, WorkbenchGroup::Top, &format!("panel:{i}")));
        }
        assert_eq!(wb.stored_tab_keys().len(), WORKBENCH_KEPT_TABS);
        assert_eq!(wb.stored_tab_keys()[0], "tab-0");

        // Rewriting tab-0 moves it last, so tab-1 becomes the oldest.
        *active_tab.lock().unwrap() = Some("tab-0".to_owned());
        wb.update(toggle_expanded);
        assert_eq!(wb.stored_tab_keys().last().map(String::as_str), Some("tab-0"));
        assert_eq!(wb.stored_tab_keys()[0], "tab-1");

        // Writing a 65th tab evicts tab-1 while preserving tab-0.
        *active_tab.lock().unwrap() = Some("tab-new".to_owned());
        wb.update(toggle_expanded);
        let keys = wb.stored_tab_keys();
        assert_eq!(keys.len(), WORKBENCH_KEPT_TABS);
        assert!(!keys.contains(&"tab-1".to_owned()));
        assert!(keys.contains(&"tab-0".to_owned()));
        assert_eq!(keys.last().map(String::as_str), Some("tab-new"));
    }

    #[test]
    fn recovers_malformed_stored_entries_and_validates_ratio_bounds() {
        let decoded = decode_workbench_storage(&json!({
            "tabs": {
                "valid": {
                    "placed": { "review:changes": "bottom" },
                    "top": "context:main",
                    "ratio": 0.4,
                    "maximized": "top",
                    "expanded": true
                },
                "out-of-range-ratio": {
                    "placed": {},
                    "ratio": 0.99,
                    "expanded": false
                },
                "bad-placed": {
                    "placed": { "k": "invalid-group" },
                    "ratio": 0.5,
                    "expanded": false
                },
                "corrupt": "not-an-object"
            }
        }));

        let valid = decoded.get("valid").unwrap();
        assert_eq!(valid.ratio, 0.4);
        assert_eq!(valid.top.as_deref(), Some("context:main"));
        assert_eq!(valid.maximized, Some(WorkbenchGroup::Top));
        assert!(valid.expanded);
        assert_eq!(
            valid.placed.get("review:changes"),
            Some(&WorkbenchGroup::Bottom)
        );

        // Out-of-range ratio and corrupt object fall back to WORKBENCH_INITIAL.
        assert_eq!(decoded.get("out-of-range-ratio"), Some(&workbench_initial()));
        assert_eq!(decoded.get("corrupt"), Some(&workbench_initial()));

        // Strict Persistence.record discards invalid placed map while keeping valid sibling fields.
        let bad_placed = decoded.get("bad-placed").unwrap();
        assert!(bad_placed.placed.is_empty());
        assert_eq!(bad_placed.ratio, 0.5);
    }
}
