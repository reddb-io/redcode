//! 1:1 port of `packages/session-ui/src/pierre/virtualizer.ts`.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VirtualFileMetrics {
    pub line_height: u32,
    pub hunk_separator_height: u32,
    pub spacing: u32,
}

pub const VIRTUAL_METRICS: VirtualFileMetrics = VirtualFileMetrics {
    line_height: 20,
    hunk_separator_height: 24,
    spacing: 0,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VirtualizerInstance {
    pub root_key: String,
    pub content_key: Option<String>,
    pub cleaned_up: bool,
}

struct CacheEntry {
    virtualizer: Arc<Mutex<VirtualizerInstance>>,
    refs: usize,
}

static CACHE: LazyLock<Mutex<HashMap<String, CacheEntry>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub struct VirtualizerLease {
    key: String,
    pub virtualizer: Arc<Mutex<VirtualizerInstance>>,
    done: bool,
}

impl VirtualizerLease {
    pub fn release(&mut self) {
        if self.done {
            return;
        }
        self.done = true;
        let mut cache = CACHE.lock().unwrap();
        let should_remove = if let Some(entry) = cache.get_mut(&self.key) {
            entry.refs = entry.refs.saturating_sub(1);
            if entry.refs == 0 {
                entry.virtualizer.lock().unwrap().cleaned_up = true;
                true
            } else {
                false
            }
        } else {
            false
        };
        if should_remove {
            cache.remove(&self.key);
        }
    }
}

pub fn acquire_virtualizer(
    root_key: impl Into<String>,
    content_key: Option<String>,
) -> VirtualizerLease {
    let key = root_key.into();
    let mut cache = CACHE.lock().unwrap();
    let entry = cache.entry(key.clone()).or_insert_with(|| CacheEntry {
        virtualizer: Arc::new(Mutex::new(VirtualizerInstance {
            root_key: key.clone(),
            content_key: content_key.clone(),
            cleaned_up: false,
        })),
        refs: 0,
    });
    entry.refs += 1;
    VirtualizerLease {
        key,
        virtualizer: entry.virtualizer.clone(),
        done: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_and_refcounts_virtualizer_until_last_release() {
        let mut a = acquire_virtualizer("review-1", Some("container".into()));
        let mut b = acquire_virtualizer("review-1", Some("container".into()));
        assert!(Arc::ptr_eq(&a.virtualizer, &b.virtualizer));
        a.release();
        assert!(!b.virtualizer.lock().unwrap().cleaned_up);
        b.release();
        assert!(b.virtualizer.lock().unwrap().cleaned_up);
    }
}
