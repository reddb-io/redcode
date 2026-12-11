//! 1:1 port of `packages/app/src/shell/commands/menu-dismiss.ts`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Headless close-focus event mirroring the DOM `Event` passed to `onCloseAutoFocus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CloseAutoFocusEvent {
    pub default_prevented: bool,
}

impl CloseAutoFocusEvent {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn prevent_default(&mut self) {
        self.default_prevented = true;
    }
}

pub type ContentConnectedFn = Arc<dyn Fn() -> bool + Send + Sync>;
pub type FrameCallback = Box<dyn FnOnce() + Send>;
pub type RequestAnimationFrameFn = Arc<dyn Fn(FrameCallback) + Send + Sync>;

/// Coordinates focus restoration and actions that must run after menu content unmounts.
#[derive(Clone)]
pub struct MenuDismissController {
    restore_trigger: Arc<AtomicBool>,
    content_connected: ContentConnectedFn,
    request_animation_frame: RequestAnimationFrameFn,
}

impl MenuDismissController {
    /// Allows the menu primitive to restore focus to its trigger when closing.
    pub fn allow_trigger_restore(&self) {
        self.restore_trigger.store(true, Ordering::SeqCst);
    }

    /// Keeps focus at its current or next destination instead of returning it to the trigger.
    pub fn prevent_trigger_restore(&self) {
        self.restore_trigger.store(false, Ordering::SeqCst);
    }

    /// Returns whether closing the menu currently allows restoring focus to the trigger.
    pub fn should_restore_trigger(&self) -> bool {
        self.restore_trigger.load(Ordering::SeqCst)
    }

    /// Applies the current restoration policy during the menu primitive's close-focus event.
    pub fn on_close_auto_focus(&self, event: &mut CloseAutoFocusEvent) {
        if !self.restore_trigger.load(Ordering::SeqCst) {
            event.prevent_default();
        }
    }

    /// Runs an action after the menu unmounts and its focus-close work has settled.
    pub fn after_close(&self, callback: impl FnOnce() + Send + 'static) {
        schedule_complete(
            Arc::clone(&self.content_connected),
            Arc::clone(&self.request_animation_frame),
            Box::new(callback),
        );
    }
}

fn schedule_complete(
    content_connected: ContentConnectedFn,
    raf: RequestAnimationFrameFn,
    callback: FrameCallback,
) {
    let raf_outer = Arc::clone(&raf);
    raf_outer(Box::new(move || {
        if content_connected() {
            schedule_complete(content_connected, raf, callback);
            return;
        }

        let raf_inner = Arc::clone(&raf);
        raf(Box::new(move || {
            raf_inner(callback);
        }));
    }));
}

/// Coordinates focus restoration and actions that must run after menu content unmounts.
pub fn create_menu_dismiss_controller(
    content_connected: ContentConnectedFn,
    request_animation_frame: RequestAnimationFrameFn,
) -> MenuDismissController {
    MenuDismissController {
        restore_trigger: Arc::new(AtomicBool::new(true)),
        content_connected,
        request_animation_frame,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    #[derive(Default)]
    struct FrameQueue {
        pending: Mutex<VecDeque<FrameCallback>>,
    }

    impl FrameQueue {
        fn scheduler(self: &Arc<Self>) -> RequestAnimationFrameFn {
            let queue = Arc::clone(self);
            Arc::new(move |cb| {
                queue.pending.lock().unwrap().push_back(cb);
            })
        }

        fn run_frame(&self) -> usize {
            let batch: Vec<FrameCallback> = self.pending.lock().unwrap().drain(..).collect();
            let count = batch.len();
            for cb in batch {
                cb();
            }
            count
        }
    }

    #[test]
    fn restores_trigger_focus_by_default_and_toggles_policy() {
        let queue = Arc::new(FrameQueue::default());
        let controller = create_menu_dismiss_controller(Arc::new(|| false), queue.scheduler());

        assert!(controller.should_restore_trigger());
        let mut allowed_event = CloseAutoFocusEvent::new();
        controller.on_close_auto_focus(&mut allowed_event);
        assert!(!allowed_event.default_prevented);

        controller.prevent_trigger_restore();
        assert!(!controller.should_restore_trigger());
        let mut prevented_event = CloseAutoFocusEvent::new();
        controller.on_close_auto_focus(&mut prevented_event);
        assert!(prevented_event.default_prevented);

        controller.allow_trigger_restore();
        assert!(controller.should_restore_trigger());
        let mut restored_event = CloseAutoFocusEvent::new();
        controller.on_close_auto_focus(&mut restored_event);
        assert!(!restored_event.default_prevented);
    }

    #[test]
    fn after_close_waits_for_unmount_then_two_settlement_frames() {
        let connected = Arc::new(AtomicBool::new(true));
        let connected_check = Arc::clone(&connected);
        let queue = Arc::new(FrameQueue::default());
        let controller = create_menu_dismiss_controller(
            Arc::new(move || connected_check.load(Ordering::SeqCst)),
            queue.scheduler(),
        );

        let ran = Arc::new(AtomicBool::new(false));
        let ran_cb = Arc::clone(&ran);
        controller.after_close(move || {
            ran_cb.store(true, Ordering::SeqCst);
        });

        // Still mounted on frames 1 and 2.
        assert_eq!(queue.run_frame(), 1);
        assert!(!ran.load(Ordering::SeqCst));
        assert_eq!(queue.run_frame(), 1);
        assert!(!ran.load(Ordering::SeqCst));

        // Unmount before frame 3; frame 3 observes disconnect and schedules 2 settlement frames.
        connected.store(false, Ordering::SeqCst);
        assert_eq!(queue.run_frame(), 1);
        assert!(!ran.load(Ordering::SeqCst));

        // Settlement frame 1 schedules final frame.
        assert_eq!(queue.run_frame(), 1);
        assert!(!ran.load(Ordering::SeqCst));

        // Settlement frame 2 invokes the callback.
        assert_eq!(queue.run_frame(), 1);
        assert!(ran.load(Ordering::SeqCst));

        // No further frames remain queued.
        assert_eq!(queue.run_frame(), 0);
    }
}
