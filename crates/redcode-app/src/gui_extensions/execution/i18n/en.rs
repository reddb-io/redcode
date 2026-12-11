//! 1:1 port of `packages/gui-extensions/src/execution/i18n/en.ts`.
//! English-only UI string catalog for the `execution` GUI extension (Rule 8: English-only).

use std::collections::BTreeMap;

pub const DICT: &[(&str, &str)] = &[
    ("title", "Execution"),
    ("open", "Open execution graph"),
    (
        "command.description",
        "Inspect subagents, jobs, shells, and persistent terminals for this session",
    ),
    ("live", "Live"),
    ("updated", "Updated {{time}}"),
    ("sessions", "Sessions"),
    ("active", "Active"),
    ("jobs", "Jobs"),
    ("terminals", "Terminals"),
    ("empty", "No execution activity yet"),
    ("loading", "Loading execution graph…"),
    (
        "unavailable",
        "Execution Graph is unavailable on this server",
    ),
    (
        "unavailable.description",
        "Update the server to inspect subagents, jobs, shells, and terminals together.",
    ),
    ("truncated", "Older shell runs are omitted"),
    ("kind.session", "Session"),
    ("kind.job", "Job"),
    ("kind.shell", "Shell"),
    ("kind.terminal", "Terminal"),
    ("shell.exit", "Shell · exit {{code}}"),
    ("terminal.pid", "PID {{pid}}"),
    ("status.pending", "pending"),
    ("status.running", "running"),
    ("status.waiting", "waiting"),
    ("status.suspended", "suspended"),
    ("status.idle", "idle"),
    ("status.succeeded", "succeeded"),
    ("status.failed", "failed"),
    ("status.cancelled", "cancelled"),
];

pub fn dict() -> BTreeMap<&'static str, &'static str> {
    DICT.iter().copied().collect()
}

pub fn lookup(key: &str) -> Option<&'static str> {
    DICT.iter().find_map(|&(k, v)| (k == key).then_some(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictionary_has_unique_non_empty_entries() {
        assert_eq!(DICT.len(), 28);
        let map = dict();
        assert_eq!(map.len(), DICT.len());
        for &(k, v) in DICT {
            assert!(!k.is_empty());
            assert!(!v.is_empty());
            assert_eq!(lookup(k), Some(v));
        }
        assert_eq!(lookup("title"), Some("Execution"));
        assert_eq!(lookup("missing.key"), None);
    }
}
