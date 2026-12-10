//! 1:1 port of `packages/app/src/workspaces/files/content-cache.ts`.

use crate::runtime::server::types::FileContent;
use std::collections::{HashSet, VecDeque};
use std::sync::{Mutex, OnceLock};

const MAX_FILE_CONTENT_ENTRIES: usize = 40;
const MAX_FILE_CONTENT_BYTES: usize = 20 * 1024 * 1024;

#[derive(Default)]
struct ContentLru {
    entries: VecDeque<(String, usize)>,
    total: usize,
}

impl ContentLru {
    fn set_bytes(&mut self, path: &str, next_bytes: usize) {
        if let Some(pos) = self.entries.iter().position(|(k, _)| k == path) {
            let (_, prev) = self.entries.remove(pos).unwrap();
            self.total = self.total.saturating_sub(prev);
        }
        self.entries.push_back((path.to_string(), next_bytes));
        self.total += next_bytes;
    }

    fn touch(&mut self, path: &str, bytes: Option<usize>) {
        let existing = self
            .entries
            .iter()
            .find(|(k, _)| k == path)
            .map(|(_, b)| *b);
        if existing.is_none() && bytes.is_none() {
            return;
        }
        self.set_bytes(path, bytes.or(existing).unwrap_or(0));
    }

    fn remove(&mut self, path: &str) {
        if let Some(pos) = self.entries.iter().position(|(k, _)| k == path) {
            let (_, prev) = self.entries.remove(pos).unwrap();
            self.total = self.total.saturating_sub(prev);
        }
    }

    fn reset(&mut self) {
        self.entries.clear();
        self.total = 0;
    }

    fn has(&self, path: &str) -> bool {
        self.entries.iter().any(|(k, _)| k == path)
    }
}

fn global_lru() -> &'static Mutex<ContentLru> {
    static LRU: OnceLock<Mutex<ContentLru>> = OnceLock::new();
    LRU.get_or_init(|| Mutex::new(ContentLru::default()))
}

pub fn approx_bytes(content: &FileContent) -> usize {
    let patch_bytes: usize = content
        .patch
        .as_ref()
        .map(|patch| {
            patch
                .hunks
                .iter()
                .map(|hunk| {
                    hunk.lines
                        .iter()
                        .map(|line| line.encode_utf16().count())
                        .sum::<usize>()
                })
                .sum()
        })
        .unwrap_or(0);

    // V8 keeps an ASCII string such as base64 at one byte per character; other text may take two.
    let content_len = content.content.encode_utf16().count();
    let body = content_len * if content.encoding.as_deref() == Some("base64") { 1 } else { 2 };
    let diff_len = content
        .diff
        .as_deref()
        .map(|d| d.encode_utf16().count())
        .unwrap_or(0);

    body + (diff_len + patch_bytes) * 2
}

pub fn evict_content_lru(keep: Option<&HashSet<String>>, mut evict: impl FnMut(&str)) {
    let evicted_paths = {
        let mut lru = global_lru().lock().unwrap();
        let mut evicted = Vec::new();
        let keep_len = keep.map_or(0, HashSet::len);

        while lru.entries.len() > MAX_FILE_CONTENT_ENTRIES || lru.total > MAX_FILE_CONTENT_BYTES {
            let Some((path, _)) = lru.entries.front().cloned() else {
                break;
            };

            if keep.is_some_and(|set| set.contains(&path)) {
                lru.touch(&path, None);
                if lru.entries.len() <= keep_len {
                    break;
                }
                continue;
            }

            lru.remove(&path);
            evicted.push(path);
        }
        evicted
    };

    for path in evicted_paths {
        evict(&path);
    }
}

pub fn reset_file_content_lru() {
    global_lru().lock().unwrap().reset();
}

pub fn remove_file_content_bytes(path: &str) {
    global_lru().lock().unwrap().remove(path);
}

pub fn touch_file_content(path: &str, bytes: Option<usize>) {
    global_lru().lock().unwrap().touch(path, bytes);
}

pub fn has_file_content(path: &str) -> bool {
    global_lru().lock().unwrap().has(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHUNK: usize = 8 * 1024 * 1024;

    fn test_lock() -> &'static Mutex<()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
    }

    fn evict(keep: Option<&HashSet<String>>) -> Vec<String> {
        let mut evicted = Vec::new();
        evict_content_lru(keep, |path| evicted.push(path.to_string()));
        evicted
    }

    #[test]
    fn evicts_by_entry_cap_using_lru_order() {
        let _guard = test_lock().lock().unwrap();
        reset_file_content_lru();

        for n in 0..41 {
            touch_file_content(&format!("f-{n}"), Some(1));
        }

        assert_eq!(evict(None), vec!["f-0"]);
        assert!(evict(None).is_empty());

        reset_file_content_lru();
    }

    #[test]
    fn evicts_by_byte_cap_while_preserving_protected_entries() {
        let _guard = test_lock().lock().unwrap();
        reset_file_content_lru();

        touch_file_content("a", Some(CHUNK));
        touch_file_content("b", Some(CHUNK));
        touch_file_content("c", Some(CHUNK));

        let keep: HashSet<String> = ["a".to_string()].into_iter().collect();
        assert_eq!(evict(Some(&keep)), vec!["b"]);
        assert!(evict(Some(&keep)).is_empty());

        reset_file_content_lru();
    }

    #[test]
    fn accounts_for_overwrites_byte_preserving_touches_removals_and_resets() {
        let _guard = test_lock().lock().unwrap();
        reset_file_content_lru();

        touch_file_content("a", Some(CHUNK));
        touch_file_content("b", Some(CHUNK));
        touch_file_content("a", Some(1));
        touch_file_content("c", Some(CHUNK));
        assert!(evict(None).is_empty());

        touch_file_content("b", None);
        touch_file_content("d", Some(CHUNK));
        assert_eq!(evict(None), vec!["a", "c"]);

        remove_file_content_bytes("b");
        touch_file_content("e", Some(CHUNK));
        assert!(evict(None).is_empty());

        reset_file_content_lru();
        touch_file_content("f", Some(CHUNK));
        touch_file_content("g", Some(CHUNK));
        assert!(evict(None).is_empty());

        reset_file_content_lru();
    }
}
