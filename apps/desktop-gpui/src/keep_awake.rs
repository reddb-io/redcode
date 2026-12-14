//! Native OS Keep-Awake guard while coding agents or external harnesses are running.
//!
//! Uses Windows `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)` with zero
//! external crate dependencies, and releases cleanly when idle or dropped.

#[derive(Debug, Default)]
pub struct KeepAwakeGuard {
    active: bool,
}

#[cfg(target_os = "windows")]
mod imp {
    const ES_CONTINUOUS: u32 = 0x8000_0000;
    const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetThreadExecutionState(es_flags: u32) -> u32;
    }

    pub fn apply(active: bool) {
        let flags = if active {
            ES_CONTINUOUS | ES_SYSTEM_REQUIRED
        } else {
            ES_CONTINUOUS
        };
        // SAFETY: `SetThreadExecutionState` is a standard kernel32 FFI call with plain u32 bitflags.
        unsafe {
            let _ = SetThreadExecutionState(flags);
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    pub fn apply(_active: bool) {}
}

// Windows holds execution state per thread. All GPUI windows share the UI thread.
thread_local! {
    static ACTIVE_WINDOWS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl KeepAwakeGuard {
    pub fn new() -> Self {
        Self { active: false }
    }

    /// Transitions the OS keep-awake state only when it actually changes.
    pub fn set_active(&mut self, active: bool) {
        if self.active == active {
            return;
        }
        self.active = active;
        ACTIVE_WINDOWS.with(|count| {
            let before = count.get();
            let after = if active {
                before + 1
            } else {
                before.saturating_sub(1)
            };
            count.set(after);
            if (before == 0) != (after == 0) {
                imp::apply(after > 0);
            }
        });
    }

    #[cfg(test)]
    pub fn is_active(&self) -> bool {
        self.active
    }
}

impl Drop for KeepAwakeGuard {
    fn drop(&mut self) {
        self.set_active(false);
    }
}

#[cfg(test)]
mod tests {
    use super::KeepAwakeGuard;

    #[test]
    fn dismissing_a_window_keeps_other_jobs_awake() {
        let mut one = KeepAwakeGuard::new();
        let mut two = KeepAwakeGuard::new();
        one.set_active(true);
        two.set_active(true);
        drop(one);
        assert_eq!(super::ACTIVE_WINDOWS.get(), 1);
        two.set_active(false);
        assert_eq!(super::ACTIVE_WINDOWS.get(), 0);
    }

    #[test]
    fn toggles_idempotently_and_resets_on_idle() {
        let mut guard = KeepAwakeGuard::new();
        assert!(!guard.is_active());
        guard.set_active(true);
        assert!(guard.is_active());
        guard.set_active(true);
        assert!(guard.is_active());
        guard.set_active(false);
        assert!(!guard.is_active());
    }
}
