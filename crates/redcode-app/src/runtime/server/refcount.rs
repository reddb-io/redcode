//! 1:1 port of `packages/app/src/runtime/server/refcount.ts`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

type CreateFn<T> = Box<dyn Fn(&str) -> T + Send + Sync>;
pub type RemoveFn = Box<dyn Fn(&str) + Send + Sync>;
pub type IdentityFn = Box<dyn Fn(&str) -> String + Send + Sync>;

struct Inner<T> {
    items: HashMap<String, T>,
    ref_counts: HashMap<String, usize>,
    create: CreateFn<T>,
    remove: Option<RemoveFn>,
    identity: IdentityFn,
}

/// Reference-counted map keyed by normalized identity, matching `createRefCountMap`.
pub struct RefCountMap<T> {
    inner: Arc<Mutex<Inner<T>>>,
}

impl<T> Clone for RefCountMap<T> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

/// Owned reference lease; dropping it decrements the refcount and evicts when it hits 0.
pub struct RefCountLease<T> {
    id: String,
    inner: Arc<Mutex<Inner<T>>>,
    disposed: bool,
}

impl<T> RefCountLease<T> {
    pub fn dispose(mut self) {
        self.release();
    }

    fn release(&mut self) {
        if self.disposed {
            return;
        }
        self.disposed = true;
        let mut inner = self.inner.lock().unwrap();
        let next = inner
            .ref_counts
            .get(&self.id)
            .copied()
            .unwrap_or(0)
            .saturating_sub(1);
        if next == 0 {
            if let Some(ref remove) = inner.remove {
                remove(&self.id);
            }
            inner.items.remove(&self.id);
            inner.ref_counts.remove(&self.id);
        } else {
            inner.ref_counts.insert(self.id.clone(), next);
        }
    }
}

impl<T> Drop for RefCountLease<T> {
    fn drop(&mut self) {
        self.release();
    }
}

impl<T: Clone> RefCountMap<T> {
    pub fn acquire(&self, key: &str) -> (T, RefCountLease<T>) {
        let mut inner = self.inner.lock().unwrap();
        let id = (inner.identity)(key);
        let value = if let Some(cached) = inner.items.get(&id).cloned() {
            let count = inner.ref_counts.get(&id).copied().unwrap_or(0) + 1;
            inner.ref_counts.insert(id.clone(), count);
            cached
        } else {
            let item = (inner.create)(key);
            inner.items.insert(id.clone(), item.clone());
            inner.ref_counts.insert(id.clone(), 1);
            item
        };
        let lease = RefCountLease {
            id,
            inner: Arc::clone(&self.inner),
            disposed: false,
        };
        (value, lease)
    }
}

pub fn create_ref_count_map<T>(
    create: impl Fn(&str) -> T + Send + Sync + 'static,
    remove: Option<RemoveFn>,
    identity: Option<IdentityFn>,
) -> RefCountMap<T> {
    RefCountMap {
        inner: Arc::new(Mutex::new(Inner {
            items: HashMap::new(),
            ref_counts: HashMap::new(),
            create: Box::new(create),
            remove,
            identity: identity.unwrap_or_else(|| Box::new(|key: &str| key.to_string())),
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn normalize_path_key(input: &str) -> String {
        let slashed = input.replace('\\', "/");
        if slashed.len() > 1 {
            slashed.trim_end_matches('/').to_string()
        } else {
            slashed
        }
    }

    #[test]
    fn keeps_an_item_until_its_last_owner_is_disposed() {
        let cases: [(&[&str], Option<IdentityFn>, &str); 2] = [
            (&["/project", "/project"], None, "/project"),
            (
                &["C:\\repo", "C:/repo/"],
                Some(Box::new(normalize_path_key)),
                "C:/repo",
            ),
        ];

        for (keys, normalize, expected_removed) in cases {
            let calls = Arc::new(Mutex::new(Vec::<String>::new()));
            let calls_clone = Arc::clone(&calls);
            let map = create_ref_count_map(
                |key| key.to_string(),
                Some(Box::new(move |key: &str| {
                    calls_clone.lock().unwrap().push(key.to_string());
                })),
                normalize,
            );

            let (_v1, first) = map.acquire(keys[0]);
            let (_v2, second) = map.acquire(keys[1]);

            first.dispose();
            assert!(calls.lock().unwrap().is_empty());
            second.dispose();
            assert_eq!(*calls.lock().unwrap(), vec![expected_removed.to_string()]);
        }
    }
}
