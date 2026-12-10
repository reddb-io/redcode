//! 1:1 port of `packages/ui/src/motion/reduced.ts`.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

pub const REDUCED_MOTION_QUERY: &str = "(prefers-reduced-motion: reduce)";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionOverride {
    Reduce,
    Full,
}

impl MotionOverride {
    pub fn parse(attr: Option<&str>) -> Option<Self> {
        match attr {
            Some("reduce") => Some(Self::Reduce),
            Some("full") => Some(Self::Full),
            _ => None,
        }
    }
}

pub type ReducedMotionListener = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct ReducedMotionState {
    override_value: Option<MotionOverride>,
    media_matches: bool,
    next_id: u64,
    listeners: HashMap<u64, ReducedMotionListener>,
}

static STATE: LazyLock<Mutex<ReducedMotionState>> =
    LazyLock::new(|| Mutex::new(ReducedMotionState::default()));

/// Evaluates whether reduced motion is currently preferred (`override ?? media?.matches ?? false`).
pub fn prefers_reduced_motion() -> bool {
    let state = STATE.lock().unwrap();
    match state.override_value {
        Some(MotionOverride::Reduce) => true,
        Some(MotionOverride::Full) => false,
        None => state.media_matches,
    }
}

/// Evaluates reduced motion from explicit inputs without global state.
pub fn prefers_reduced_motion_from(
    data_motion_attr: Option<&str>,
    media_matches: Option<bool>,
) -> bool {
    match MotionOverride::parse(data_motion_attr) {
        Some(MotionOverride::Reduce) => true,
        Some(MotionOverride::Full) => false,
        None => media_matches.unwrap_or(false),
    }
}

/// Updates the host's media query value and notifies all registered observers.
pub fn set_media_reduced_motion(matches: bool) {
    let callbacks: Vec<ReducedMotionListener> = {
        let mut state = STATE.lock().unwrap();
        state.media_matches = matches;
        state.listeners.values().cloned().collect()
    };
    for cb in callbacks {
        cb();
    }
}

/// Updates the `data-motion` override attribute and notifies all registered observers.
pub fn set_motion_override(attr: Option<&str>) {
    let callbacks: Vec<ReducedMotionListener> = {
        let mut state = STATE.lock().unwrap();
        state.override_value = MotionOverride::parse(attr);
        state.listeners.values().cloned().collect()
    };
    for cb in callbacks {
        cb();
    }
}

/// Registers a reduced-motion listener and returns an unsubscribe closure.
pub fn observe_reduced_motion<F>(listener: F) -> Box<dyn FnOnce() + Send>
where
    F: Fn() + Send + Sync + 'static,
{
    let id = {
        let mut state = STATE.lock().unwrap();
        state.next_id += 1;
        let id = state.next_id;
        state.listeners.insert(id, Arc::new(listener));
        id
    };

    Box::new(move || {
        STATE.lock().unwrap().listeners.remove(&id);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn override_takes_precedence_over_media_query() {
        assert!(prefers_reduced_motion_from(Some("reduce"), Some(false)));
        assert!(!prefers_reduced_motion_from(Some("full"), Some(true)));
        assert!(prefers_reduced_motion_from(None, Some(true)));
        assert!(!prefers_reduced_motion_from(None, None));
    }

    #[test]
    fn notifies_and_unsubscribes_listeners() {
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_cb = Arc::clone(&hits);
        let unsub = observe_reduced_motion(move || {
            hits_cb.fetch_add(1, Ordering::SeqCst);
        });
        set_motion_override(Some("reduce"));
        assert!(prefers_reduced_motion());
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        unsub();
        set_motion_override(None);
        assert_eq!(hits.load(Ordering::SeqCst), 1);
    }
}
