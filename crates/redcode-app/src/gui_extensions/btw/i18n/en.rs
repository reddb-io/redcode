//! 1:1 port of `packages/gui-extensions/src/btw/i18n/en.ts`.
//! English-only UI string catalog for the `btw` GUI extension (Rule 8: English-only).

use std::collections::BTreeMap;

pub const DICT: &[(&str, &str)] = &[
    ("command.title", "Ask a side question"),
    (
        "command.description",
        "Get a one-shot answer without adding to the conversation",
    ),
    ("tab.title", "/btw"),
    ("question.required", "Add a question after /btw"),
    ("error", "Couldn’t answer that question"),
    ("retry", "Retry"),
    ("copy", "Copy answer"),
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
        assert_eq!(DICT.len(), 7);
        let map = dict();
        assert_eq!(map.len(), DICT.len());
        for &(k, v) in DICT {
            assert!(!k.is_empty());
            assert!(!v.is_empty());
            assert_eq!(lookup(k), Some(v));
        }
        assert_eq!(lookup("tab.title"), Some("/btw"));
        assert_eq!(lookup("missing.key"), None);
    }
}
