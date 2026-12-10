//! 1:1 port of `packages/app/src/runtime/platform/web-update.ts`.

const MIN_CHECK_INTERVAL_MS: u64 = 60_000;

/// Coordinates a user-requested service worker update across controlled windows.
#[derive(Clone, Debug, Default)]
pub struct WebUpdateCoordinator {
    pub disposed: bool,
    pub controlled: bool,
    pub notified_worker: Option<String>,
    pub checking: bool,
    pub checked_at: u64,
}

impl WebUpdateCoordinator {
    pub fn new(initially_controlled: bool) -> Self {
        Self {
            disposed: false,
            controlled: initially_controlled,
            notified_worker: None,
            checking: false,
            checked_at: 0,
        }
    }

    /// Returns `true` when `controllerchange` should trigger `beforeReload` + page reload.
    pub fn on_controller_change(&mut self) -> bool {
        if !self.controlled {
            self.controlled = true;
            return false;
        }
        true
    }

    /// Returns `true` if the waiting worker has not been notified yet and should surface an update prompt.
    pub fn should_notify(&mut self, waiting_worker_id: Option<&str>, has_controller: bool) -> bool {
        let Some(worker) = waiting_worker_id else {
            return false;
        };
        if !has_controller || self.disposed {
            return false;
        }
        if self.notified_worker.as_deref() == Some(worker) {
            return false;
        }
        self.notified_worker = Some(worker.to_string());
        true
    }

    /// Returns `true` if an update check should start now (throttled to once per 60s when visible & online).
    pub fn begin_check(&mut self, visible: bool, online: bool, now_ms: u64) -> bool {
        if self.disposed || self.checking || !visible || !online {
            return false;
        }
        if now_ms.saturating_sub(self.checked_at) < MIN_CHECK_INTERVAL_MS {
            return false;
        }
        self.checked_at = now_ms;
        self.checking = true;
        true
    }

    pub fn end_check(&mut self) {
        self.checking = false;
    }

    pub fn dispose(&mut self) {
        self.disposed = true;
    }
}

pub fn start_web_update(initially_controlled: bool) -> WebUpdateCoordinator {
    WebUpdateCoordinator::new(initially_controlled)
}
