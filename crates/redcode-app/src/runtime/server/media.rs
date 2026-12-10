//! 1:1 port of `packages/app/src/runtime/server/media.ts`.

use crate::session::requests::websearch::AbortSignal;
use regex::Regex;
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, LazyLock, Mutex};
use tokio::sync::broadcast;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

static MEDIA_REF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^media:([0-9a-f]{64})$").unwrap());

pub const MEDIA_CACHE_MAX_ENTRIES: usize = 128;
pub const MEDIA_CACHE_MAX_BYTES: usize = 128 * 1024 * 1024;

pub fn media_hash_from_uri(uri: Option<&str>) -> Option<String> {
    let uri = uri?;
    MEDIA_REF
        .captures(uri)
        .and_then(|caps| caps.get(1))
        .map(|m| m.as_str().to_string())
}

pub trait MediaFetcher: Send + Sync {
    fn get_media(&self, hash: &str) -> BoxFuture<Result<Vec<u8>, String>>;
}

pub trait ObjectUrlStore: Send + Sync {
    fn create_object_url(&self, bytes: &[u8], mime: &str) -> String;
    fn revoke_object_url(&self, url: &str);
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MediaCacheOptions {
    pub max_entries: Option<usize>,
    pub max_bytes: Option<usize>,
}

struct Entry {
    hash: String,
    url: String,
    bytes: usize,
}

struct Inner {
    urls: VecDeque<Entry>,
    inflight: HashMap<String, broadcast::Sender<Result<Option<String>, String>>>,
    retained_bytes: usize,
    disposed: bool,
}

impl Inner {
    fn touch(&mut self, hash: &str) -> Option<String> {
        let pos = self.urls.iter().position(|e| e.hash == hash)?;
        let entry = self.urls.remove(pos).unwrap();
        let url = entry.url.clone();
        self.urls.push_back(entry);
        Some(url)
    }

    fn trim(&mut self, keep: &str, max_entries: usize, max_bytes: usize, store: &dyn ObjectUrlStore) {
        while self.urls.len() > max_entries || self.retained_bytes > max_bytes {
            let Some(oldest) = self.urls.front() else {
                return;
            };
            if oldest.hash == keep && self.urls.len() == 1 {
                return;
            }
            let removed = self.urls.pop_front().unwrap();
            self.retained_bytes = self.retained_bytes.saturating_sub(removed.bytes);
            store.revoke_object_url(&removed.url);
        }
    }
}

/// Keeps a byte-bounded LRU of object URLs for one server connection.
#[derive(Clone)]
pub struct MediaCache {
    fetcher: Arc<dyn MediaFetcher>,
    url_store: Arc<dyn ObjectUrlStore>,
    max_entries: usize,
    max_bytes: usize,
    inner: Arc<Mutex<Inner>>,
}

impl MediaCache {
    pub fn peek(&self, uri: &str) -> Option<String> {
        let hash = media_hash_from_uri(Some(uri))?;
        let mut inner = self.inner.lock().unwrap();
        if inner.disposed {
            return None;
        }
        inner.touch(&hash)
    }

    pub async fn load(
        &self,
        uri: &str,
        mime: Option<&str>,
        signal: Option<AbortSignal>,
    ) -> Result<Option<String>, String> {
        let Some(hash) = media_hash_from_uri(Some(uri)) else {
            let aborted = signal.as_ref().is_some_and(AbortSignal::is_aborted);
            if self.inner.lock().unwrap().disposed || aborted {
                return Ok(None);
            }
            return Ok(Some(uri.to_string()));
        };

        if signal.as_ref().is_some_and(AbortSignal::is_aborted) {
            return Ok(None);
        }

        let mut rx = {
            let mut inner = self.inner.lock().unwrap();
            if inner.disposed {
                return Ok(None);
            }
            if let Some(cached) = inner.touch(&hash) {
                return Ok(Some(cached));
            }
            if let Some(tx) = inner.inflight.get(&hash) {
                tx.subscribe()
            } else {
                let (tx, rx) = broadcast::channel(1);
                inner.inflight.insert(hash.clone(), tx.clone());
                let cache = self.clone();
                let hash_owned = hash.clone();
                let mime_owned = mime
                    .filter(|m| !m.is_empty())
                    .unwrap_or("application/octet-stream")
                    .to_string();
                tokio::spawn(async move {
                    let result = match cache.fetcher.get_media(&hash_owned).await {
                        Ok(bytes) => {
                            let mut inner = cache.inner.lock().unwrap();
                            if inner.disposed {
                                Ok(None)
                            } else if let Some(cached) = inner.touch(&hash_owned) {
                                Ok(Some(cached))
                            } else {
                                let len = bytes.len();
                                let url = cache.url_store.create_object_url(&bytes, &mime_owned);
                                inner.urls.push_back(Entry {
                                    hash: hash_owned.clone(),
                                    url: url.clone(),
                                    bytes: len,
                                });
                                inner.retained_bytes += len;
                                inner.trim(
                                    &hash_owned,
                                    cache.max_entries,
                                    cache.max_bytes,
                                    cache.url_store.as_ref(),
                                );
                                Ok(Some(url))
                            }
                        }
                        Err(e) => Err(e),
                    };
                    cache.inner.lock().unwrap().inflight.remove(&hash_owned);
                    let _ = tx.send(result);
                });
                rx
            }
        };

        if let Some(signal) = signal {
            tokio::select! {
                biased;
                () = signal.cancelled() => Ok(None),
                res = rx.recv() => match res {
                    Ok(Ok(url)) => Ok(if signal.is_aborted() { None } else { url }),
                    Ok(Err(e)) => if signal.is_aborted() { Ok(None) } else { Err(e) },
                    Err(_) => Ok(None),
                }
            }
        } else {
            match rx.recv().await {
                Ok(res) => res,
                Err(_) => Ok(None),
            }
        }
    }

    pub fn dispose(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.disposed = true;
        inner.inflight.clear();
        while let Some(entry) = inner.urls.pop_front() {
            self.url_store.revoke_object_url(&entry.url);
        }
        inner.retained_bytes = 0;
    }
}

pub fn create_media_cache(
    fetcher: Arc<dyn MediaFetcher>,
    url_store: Arc<dyn ObjectUrlStore>,
    options: MediaCacheOptions,
) -> MediaCache {
    MediaCache {
        fetcher,
        url_store,
        max_entries: options.max_entries.unwrap_or(MEDIA_CACHE_MAX_ENTRIES).max(1),
        max_bytes: options.max_bytes.unwrap_or(MEDIA_CACHE_MAX_BYTES).max(1),
        inner: Arc::new(Mutex::new(Inner {
            urls: VecDeque::new(),
            inflight: HashMap::new(),
            retained_bytes: 0,
            disposed: false,
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct MockFetcher {
        reads: Arc<AtomicUsize>,
        bytes: Vec<u8>,
    }

    impl MediaFetcher for MockFetcher {
        fn get_media(&self, _hash: &str) -> BoxFuture<Result<Vec<u8>, String>> {
            let reads = self.reads.clone();
            let bytes = self.bytes.clone();
            Box::pin(async move {
                reads.fetch_add(1, Ordering::SeqCst);
                tokio::task::yield_now().await;
                Ok(bytes)
            })
        }
    }

    struct MockUrlStore {
        created: AtomicUsize,
        fixed: Option<String>,
        revoked: Arc<Mutex<Vec<String>>>,
    }

    impl ObjectUrlStore for MockUrlStore {
        fn create_object_url(&self, _bytes: &[u8], _mime: &str) -> String {
            if let Some(ref fixed) = self.fixed {
                return fixed.clone();
            }
            let n = self.created.fetch_add(1, Ordering::SeqCst) + 1;
            format!("blob:media-{n}")
        }

        fn revoke_object_url(&self, url: &str) {
            self.revoked.lock().unwrap().push(url.to_string());
        }
    }

    #[test]
    fn recognizes_only_canonical_content_references() {
        let hash = "a".repeat(64);
        assert_eq!(
            media_hash_from_uri(Some(&format!("media:{hash}"))),
            Some(hash.clone())
        );
        assert_eq!(
            media_hash_from_uri(Some(&format!("media:{}", hash.to_uppercase()))),
            None
        );
        assert_eq!(media_hash_from_uri(Some("https://example.test/file")), None);
    }

    #[tokio::test]
    async fn deduplicates_concurrent_reads_and_revokes_its_object_url() {
        let hash = "a".repeat(64);
        let uri = format!("media:{hash}");
        let reads = Arc::new(AtomicUsize::new(0));
        let revoked = Arc::new(Mutex::new(Vec::new()));
        let live = create_media_cache(
            Arc::new(MockFetcher {
                reads: reads.clone(),
                bytes: vec![1, 2, 3],
            }),
            Arc::new(MockUrlStore {
                created: AtomicUsize::new(0),
                fixed: Some("blob:test-media".into()),
                revoked: revoked.clone(),
            }),
            MediaCacheOptions::default(),
        );

        let (first, second) = tokio::join!(
            live.load(&uri, Some("image/png"), None),
            live.load(&uri, Some("image/png"), None),
        );
        let first = first.unwrap();
        let second = second.unwrap();
        assert_eq!(first.as_deref(), Some("blob:test-media"));
        assert_eq!(second, first);
        assert_eq!(reads.load(Ordering::SeqCst), 1);
        assert_eq!(live.peek(&uri), first);
        live.dispose();
        assert_eq!(*revoked.lock().unwrap(), vec!["blob:test-media"]);
    }

    #[tokio::test]
    async fn bounds_decoded_media_by_lru_entries_and_bytes() {
        let reads = Arc::new(AtomicUsize::new(0));
        let revoked = Arc::new(Mutex::new(Vec::new()));
        let live = create_media_cache(
            Arc::new(MockFetcher {
                reads,
                bytes: vec![1, 2, 3],
            }),
            Arc::new(MockUrlStore {
                created: AtomicUsize::new(0),
                fixed: None,
                revoked: revoked.clone(),
            }),
            MediaCacheOptions {
                max_entries: Some(2),
                max_bytes: Some(6),
            },
        );

        let first = format!("media:{}", "1".repeat(64));
        let second = format!("media:{}", "2".repeat(64));
        let third = format!("media:{}", "3".repeat(64));

        live.load(&first, None, None).await.unwrap();
        live.load(&second, None, None).await.unwrap();
        assert_eq!(live.peek(&first).as_deref(), Some("blob:media-1"));
        live.load(&third, None, None).await.unwrap();
        assert_eq!(live.peek(&first).as_deref(), Some("blob:media-1"));
        assert_eq!(live.peek(&second), None);
        assert_eq!(live.peek(&third).as_deref(), Some("blob:media-3"));
        assert_eq!(*revoked.lock().unwrap(), vec!["blob:media-2"]);
        live.dispose();
        assert_eq!(
            *revoked.lock().unwrap(),
            vec!["blob:media-2", "blob:media-1", "blob:media-3"]
        );
    }
}
