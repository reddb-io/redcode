//! 1:1 port of `packages/app/src/shell/state/helpers.ts`.
//!
//! Re-exports the canonical session-key helpers shared with `crate::shell::state::layout`.

pub use crate::shell::state::layout::{
    PruneSessionKeysInput, create_session_key_reader, ensure_session_key, prune_session_keys,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::rc::Rc;

    #[test]
    fn session_keys_touch_before_seeding_scroll_state_and_follow_a_changing_accessor() {
        let calls: RefCell<Vec<String>> = RefCell::new(Vec::new());
        assert_eq!(
            ensure_session_key(
                "dir/a",
                |key| calls.borrow_mut().push(format!("touch:{key}")),
                |key| calls.borrow_mut().push(format!("seed:{key}")),
            ),
            "dir/a"
        );
        assert_eq!(*calls.borrow(), vec!["touch:dir/a", "seed:dir/a"]);

        let seen: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
        let key = Rc::new(RefCell::new("dir/one".to_owned()));
        let key_reader = Rc::clone(&key);
        let seen_writer = Rc::clone(&seen);
        let mut read = create_session_key_reader(
            move || key_reader.borrow().clone(),
            move |value| seen_writer.borrow_mut().push(value.to_owned()),
        );
        assert!(seen.borrow().is_empty());
        assert_eq!(read(), "dir/one");
        *key.borrow_mut() = "dir/two".to_owned();
        assert_eq!(read(), "dir/two");
        assert_eq!(*seen.borrow(), vec!["dir/one", "dir/two"]);
    }

    #[test]
    fn prune_session_keys_keeps_active_drops_lowest_used_and_never_prunes_without_active() {
        let used = HashMap::from([
            ("k1".to_owned(), 1),
            ("k2".to_owned(), 2),
            ("k3".to_owned(), 3),
            ("k4".to_owned(), 4),
        ]);
        let view = vec!["k1".to_owned(), "k2".to_owned(), "k4".to_owned()];
        let tabs = vec!["k1".to_owned(), "k3".to_owned(), "k4".to_owned()];

        assert_eq!(
            prune_session_keys(PruneSessionKeysInput {
                keep: Some("k4"),
                max: 3,
                used: &used,
                view: &view,
                tabs: &tabs,
            }),
            vec!["k1"]
        );
        assert_eq!(
            prune_session_keys(PruneSessionKeysInput {
                keep: None,
                max: 1,
                used: &used,
                view: &view,
                tabs: &tabs,
            }),
            Vec::<String>::new()
        );
        assert_eq!(
            prune_session_keys(PruneSessionKeysInput {
                keep: Some("k1"),
                max: 4,
                used: &used,
                view: &view,
                tabs: &tabs,
            }),
            Vec::<String>::new()
        );
        // `keep` always survives even with the lowest usage timestamp.
        assert_eq!(
            prune_session_keys(PruneSessionKeysInput {
                keep: Some("k1"),
                max: 2,
                used: &used,
                view: &view,
                tabs: &tabs,
            }),
            vec!["k3", "k2"]
        );
    }
}
