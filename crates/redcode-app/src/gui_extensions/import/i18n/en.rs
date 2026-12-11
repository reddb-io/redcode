//! 1:1 port of `packages/gui-extensions/src/import/i18n/en.ts`.
//! English-only UI string catalog for the `import` GUI extension (Rule 8: English-only).

use std::collections::BTreeMap;

pub const DICT: &[(&str, &str)] = &[
    (
        "server.unavailable",
        "The server is unavailable. Reconnect it to import sessions.",
    ),
    ("command.title", "Import session from another agent…"),
    (
        "command.description",
        "Bring a session from another coding agent's history into this app",
    ),
    ("menu.title", "Import from another agent…"),
    ("sources.title", "Import session"),
    (
        "sources.description",
        "Choose the coding agent to import a session from.",
    ),
    ("sources.loading", "Detecting coding agents…"),
    ("sources.empty", "No coding agents to import from"),
    ("sources.sessions.one", "{{count}} session"),
    ("sources.sessions.other", "{{count}} sessions"),
    ("sources.unavailable", "Unavailable"),
    ("sessions.title", "Import from {{name}}"),
    ("sessions.back", "Back to coding agents"),
    ("sessions.search", "Search by title or folder"),
    ("sessions.all", "All folders"),
    ("sessions.loading", "Loading {{name}} sessions…"),
    (
        "sessions.empty.folder",
        "No {{name}} sessions in this folder",
    ),
    ("sessions.empty.all", "No {{name}} sessions found"),
    ("sessions.empty.showAll", "Show all folders"),
    ("sessions.noMatch", "No matching sessions"),
    ("sessions.messages.one", "{{count}} message"),
    ("sessions.messages.other", "{{count}} messages"),
    ("sessions.estimated.one", "~{{count}} message"),
    ("sessions.estimated.other", "~{{count}} messages"),
    ("sessions.subagents.one", "{{count}} subagent"),
    ("sessions.subagents.other", "{{count}} subagents"),
    ("importing", "Importing “{{title}}”…"),
    ("relocate", "Import into {{folder}}"),
    ("toast.imported.title", "Session imported"),
    ("toast.imported.description", "“{{title}}” from {{name}}"),
    (
        "toast.warnings.one",
        "“{{title}}” from {{name}}, with {{count}} warning",
    ),
    (
        "toast.warnings.other",
        "“{{title}}” from {{name}}, with {{count}} warnings",
    ),
    ("toast.existing.title", "Already imported"),
    (
        "toast.existing.description",
        "Opened “{{title}}”, imported earlier",
    ),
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
        assert_eq!(DICT.len(), 34);
        let map = dict();
        assert_eq!(map.len(), DICT.len());
        for &(k, v) in DICT {
            assert!(!k.is_empty());
            assert!(!v.is_empty());
            assert_eq!(lookup(k), Some(v));
        }
        assert_eq!(lookup("sources.title"), Some("Import session"));
        assert_eq!(lookup("missing.key"), None);
    }
}
