//! 1:1 port of `packages/app/src/session/helpers.ts`.

use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::task::JoinHandle;

/// Delay in milliseconds after [`Sizing::touch`] before sizing transitions back to inactive.
pub const SIZING_TOUCH_TIMEOUT_MS: u64 = 120;

struct SizingInner {
    active: bool,
    generation: u64,
    timer: Option<JoinHandle<()>>,
}

/// Tracks whether a session split/panel resize gesture is currently active,
/// matching `createSizing` in `packages/app/src/session/helpers.ts`.
#[derive(Clone)]
pub struct Sizing {
    inner: Arc<Mutex<SizingInner>>,
}

impl Default for Sizing {
    fn default() -> Self {
        Self::new()
    }
}

impl Sizing {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(SizingInner {
                active: false,
                generation: 0,
                timer: None,
            })),
        }
    }

    pub fn active(&self) -> bool {
        self.inner.lock().unwrap().active
    }

    pub fn start(&self) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(handle) = inner.timer.take() {
            handle.abort();
        }
        inner.generation += 1;
        inner.active = true;
    }

    pub fn stop(&self) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(handle) = inner.timer.take() {
            handle.abort();
        }
        inner.generation += 1;
        inner.active = false;
    }

    pub fn touch(&self) {
        self.touch_with_delay(SIZING_TOUCH_TIMEOUT_MS);
    }

    /// Marks sizing active and schedules deactivation after `delay_ms` when a Tokio runtime is active.
    pub fn touch_with_delay(&self, delay_ms: u64) {
        self.start();
        let mut inner = self.inner.lock().unwrap();
        let expected_generation = inner.generation;
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let inner_ref = Arc::clone(&self.inner);
            inner.timer = Some(handle.spawn(async move {
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                let mut guard = inner_ref.lock().unwrap();
                if guard.generation == expected_generation {
                    guard.timer = None;
                    guard.active = false;
                }
            }));
        }
    }

    /// Window `pointerup` handler bound on mount in TS.
    pub fn on_pointer_up(&self) {
        self.stop();
    }

    /// Window `pointercancel` handler bound on mount in TS.
    pub fn on_pointer_cancel(&self) {
        self.stop();
    }

    /// Window `blur` handler bound on mount in TS.
    pub fn on_blur(&self) {
        self.stop();
    }

    /// Cleanup handler mirroring `onCleanup(() => { if (t !== undefined) clearTimeout(t) })`.
    pub fn dispose(&self) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(handle) = inner.timer.take() {
            handle.abort();
        }
        inner.generation += 1;
    }
}

pub fn create_sizing() -> Sizing {
    Sizing::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_inactive_and_deactivates_on_window_events() {
        let sizing = create_sizing();
        assert!(!sizing.active());

        sizing.start();
        assert!(sizing.active());
        sizing.on_pointer_up();
        assert!(!sizing.active());

        sizing.start();
        assert!(sizing.active());
        sizing.on_pointer_cancel();
        assert!(!sizing.active());

        sizing.start();
        assert!(sizing.active());
        sizing.on_blur();
        assert!(!sizing.active());
    }

    #[tokio::test]
    async fn touch_activates_then_auto_stops_and_resets_timer_on_repeat() {
        let sizing = create_sizing();
        sizing.touch_with_delay(20);
        assert!(sizing.active());

        tokio::time::sleep(Duration::from_millis(10)).await;
        // Re-touching cancels the previous timer and extends the active window.
        sizing.touch_with_delay(30);
        assert!(sizing.active());

        tokio::time::sleep(Duration::from_millis(15)).await;
        assert!(sizing.active());

        tokio::time::sleep(Duration::from_millis(30)).await;
        assert!(!sizing.active());
    }

    #[tokio::test]
    async fn start_and_dispose_cancel_pending_touch_timers() {
        let sizing = create_sizing();
        sizing.touch_with_delay(20);
        assert!(sizing.active());

        // `start()` cancels the pending timeout so sizing stays active until stopped.
        sizing.start();
        tokio::time::sleep(Duration::from_millis(35)).await;
        assert!(sizing.active());

        sizing.touch_with_delay(20);
        sizing.dispose();
        tokio::time::sleep(Duration::from_millis(35)).await;
        // Cleanup cancels the timer without mutating `active`.
        assert!(sizing.active());

        sizing.stop();
        assert!(!sizing.active());
    }
}
