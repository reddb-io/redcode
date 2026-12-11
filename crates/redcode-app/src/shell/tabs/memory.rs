//! 1:1 port of `packages/app/src/shell/tabs/memory.ts`.
//!
//! Re-exports the canonical per-tab scoped memory store shared with `crate::shell::tabs::tabs`.

pub use crate::shell::tabs::tabs::{CleanupFn, TabMemory, TabMemoryCleanup, create_tab_memory};

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Debug, PartialEq, Eq)]
    struct EntryValue {
        value: &'static str,
    }

    #[test]
    fn keeps_state_until_its_tab_is_removed() {
        let mut memory = create_tab_memory();
        let disposed = Arc::new(AtomicUsize::new(0));
        let disposed_cb = Arc::clone(&disposed);

        let first = memory.ensure("tab", "prompt", |cleanup| {
            cleanup.on_cleanup(move || {
                disposed_cb.fetch_add(1, Ordering::SeqCst);
            });
            EntryValue { value: "prompt" }
        });
        assert_eq!(first, &EntryValue { value: "prompt" });

        assert_eq!(
            memory.ensure("tab", "prompt", |_| EntryValue { value: "other" }),
            &EntryValue { value: "prompt" }
        );
        assert_eq!(
            memory.get::<EntryValue>("tab", "prompt"),
            Some(&EntryValue { value: "prompt" })
        );
        assert_eq!(memory.get::<EntryValue>("missing", "prompt"), None);
        assert_eq!(
            memory.ensure("other", "prompt", |_| EntryValue { value: "other" }),
            &EntryValue { value: "other" }
        );

        memory.remove("tab");
        assert_eq!(disposed.load(Ordering::SeqCst), 1);
        assert_eq!(
            memory.ensure("tab", "prompt", |_| EntryValue { value: "new" }),
            &EntryValue { value: "new" }
        );
    }

    #[test]
    fn dispose_runs_cleanups_across_all_tabs() {
        let mut memory = create_tab_memory();
        let disposed = Arc::new(AtomicUsize::new(0));

        for key in ["tab-a", "tab-b"] {
            let counter = Arc::clone(&disposed);
            memory.ensure(key, "state", |cleanup| {
                cleanup.on_cleanup(move || {
                    counter.fetch_add(1, Ordering::SeqCst);
                });
                42usize
            });
        }

        if let Some(val) = memory.get_mut::<usize>("tab-a", "state") {
            *val = 99;
        }
        assert_eq!(memory.get::<usize>("tab-a", "state"), Some(&99));

        memory.dispose();
        assert_eq!(disposed.load(Ordering::SeqCst), 2);
        assert_eq!(memory.get::<usize>("tab-a", "state"), None);
        assert_eq!(memory.get::<usize>("tab-b", "state"), None);
    }
}
