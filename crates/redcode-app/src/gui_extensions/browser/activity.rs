//! 1:1 port of `packages/gui-extensions/src/browser/activity.ts`.

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

type ThrottleCallback = Arc<dyn Fn(bool) + Send + Sync>;

struct ActivityState {
    leases: usize,
    disposed: bool,
}

struct ActivityInner {
    state: Mutex<ActivityState>,
    set_throttled: ThrottleCallback,
}

/// Handle representing one active lease on a [`BrowserActivity`].
/// Releasing is idempotent; calling [`ActivityLease::release`] more than once is a no-op.
#[derive(Clone)]
pub struct ActivityLease {
    inner: Option<Arc<ActivityInner>>,
    released: Arc<AtomicBool>,
}

impl ActivityLease {
    fn noop() -> Self {
        Self {
            inner: None,
            released: Arc::new(AtomicBool::new(true)),
        }
    }

    pub fn release(&self) {
        let Some(inner) = &self.inner else {
            return;
        };
        if self.released.swap(true, Ordering::SeqCst) {
            return;
        }
        let should_throttle = {
            let mut state = inner.state.lock().unwrap();
            if state.disposed {
                return;
            }
            state.leases = state.leases.saturating_sub(1);
            state.leases == 0
        };
        if should_throttle {
            (inner.set_throttled)(true);
        }
    }
}

struct LeaseGuard {
    lease: ActivityLease,
}

impl Drop for LeaseGuard {
    fn drop(&mut self) {
        self.lease.release();
    }
}

/// Keeps an embedded Chromium view throttled unless an operation actively needs it.
#[derive(Clone)]
pub struct BrowserActivity {
    inner: Arc<ActivityInner>,
}

impl BrowserActivity {
    pub fn acquire(&self) -> ActivityLease {
        let should_unthrottle = {
            let mut state = self.inner.state.lock().unwrap();
            if state.disposed {
                return ActivityLease::noop();
            }
            state.leases += 1;
            state.leases == 1
        };
        if should_unthrottle {
            (self.inner.set_throttled)(false);
        }
        ActivityLease {
            inner: Some(Arc::clone(&self.inner)),
            released: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn active(&self) -> usize {
        self.inner.state.lock().unwrap().leases
    }

    pub async fn during<T, Fut>(&self, operation: impl FnOnce() -> Fut) -> T
    where
        Fut: Future<Output = T>,
    {
        let _guard = LeaseGuard {
            lease: self.acquire(),
        };
        operation().await
    }

    pub fn dispose(&self) {
        {
            let mut state = self.inner.state.lock().unwrap();
            if state.disposed {
                return;
            }
            state.disposed = true;
            state.leases = 0;
        }
        (self.inner.set_throttled)(true);
    }
}

/// Keeps an embedded Chromium view throttled unless an operation actively needs it.
pub fn create_browser_activity(
    set_throttled: impl Fn(bool) + Send + Sync + 'static,
) -> BrowserActivity {
    let callback: ThrottleCallback = Arc::new(set_throttled);
    (callback)(true);
    BrowserActivity {
        inner: Arc::new(ActivityInner {
            state: Mutex::new(ActivityState {
                leases: 0,
                disposed: false,
            }),
            set_throttled: callback,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wakes_once_for_overlapping_work_and_throttles_after_the_final_release() {
        let changes = Arc::new(Mutex::new(Vec::<bool>::new()));
        let changes_ref = Arc::clone(&changes);
        let activity = create_browser_activity(move |throttled| {
            changes_ref.lock().unwrap().push(throttled);
        });
        let first = activity.acquire();
        let second = activity.acquire();

        first.release();
        first.release();
        assert_eq!(activity.active(), 1);
        second.release();

        assert_eq!(*changes.lock().unwrap(), vec![true, false, true]);
    }

    #[tokio::test]
    async fn releases_rejected_work_and_ignores_leases_after_disposal() {
        let changes = Arc::new(Mutex::new(Vec::<bool>::new()));
        let changes_ref = Arc::clone(&changes);
        let activity = create_browser_activity(move |throttled| {
            changes_ref.lock().unwrap().push(throttled);
        });

        let result: Result<(), &str> = activity.during(|| async { Err("failed") }).await;
        assert_eq!(result.unwrap_err(), "failed");
        activity.dispose();
        activity.acquire().release();

        assert_eq!(activity.active(), 0);
        assert_eq!(*changes.lock().unwrap(), vec![true, false, true, true]);
    }
}
