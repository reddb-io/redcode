//! 1:1 port of `packages/app/src/shell/titlebar/right-slot.tsx`.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

static NEXT_REGISTRATION_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
struct SlotInner {
    mount: Option<String>,
    registrations: Vec<u64>,
}

#[derive(Clone)]
pub struct TitlebarRightRegistration {
    id: u64,
    inner: Arc<Mutex<SlotInner>>,
}

impl TitlebarRightRegistration {
    pub fn active(&self) -> bool {
        self.inner.lock().unwrap().registrations.last().copied() == Some(self.id)
    }

    pub fn register(&self) {
        self.inner.lock().unwrap().registrations.push(self.id);
    }

    pub fn unregister(&self) {
        self.inner
            .lock()
            .unwrap()
            .registrations
            .retain(|&item| item != self.id);
    }
}

#[derive(Clone, Default)]
pub struct TitlebarRightSlot {
    inner: Arc<Mutex<SlotInner>>,
}

impl TitlebarRightSlot {
    pub fn mount(&self) -> Option<String> {
        self.inner.lock().unwrap().mount.clone()
    }

    pub fn set_mount(&self, mount: impl Into<String>) {
        self.inner.lock().unwrap().mount = Some(mount.into());
    }

    pub fn create_registration(&self) -> TitlebarRightRegistration {
        let id = NEXT_REGISTRATION_ID.fetch_add(1, Ordering::Relaxed);
        TitlebarRightRegistration {
            id,
            inner: self.inner.clone(),
        }
    }
}

pub fn create_titlebar_right_slot() -> TitlebarRightSlot {
    TitlebarRightSlot::default()
}

/// Slot provider descriptor (UI rendering uses Design System `Toolbar` exclusively).
#[derive(Clone, Default)]
pub struct TitlebarRightProvider {
    pub slot: TitlebarRightSlot,
}

/// Slot mount descriptor (horizontal or vertical layout).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TitlebarRightMount {
    pub vertical: bool,
}

/// Slot portal descriptor bound to a `TitlebarRightRegistration`.
#[derive(Clone)]
pub struct TitlebarRight {
    pub registration: TitlebarRightRegistration,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_the_latest_owner_and_restores_the_previous_owner_after_overlap() {
        let slot = create_titlebar_right_slot();
        let committed = slot.create_registration();
        committed.register();
        assert!(committed.active());

        let shadow = slot.create_registration();
        shadow.register();
        assert!(!committed.active());
        assert!(shadow.active());

        shadow.unregister();
        assert!(committed.active());
        assert!(!shadow.active());

        committed.unregister();
        assert!(!committed.active());
    }
}
