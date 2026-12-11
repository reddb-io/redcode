//! 1:1 port of `packages/gui-extensions/src/terminal/i18n/en.ts`.
//! English-only UI string catalog for the `terminal` GUI extension (Rule 8: English-only).

use std::collections::BTreeMap;

pub const DICT: &[(&str, &str)] = &[
    ("command.category", "Terminal"),
    ("command.toggle", "Toggle terminal"),
    ("command.new", "New terminal"),
    ("command.new.description", "Create a new terminal tab"),
    ("loading", "Loading terminal…"),
    ("title.numbered", "Terminal {{number}}"),
    ("close", "Close terminal"),
    ("createFailed.title", "Could not create terminal"),
    ("createFailed.retry", "Try again"),
    ("connectionLost.title", "Connection Lost"),
    (
        "connectionLost.abnormalClose",
        "WebSocket closed abnormally: {{code}}",
    ),
    (
        "connectionLost.description",
        "The terminal connection was interrupted. This can happen when the server restarts.",
    ),
    ("tab.title", "Terminal"),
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
        assert_eq!(DICT.len(), 13);
        let map = dict();
        assert_eq!(map.len(), DICT.len());
        for &(k, v) in DICT {
            assert!(!k.is_empty());
            assert!(!v.is_empty());
            assert_eq!(lookup(k), Some(v));
        }
        assert_eq!(lookup("tab.title"), Some("Terminal"));
        assert_eq!(lookup("missing.key"), None);
    }
}
