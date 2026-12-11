//! 1:1 port of `packages/gui-extensions/src/browser/refs.ts`.

use crate::gui_extensions::sdk::core::Persisted;
use std::sync::Mutex;

// Reserving in blocks keeps storage writes rare while refs stay short.
const BLOCK: u64 = 10_000;

struct RefsState {
    next: u64,
    end: u64,
}

/// Element ref generator backed by a persisted high-water mark.
pub struct RefGenerator<P: Persisted<u64>> {
    reserved: P,
    state: Mutex<RefsState>,
}

impl<P: Persisted<u64>> RefGenerator<P> {
    pub fn next_ref(&self) -> String {
        let mut state = self.state.lock().unwrap();
        if state.next >= state.end {
            state.end = state.next + BLOCK;
            self.reserved.set(state.end);
        }
        state.next += 1;
        format!("e{}", state.next)
    }
}

/// Element refs for every page of the pane. A composer chip or an agent's message can still name a ref from
/// before the pane's main entry reloaded, so a new pane starts past every ref the previous one could hand out.
pub fn create_refs<P: Persisted<u64>>(reserved: P) -> RefGenerator<P> {
    let initial = reserved.value().unwrap_or(0);
    RefGenerator {
        reserved,
        state: Mutex::new(RefsState {
            next: initial,
            end: initial,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::sync::Arc;

    /// Main storage's row for the store, as its schema encodes it.
    #[derive(Default)]
    struct Disk {
        stored: Option<Value>,
    }

    fn decode_nonneg_int(value: &Value) -> u64 {
        value
            .as_u64()
            .expect("stored refs value must be a non-negative integer")
    }

    fn encode_nonneg_int(value: u64) -> Value {
        json!(value)
    }

    struct DiskStore {
        disk: Arc<Mutex<Disk>>,
        initial: u64,
    }

    impl DiskStore {
        fn read(&self) -> u64 {
            let guard = self.disk.lock().unwrap();
            match &guard.stored {
                Some(raw) => decode_nonneg_int(raw),
                None => self.initial,
            }
        }
    }

    impl Persisted<u64> for DiskStore {
        fn value(&self) -> Option<u64> {
            Some(self.read())
        }

        fn ready(&self) -> bool {
            true
        }

        fn update(&self, mutate: Box<dyn FnOnce(&mut u64)>) {
            let mut value = self.read();
            mutate(&mut value);
            self.set(value);
        }

        fn set(&self, next: u64) {
            self.disk.lock().unwrap().stored = Some(encode_nonneg_int(next));
        }
    }

    #[test]
    fn element_refs_stay_unique_when_the_panes_main_entry_reloads_over_the_same_storage() {
        let values = Arc::new(Mutex::new(Disk::default()));

        // The declared store as the host opens it on each load: each value kept as its schema encodes it.
        let open = || DiskStore {
            disk: Arc::clone(&values),
            initial: 0,
        };

        let before = create_refs(open());
        let issued = vec![before.next_ref(), before.next_ref()];
        let after = create_refs(open());

        assert_eq!(issued, vec!["e1".to_string(), "e2".to_string()]);
        assert!(!issued.contains(&after.next_ref()));
    }
}
