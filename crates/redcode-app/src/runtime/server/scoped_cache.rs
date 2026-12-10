//! 1:1 port of `packages/app/src/runtime/server/scoped-cache.ts`.

use std::collections::VecDeque;
use std::time::{SystemTime, UNIX_EPOCH};

pub type ClockFn = Box<dyn Fn() -> f64 + Send + Sync>;
pub type DisposeFn<T> = Box<dyn Fn(T, &str) + Send + Sync>;

pub struct ScopedCacheOptions<T> {
    pub max_entries: Option<usize>,
    pub ttl_ms: Option<f64>,
    pub dispose: Option<DisposeFn<T>>,
    pub now: Option<ClockFn>,
}

impl<T> Default for ScopedCacheOptions<T> {
    fn default() -> Self {
        Self {
            max_entries: None,
            ttl_ms: None,
            dispose: None,
            now: None,
        }
    }
}

struct Entry<T> {
    key: String,
    value: T,
    touched_at: f64,
}

fn system_now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

pub struct ScopedCache<T, F>
where
    F: FnMut(&str) -> T,
{
    create_value: F,
    /// Ordered from least-recently-used (front) to most-recently-used (back).
    store: VecDeque<Entry<T>>,
    max_entries: Option<usize>,
    ttl_ms: Option<f64>,
    dispose: Option<DisposeFn<T>>,
    now: ClockFn,
}

impl<T, F> ScopedCache<T, F>
where
    F: FnMut(&str) -> T,
{
    fn call_dispose(&self, key: &str, value: T) {
        if let Some(dispose) = &self.dispose {
            dispose(value, key);
        }
    }

    fn is_expired(&self, touched_at: f64) -> bool {
        let Some(ttl) = self.ttl_ms else {
            return false;
        };
        (self.now)() - touched_at >= ttl
    }

    fn sweep(&mut self) {
        if self.ttl_ms.is_none() {
            return;
        }
        let mut i = 0;
        while i < self.store.len() {
            if self.is_expired(self.store[i].touched_at) {
                let removed = self.store.remove(i).unwrap();
                self.call_dispose(&removed.key, removed.value);
            } else {
                i += 1;
            }
        }
    }

    fn prune(&mut self) {
        let Some(max) = self.max_entries else {
            return;
        };
        while self.store.len() > max {
            let Some(removed) = self.store.pop_front() else {
                return;
            };
            self.call_dispose(&removed.key, removed.value);
        }
    }

    pub fn get(&mut self, key: &str) -> &T {
        self.sweep();
        if let Some(pos) = self.store.iter().position(|e| e.key == key) {
            let mut entry = self.store.remove(pos).unwrap();
            if !self.is_expired(entry.touched_at) {
                entry.touched_at = (self.now)();
                self.store.push_back(entry);
                return &self.store.back().unwrap().value;
            }
            self.call_dispose(&entry.key, entry.value);
        }

        let created = Entry {
            key: key.to_string(),
            value: (self.create_value)(key),
            touched_at: (self.now)(),
        };
        self.store.push_back(created);
        self.prune();
        &self.store.back().unwrap().value
    }

    pub fn peek(&mut self, key: &str) -> Option<&T> {
        self.sweep();
        let pos = self.store.iter().position(|e| e.key == key)?;
        if self.is_expired(self.store[pos].touched_at) {
            let removed = self.store.remove(pos).unwrap();
            self.call_dispose(&removed.key, removed.value);
            return None;
        }
        Some(&self.store[pos].value)
    }

    pub fn delete(&mut self, key: &str) -> Option<T>
    where
        T: Clone,
    {
        let pos = self.store.iter().position(|e| e.key == key)?;
        let removed = self.store.remove(pos).unwrap();
        let returned = removed.value.clone();
        self.call_dispose(&removed.key, removed.value);
        Some(returned)
    }

    pub fn clear(&mut self) {
        while let Some(entry) = self.store.pop_front() {
            self.call_dispose(&entry.key, entry.value);
        }
    }
}

pub fn create_scoped_cache<T, F>(
    create_value: F,
    options: ScopedCacheOptions<T>,
) -> ScopedCache<T, F>
where
    F: FnMut(&str) -> T,
{
    ScopedCache {
        create_value,
        store: VecDeque::new(),
        max_entries: options.max_entries,
        ttl_ms: options.ttl_ms,
        dispose: options.dispose,
        now: options.now.unwrap_or_else(|| Box::new(system_now_ms)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Val {
        key: String,
        count: usize,
    }

    #[test]
    fn evicts_least_recently_used_entry_when_max_is_reached() {
        let disposed = Arc::new(Mutex::new(Vec::<String>::new()));
        let disposed_ref = disposed.clone();

        let mut cache = create_scoped_cache(
            |key| Val {
                key: key.to_string(),
                count: 1,
            },
            ScopedCacheOptions {
                max_entries: Some(2),
                dispose: Some(Box::new(move |val: Val, _| {
                    disposed_ref.lock().unwrap().push(val.key);
                })),
                ..Default::default()
            },
        );

        assert_eq!(cache.get("a").key, "a");
        assert_eq!(cache.get("b").key, "b");

        cache.get("a");
        assert_eq!(cache.get("c").key, "c");

        assert_eq!(cache.peek("a").map(|v| v.key.as_str()), Some("a"));
        assert_eq!(cache.peek("b"), None);
        assert_eq!(cache.peek("c").map(|v| v.key.as_str()), Some("c"));
        assert_eq!(*disposed.lock().unwrap(), vec!["b"]);
    }

    #[test]
    fn disposes_entries_on_delete_and_clear() {
        let disposed = Arc::new(Mutex::new(Vec::<String>::new()));
        let disposed_ref = disposed.clone();

        let mut cache = create_scoped_cache(
            |key| Val {
                key: key.to_string(),
                count: 1,
            },
            ScopedCacheOptions {
                dispose: Some(Box::new(move |val: Val, _| {
                    disposed_ref.lock().unwrap().push(val.key);
                })),
                ..Default::default()
            },
        );

        cache.get("a");
        cache.get("b");

        let removed = cache.delete("a");
        assert_eq!(removed.map(|v| v.key), Some("a".to_string()));
        assert_eq!(cache.peek("a"), None);

        cache.clear();
        assert_eq!(cache.peek("b"), None);
        assert_eq!(*disposed.lock().unwrap(), vec!["a", "b"]);
    }

    #[test]
    fn expires_stale_entries_with_ttl_and_recreates_on_get() {
        let clock = Arc::new(Mutex::new(0.0f64));
        let clock_ref = clock.clone();
        let disposed = Arc::new(Mutex::new(Vec::<String>::new()));
        let disposed_ref = disposed.clone();
        let mut count = 0usize;

        let mut cache = create_scoped_cache(
            move |key| {
                count += 1;
                Val {
                    key: key.to_string(),
                    count,
                }
            },
            ScopedCacheOptions {
                ttl_ms: Some(10.0),
                now: Some(Box::new(move || *clock_ref.lock().unwrap())),
                dispose: Some(Box::new(move |val: Val, _| {
                    disposed_ref
                        .lock()
                        .unwrap()
                        .push(format!("{}:{}", val.key, val.count));
                })),
                ..Default::default()
            },
        );

        assert_eq!(cache.get("a").count, 1);

        *clock.lock().unwrap() = 9.0;
        assert_eq!(cache.peek("a").map(|v| v.count), Some(1));

        *clock.lock().unwrap() = 11.0;
        assert_eq!(cache.peek("a"), None);
        assert_eq!(*disposed.lock().unwrap(), vec!["a:1"]);

        assert_eq!(cache.get("a").count, 2);
        assert_eq!(*disposed.lock().unwrap(), vec!["a:1"]);
    }
}
