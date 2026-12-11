//! 1:1 port of `packages/app/src/runtime/extension/located.ts`.
//!
//! Layout writes find a session's stored layout through its location, which is unknown until the
//! server reports it (for example after a server re-authenticates). `hold` keeps such a write
//! and runs it, in order, once the location is known, so no write is lost.

use crate::gui_extensions::sdk::context::SessionRef as ContextSessionRef;
use crate::gui_extensions::sdk::host_apis::SessionRef as HostSessionRef;
use crate::runtime::extension::host_apis::{has_owner, on_cleanup};
use crate::schema::location::Ref as LocationRef;
use std::sync::{Arc, Mutex};

/// Callback held until the target session's location becomes known.
pub type LocatedWriteFn = Box<dyn FnOnce() + Send>;

/// Reactive location reader for a session reference.
pub type LocationReader = Arc<dyn Fn() -> Option<LocationRef> + Send + Sync>;

/// Read-only view of a session's location used by [`LocatedWrites`].
pub trait LocatedSession: Send + Sync {
    fn location(&self) -> Option<LocationRef>;
}

impl LocatedSession for ContextSessionRef {
    fn location(&self) -> Option<LocationRef> {
        self.location.clone()
    }
}

impl LocatedSession for HostSessionRef {
    fn location(&self) -> Option<LocationRef> {
        self.location.clone()
    }
}

/// Reactive session-location adapter mirroring a SolidJS getter on `SessionRef.location`.
#[derive(Clone)]
pub struct ReactiveLocatedSession {
    read: LocationReader,
}

impl ReactiveLocatedSession {
    pub fn new(read: impl Fn() -> Option<LocationRef> + Send + Sync + 'static) -> Self {
        Self {
            read: Arc::new(read),
        }
    }
}

impl LocatedSession for ReactiveLocatedSession {
    fn location(&self) -> Option<LocationRef> {
        (self.read)()
    }
}

struct PendingWrite {
    session: Arc<dyn LocatedSession>,
    run: LocatedWriteFn,
}

#[derive(Default)]
struct LocatedWritesState {
    pending: Vec<PendingWrite>,
    disposed: bool,
}

/// Queue of session layout writes waiting for their session's location (`createLocatedWrites`).
#[derive(Clone, Default)]
pub struct LocatedWrites {
    state: Arc<Mutex<LocatedWritesState>>,
}

impl LocatedWrites {
    /// Holds `run` until `session.location()` is known, then runs it in FIFO order.
    /// If the location is already known (and this controller has not been disposed), runs at once.
    pub fn hold(
        &self,
        session: impl LocatedSession + 'static,
        run: impl FnOnce() + Send + 'static,
    ) {
        self.hold_arc(Arc::new(session), Box::new(run));
    }

    /// Holds `run` using a shared [`LocatedSession`] handle.
    pub fn hold_arc(&self, session: Arc<dyn LocatedSession>, run: LocatedWriteFn) {
        {
            let mut guard = self.state.lock().unwrap();
            if guard.disposed {
                return;
            }
            guard.pending.push(PendingWrite { session, run });
        }
        let _ = self.flush();
    }

    /// Re-evaluates all held writes and runs every entry whose session now reports a location,
    /// in insertion order, removing each entry before invoking it so it executes at most once.
    pub fn flush(&self) -> usize {
        let mut ran = 0usize;
        loop {
            let located: Vec<PendingWrite> = {
                let mut guard = self.state.lock().unwrap();
                if guard.disposed || guard.pending.is_empty() {
                    break;
                }
                let held = std::mem::take(&mut guard.pending);
                let mut ready = Vec::new();
                let mut remaining = Vec::new();
                for item in held {
                    if item.session.location().is_some() {
                        ready.push(item);
                    } else {
                        remaining.push(item);
                    }
                }
                guard.pending = remaining;
                ready
            };

            if located.is_empty() {
                break;
            }

            ran += located.len();
            for item in located {
                (item.run)();
            }
        }
        ran
    }

    /// Number of writes still waiting for a session location.
    pub fn pending_count(&self) -> usize {
        self.state.lock().unwrap().pending.len()
    }

    /// Stops flushing held writes (matching disposing the SolidJS root that owns the effect).
    pub fn dispose(&self) {
        let mut guard = self.state.lock().unwrap();
        guard.disposed = true;
        guard.pending.clear();
    }
}

/// Creates a located-write queue (`createLocatedWrites`).
/// When called inside [`crate::runtime::extension::host_apis::create_root`], disposes with the owner.
pub fn create_located_writes() -> LocatedWrites {
    let writes = LocatedWrites::default();
    if has_owner() {
        let cleanup_writes = writes.clone();
        on_cleanup(move || cleanup_writes.dispose());
    }
    writes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::extension::host_apis::create_root;
    use crate::schema::schema::AbsolutePath;

    fn loc(dir: &str) -> LocationRef {
        LocationRef {
            directory: AbsolutePath::new(dir),
            workspace_id: None,
        }
    }

    // 1:1 port of `packages/app/test-browser/extension-primitives.test.ts`:
    // "a layout write held while the session location is unknown runs once, in order, when it is known"
    #[test]
    fn a_layout_write_held_while_the_session_location_is_unknown_runs_once_in_order_when_known() {
        let location = Arc::new(Mutex::new(Option::<LocationRef>::None));
        let location_reader = Arc::clone(&location);
        let target = Arc::new(ReactiveLocatedSession::new(move || {
            location_reader.lock().unwrap().clone()
        }));

        let log = Arc::new(Mutex::new(Vec::<String>::new()));
        let (writes, dispose) = create_root(|dispose| (create_located_writes(), dispose));

        let log_open = Arc::clone(&log);
        writes.hold_arc(
            Arc::clone(&target) as Arc<dyn LocatedSession>,
            Box::new(move || log_open.lock().unwrap().push("open".to_owned())),
        );
        let log_scroll = Arc::clone(&log);
        writes.hold_arc(
            Arc::clone(&target) as Arc<dyn LocatedSession>,
            Box::new(move || log_scroll.lock().unwrap().push("scroll".to_owned())),
        );

        let before = log.lock().unwrap().clone();
        assert_eq!(writes.pending_count(), 2);

        *location.lock().unwrap() = Some(loc("/repo"));
        assert_eq!(writes.flush(), 2);
        *location.lock().unwrap() = Some(loc("/repo"));
        assert_eq!(writes.flush(), 0);

        let after = log.lock().unwrap().clone();
        assert_eq!(before, Vec::<String>::new());
        assert_eq!(after, vec!["open".to_owned(), "scroll".to_owned()]);
        assert_eq!(writes.pending_count(), 0);

        dispose.dispose();
    }

    #[test]
    fn flushes_only_sessions_with_known_locations_and_runs_immediately_when_already_located() {
        let loc_a = Arc::new(Mutex::new(Option::<LocationRef>::None));
        let loc_b = Arc::new(Mutex::new(Option::<LocationRef>::None));
        let sess_a = {
            let l = Arc::clone(&loc_a);
            Arc::new(ReactiveLocatedSession::new(move || l.lock().unwrap().clone()))
        };
        let sess_b = {
            let l = Arc::clone(&loc_b);
            Arc::new(ReactiveLocatedSession::new(move || l.lock().unwrap().clone()))
        };

        let writes = create_located_writes();
        let log = Arc::new(Mutex::new(Vec::<String>::new()));

        let l1 = Arc::clone(&log);
        writes.hold_arc(
            Arc::clone(&sess_a) as Arc<dyn LocatedSession>,
            Box::new(move || l1.lock().unwrap().push("a".to_owned())),
        );
        let l2 = Arc::clone(&log);
        writes.hold_arc(
            Arc::clone(&sess_b) as Arc<dyn LocatedSession>,
            Box::new(move || l2.lock().unwrap().push("b".to_owned())),
        );

        *loc_b.lock().unwrap() = Some(loc("/b"));
        assert_eq!(writes.flush(), 1);
        assert_eq!(*log.lock().unwrap(), vec!["b".to_owned()]);
        assert_eq!(writes.pending_count(), 1);

        // Already-located static ContextSessionRef executes synchronously on hold.
        let ready_ref = ContextSessionRef {
            key: "local\nses_ready".to_owned(),
            id: "ses_ready".to_owned(),
            tab: "tab-1".to_owned(),
            location: Some(loc("/ready")),
            ..Default::default()
        };
        let l3 = Arc::clone(&log);
        writes.hold(ready_ref, move || l3.lock().unwrap().push("ready".to_owned()));
        assert_eq!(
            *log.lock().unwrap(),
            vec!["b".to_owned(), "ready".to_owned()]
        );
        assert_eq!(writes.pending_count(), 1);

        *loc_a.lock().unwrap() = Some(loc("/a"));
        assert_eq!(writes.flush(), 1);
        assert_eq!(
            *log.lock().unwrap(),
            vec!["b".to_owned(), "ready".to_owned(), "a".to_owned()]
        );
    }

    #[test]
    fn root_disposal_prevents_late_flushes() {
        let loc_state = Arc::new(Mutex::new(Option::<LocationRef>::None));
        let sess = {
            let l = Arc::clone(&loc_state);
            Arc::new(ReactiveLocatedSession::new(move || l.lock().unwrap().clone()))
        };

        let log = Arc::new(Mutex::new(Vec::<String>::new()));
        let (writes, dispose) = create_root(|dispose| (create_located_writes(), dispose));

        let l1 = Arc::clone(&log);
        writes.hold_arc(
            Arc::clone(&sess) as Arc<dyn LocatedSession>,
            Box::new(move || l1.lock().unwrap().push("never".to_owned())),
        );
        dispose.dispose();

        *loc_state.lock().unwrap() = Some(loc("/late"));
        assert_eq!(writes.flush(), 0);
        assert!(log.lock().unwrap().is_empty());
    }
}
