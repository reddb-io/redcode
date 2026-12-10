//! 1:1 port of `packages/app/src/shell/notifications/coordinator.ts`.

use std::collections::{HashSet, VecDeque};
use std::future::Future;
use std::sync::{Arc, Mutex};

const MAX_CLAIMED: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationKind {
    Sound,
    System,
}

struct CoordinatorState {
    focused: bool,
    claimed: HashSet<String>,
    sound_history: VecDeque<String>,
    system_history: VecDeque<String>,
}

#[derive(Clone)]
pub struct NotificationCoordinator {
    state: Arc<Mutex<CoordinatorState>>,
}

impl Default for NotificationCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

impl NotificationCoordinator {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(CoordinatorState {
                focused: false,
                claimed: HashSet::new(),
                sound_history: VecDeque::new(),
                system_history: VecDeque::new(),
            })),
        }
    }

    pub fn set_focused(&self, focused: bool) {
        self.state.lock().unwrap().focused = focused;
    }

    pub fn is_focused(&self) -> bool {
        self.state.lock().unwrap().focused
    }

    fn claim(&self, kind: NotificationKind, event_id: &str) -> bool {
        let mut state = self.state.lock().unwrap();
        let key = match kind {
            NotificationKind::Sound => format!("sound:{event_id}"),
            NotificationKind::System => format!("system:{event_id}"),
        };
        if state.claimed.contains(&key) {
            return false;
        }
        let history = match kind {
            NotificationKind::Sound => &mut state.sound_history,
            NotificationKind::System => &mut state.system_history,
        };
        if history.iter().any(|item| item == &key) {
            state.claimed.insert(key);
            return false;
        }
        history.push_back(key.clone());
        while history.len() > MAX_CLAIMED {
            history.pop_front();
        }
        state.claimed.insert(key);
        true
    }

    pub async fn sound<F, Fut>(&self, event_id: &str, run: F)
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = ()>,
    {
        if !self.claim(NotificationKind::Sound, event_id) {
            return;
        }
        run().await;
    }

    pub async fn system<F, Fut>(&self, event_id: &str, run: F)
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = ()>,
    {
        if !self.claim(NotificationKind::System, event_id) {
            return;
        }
        if self.is_focused() {
            return;
        }
        run().await;
    }
}

pub fn create_notification_coordinator() -> NotificationCoordinator {
    NotificationCoordinator::new()
}
