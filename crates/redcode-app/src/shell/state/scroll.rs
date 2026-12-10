//! 1:1 port of `packages/app/src/shell/state/scroll.ts`.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use tokio::task::JoinHandle;
use tokio::time::{Duration, sleep};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionScroll {
    pub x: f64,
    pub y: f64,
}

pub type ScrollMap = BTreeMap<String, SessionScroll>;

pub type GetSnapshotFn = Box<dyn Fn(&str) -> Option<ScrollMap> + Send + Sync>;
pub type OnFlushFn = Box<dyn Fn(&str, ScrollMap) + Send + Sync>;

pub struct ScrollPersistenceOptions {
    pub debounce_ms: Option<u64>,
    pub get_snapshot: GetSnapshotFn,
    pub on_flush: OnFlushFn,
}

struct ScrollInner {
    wait_ms: u64,
    get_snapshot: GetSnapshotFn,
    on_flush: OnFlushFn,
    cache: HashMap<String, ScrollMap>,
    dirty: HashSet<String>,
    timers: HashMap<String, JoinHandle<()>>,
}

#[derive(Clone)]
pub struct ScrollPersistence {
    inner: Arc<Mutex<ScrollInner>>,
}

fn clone_map(input: Option<&ScrollMap>) -> ScrollMap {
    input.cloned().unwrap_or_default()
}

fn flush_locked(inner: &Arc<Mutex<ScrollInner>>, session_key: &str) {
    let payload = {
        let mut state = inner.lock().unwrap();
        if let Some(handle) = state.timers.remove(session_key) {
            handle.abort();
        }
        if !state.dirty.remove(session_key) {
            return;
        }
        clone_map(state.cache.get(session_key))
    };

    let state = inner.lock().unwrap();
    (state.on_flush)(session_key, payload);
}

impl ScrollPersistence {
    pub fn seed(&self, session_key: &str) {
        let mut state = self.inner.lock().unwrap();
        let next = clone_map((state.get_snapshot)(session_key).as_ref());
        match state.cache.get(session_key) {
            None => {
                state.cache.insert(session_key.to_string(), next);
            }
            Some(current) => {
                if !current.is_empty() || next.is_empty() {
                    return;
                }
                state.cache.insert(session_key.to_string(), next);
            }
        }
    }

    pub fn scroll(&self, session_key: &str, tab: &str) -> Option<SessionScroll> {
        self.seed(session_key);
        let state = self.inner.lock().unwrap();
        state
            .cache
            .get(session_key)
            .and_then(|map| map.get(tab).copied())
            .or_else(|| (state.get_snapshot)(session_key).and_then(|map| map.get(tab).copied()))
    }

    pub fn set_scroll(&self, session_key: &str, tab: &str, pos: SessionScroll) {
        self.seed(session_key);
        let mut state = self.inner.lock().unwrap();
        if let Some(prev) = state.cache.get(session_key).and_then(|m| m.get(tab))
            && prev.x == pos.x
            && prev.y == pos.y
        {
            return;
        }

        state
            .cache
            .entry(session_key.to_string())
            .or_default()
            .insert(tab.to_string(), pos);
        state.dirty.insert(session_key.to_string());

        if let Some(prev_timer) = state.timers.remove(session_key) {
            prev_timer.abort();
        }
        let wait_ms = state.wait_ms;
        let inner_ref = Arc::clone(&self.inner);
        let key_owned = session_key.to_string();
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            let handle = rt.spawn(async move {
                sleep(Duration::from_millis(wait_ms)).await;
                let payload = {
                    let mut guard = inner_ref.lock().unwrap();
                    guard.timers.remove(&key_owned);
                    if !guard.dirty.remove(&key_owned) {
                        return;
                    }
                    clone_map(guard.cache.get(&key_owned))
                };
                let guard = inner_ref.lock().unwrap();
                (guard.on_flush)(&key_owned, payload);
            });
            state.timers.insert(session_key.to_string(), handle);
        }
    }

    pub fn flush(&self, session_key: &str) {
        flush_locked(&self.inner, session_key);
    }

    pub fn flush_all(&self) {
        let keys: Vec<String> = {
            let state = self.inner.lock().unwrap();
            state.dirty.iter().cloned().collect()
        };
        for key in keys {
            self.flush(&key);
        }
    }

    pub fn drop_keys(&self, keys: &[String]) {
        if keys.is_empty() {
            return;
        }
        let mut state = self.inner.lock().unwrap();
        for key in keys {
            if let Some(timer) = state.timers.remove(key) {
                timer.abort();
            }
            state.dirty.remove(key);
            state.cache.remove(key);
        }
    }

    pub fn dispose(&self) {
        let keys: Vec<String> = {
            let state = self.inner.lock().unwrap();
            state.timers.keys().cloned().collect()
        };
        self.drop_keys(&keys);
    }
}

pub fn create_scroll_persistence(opts: ScrollPersistenceOptions) -> ScrollPersistence {
    ScrollPersistence {
        inner: Arc::new(Mutex::new(ScrollInner {
            wait_ms: opts.debounce_ms.unwrap_or(200),
            get_snapshot: opts.get_snapshot,
            on_flush: opts.on_flush,
            cache: HashMap::new(),
            dirty: HashSet::new(),
            timers: HashMap::new(),
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn debounces_persisted_scroll_writes() {
        let snapshot: Arc<Mutex<HashMap<String, ScrollMap>>> = Arc::new(Mutex::new(HashMap::from([
            (
                "session".to_string(),
                BTreeMap::from([("review".to_string(), SessionScroll { x: 0.0, y: 0.0 })]),
            ),
        ])));
        let writes: Arc<Mutex<Vec<ScrollMap>>> = Arc::new(Mutex::new(Vec::new()));

        let snap_read = Arc::clone(&snapshot);
        let snap_write = Arc::clone(&snapshot);
        let writes_cb = Arc::clone(&writes);

        let scroll = create_scroll_persistence(ScrollPersistenceOptions {
            debounce_ms: Some(50),
            get_snapshot: Box::new(move |key| snap_read.lock().unwrap().get(key).cloned()),
            on_flush: Box::new(move |key, next| {
                snap_write.lock().unwrap().insert(key.to_string(), next.clone());
                writes_cb.lock().unwrap().push(next);
            }),
        });

        for i in 1..=30 {
            scroll.set_scroll("session", "review", SessionScroll { x: 0.0, y: i as f64 });
        }

        sleep(Duration::from_millis(15)).await;
        assert_eq!(writes.lock().unwrap().len(), 0);

        sleep(Duration::from_millis(70)).await;
        assert_eq!(writes.lock().unwrap().len(), 1);
        assert_eq!(
            writes.lock().unwrap()[0].get("review"),
            Some(&SessionScroll { x: 0.0, y: 30.0 })
        );

        scroll.set_scroll("session", "review", SessionScroll { x: 0.0, y: 30.0 });
        sleep(Duration::from_millis(70)).await;
        assert_eq!(writes.lock().unwrap().len(), 1);

        scroll.dispose();
    }

    #[test]
    fn reseeds_empty_cache_after_persisted_snapshot_loads() {
        let snapshot: Arc<Mutex<HashMap<String, ScrollMap>>> = Arc::new(Mutex::new(HashMap::from([
            ("session".to_string(), BTreeMap::new()),
        ])));
        let snap_read = Arc::clone(&snapshot);

        let scroll = create_scroll_persistence(ScrollPersistenceOptions {
            debounce_ms: None,
            get_snapshot: Box::new(move |key| snap_read.lock().unwrap().get(key).cloned()),
            on_flush: Box::new(|_, _| {}),
        });

        assert_eq!(scroll.scroll("session", "review"), None);

        snapshot.lock().unwrap().insert(
            "session".to_string(),
            BTreeMap::from([("review".to_string(), SessionScroll { x: 12.0, y: 34.0 })]),
        );

        assert_eq!(
            scroll.scroll("session", "review"),
            Some(SessionScroll { x: 12.0, y: 34.0 })
        );
        scroll.dispose();
    }
}
