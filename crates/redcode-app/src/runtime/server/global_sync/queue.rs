//! 1:1 port of `packages/app/src/runtime/server/global-sync/queue.ts`.

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use tokio::task::JoinHandle;

pub type BoxFuture = Pin<Box<dyn Future<Output = ()> + Send>>;
pub type KeyFn = Arc<dyn Fn(&str) -> String + Send + Sync>;

pub struct QueueInput {
    pub paused: Arc<dyn Fn() -> bool + Send + Sync>,
    pub bootstrap: Arc<dyn Fn() -> BoxFuture + Send + Sync>,
    pub bootstrap_instance: Arc<dyn Fn(String) -> BoxFuture + Send + Sync>,
    pub key: Option<KeyFn>,
}

struct QueueInner {
    /// Insertion-ordered unique map of `(normalized_key, original_directory)`.
    queued: VecDeque<(String, String)>,
    root: bool,
    running: bool,
    scheduled: Option<JoinHandle<()>>,
    disposed: bool,
}

#[derive(Clone)]
pub struct RefreshQueue {
    inner: Arc<Mutex<QueueInner>>,
    paused: Arc<dyn Fn() -> bool + Send + Sync>,
    bootstrap: Arc<dyn Fn() -> BoxFuture + Send + Sync>,
    bootstrap_instance: Arc<dyn Fn(String) -> BoxFuture + Send + Sync>,
    key: Arc<dyn Fn(&str) -> String + Send + Sync>,
}

impl RefreshQueue {
    fn key_for(&self, directory: &str) -> String {
        (self.key)(directory)
    }

    fn take(&self, count: usize) -> Vec<String> {
        let mut inner = self.inner.lock().unwrap();
        let mut items = Vec::with_capacity(count.min(inner.queued.len()));
        while items.len() < count {
            let Some((_, directory)) = inner.queued.pop_front() else {
                break;
            };
            items.push(directory);
        }
        items
    }

    fn schedule(&self) {
        let mut inner = self.inner.lock().unwrap();
        if inner.disposed || inner.scheduled.is_some() {
            return;
        }
        let queue = self.clone();
        inner.scheduled = Some(tokio::spawn(async move {
            tokio::task::yield_now().await;
            {
                let mut guard = queue.inner.lock().unwrap();
                guard.scheduled = None;
                if guard.disposed {
                    return;
                }
            }
            queue.drain().await;
        }));
    }

    async fn drain(&self) {
        {
            let mut inner = self.inner.lock().unwrap();
            if inner.running || inner.disposed {
                return;
            }
            inner.running = true;
        }

        loop {
            if (self.paused)() || self.inner.lock().unwrap().disposed {
                break;
            }

            let do_root = {
                let mut inner = self.inner.lock().unwrap();
                if inner.root {
                    inner.root = false;
                    true
                } else {
                    false
                }
            };

            if do_root {
                (self.bootstrap)().await;
                tokio::task::yield_now().await;
                continue;
            }

            let dirs = self.take(2);
            if dirs.is_empty() {
                break;
            }
            let handles: Vec<_> = dirs
                .into_iter()
                .map(|dir| tokio::spawn((self.bootstrap_instance)(dir)))
                .collect();
            for handle in handles {
                let _ = handle.await;
            }
            tokio::task::yield_now().await;
        }

        let should_reschedule = {
            let mut inner = self.inner.lock().unwrap();
            inner.running = false;
            !inner.disposed && !(self.paused)() && (inner.root || !inner.queued.is_empty())
        };
        if should_reschedule {
            self.schedule();
        }
    }

    pub fn push(&self, directory: impl Into<String>) {
        let directory = directory.into();
        if directory.is_empty() {
            return;
        }
        let normalized = self.key_for(&directory);
        {
            let mut inner = self.inner.lock().unwrap();
            if let Some(entry) = inner.queued.iter_mut().find(|(k, _)| k == &normalized) {
                entry.1 = directory;
            } else {
                inner.queued.push_back((normalized, directory));
            }
        }
        if (self.paused)() {
            return;
        }
        self.schedule();
    }

    pub fn refresh(&self) {
        {
            let mut inner = self.inner.lock().unwrap();
            inner.root = true;
        }
        if (self.paused)() {
            return;
        }
        self.schedule();
    }

    pub fn clear(&self, directory: &str) {
        let normalized = self.key_for(directory);
        let mut inner = self.inner.lock().unwrap();
        inner.queued.retain(|(k, _)| k != &normalized);
    }

    pub fn dispose(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.disposed = true;
        if let Some(handle) = inner.scheduled.take() {
            handle.abort();
        }
    }
}

pub fn create_refresh_queue(input: QueueInput) -> RefreshQueue {
    RefreshQueue {
        inner: Arc::new(Mutex::new(QueueInner {
            queued: VecDeque::new(),
            root: false,
            running: false,
            scheduled: None,
            disposed: false,
        })),
        paused: input.paused,
        bootstrap: input.bootstrap,
        bootstrap_instance: input.bootstrap_instance,
        key: input
            .key
            .unwrap_or_else(|| Arc::new(|dir: &str| dir.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::global_sync::utils::directory_key;
    use std::time::Duration;

    async fn tick() {
        tokio::time::sleep(Duration::from_millis(15)).await;
    }

    #[tokio::test]
    async fn clears_queued_directories_by_normalized_key() {
        let calls = Arc::new(Mutex::new(Vec::<String>::new()));
        let calls_ref = calls.clone();

        let queue = create_refresh_queue(QueueInput {
            paused: Arc::new(|| false),
            key: Some(Arc::new(directory_key)),
            bootstrap: Arc::new(|| Box::pin(async {})),
            bootstrap_instance: Arc::new(move |directory| {
                let calls_ref = calls_ref.clone();
                Box::pin(async move {
                    calls_ref.lock().unwrap().push(directory);
                })
            }),
        });

        queue.push(r"C:\tmp\demo");
        queue.clear("C:/tmp/demo");

        tick().await;

        assert!(calls.lock().unwrap().is_empty());
        queue.dispose();
    }

    #[tokio::test]
    async fn passes_the_original_directory_to_bootstrap_instance() {
        let calls = Arc::new(Mutex::new(Vec::<String>::new()));
        let calls_ref = calls.clone();

        let queue = create_refresh_queue(QueueInput {
            paused: Arc::new(|| false),
            key: Some(Arc::new(directory_key)),
            bootstrap: Arc::new(|| Box::pin(async {})),
            bootstrap_instance: Arc::new(move |directory| {
                let calls_ref = calls_ref.clone();
                Box::pin(async move {
                    calls_ref.lock().unwrap().push(directory);
                })
            }),
        });

        queue.push(r"C:\tmp\demo");

        tick().await;

        assert_eq!(*calls.lock().unwrap(), vec![r"C:\tmp\demo".to_string()]);
        queue.dispose();
    }
}
