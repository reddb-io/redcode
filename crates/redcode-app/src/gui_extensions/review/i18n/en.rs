//! 1:1 port of `packages/gui-extensions/src/review/i18n/en.ts`.
//! English-only UI string catalog for the `review` GUI extension (Rule 8: English-only).

use std::collections::BTreeMap;

pub const DICT: &[(&str, &str)] = &[
    ("source.label", "Change source"),
    ("tab.title", "Review"),
    ("tab.count.one", "Files Changed {{count}}"),
    ("tab.count.other", "Files Changed {{count}}"),
    ("mobile.title.one", "Change"),
    ("mobile.title.other", "Changes"),
    ("empty.git", "No uncommitted changes yet"),
    ("empty.branch", "No branch changes yet"),
    ("git.title", "Create a Git repository"),
    (
        "git.description",
        "Track, review, and undo changes in this project",
    ),
    ("loadingChanges", "Loading changes…"),
    ("noChanges", "No changes"),
    ("scope.showing.one", "{{count}} file from this turn"),
    ("scope.showing.other", "{{count}} files from this turn"),
    ("scope.none.one", "No changes left from this turn"),
    ("scope.none.other", "No changes left from this turn"),
    ("scope.showAll", "Show all"),
    ("settings.wrapLines.title", "Wrap lines"),
    (
        "settings.wrapLines.description",
        "Wrap long lines in mobile diffs instead of scrolling horizontally",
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
        assert_eq!(DICT.len(), 19);
        let map = dict();
        assert_eq!(map.len(), DICT.len());
        for &(k, v) in DICT {
            assert!(!k.is_empty());
            assert!(!v.is_empty());
            assert_eq!(lookup(k), Some(v));
        }
        assert_eq!(lookup("tab.title"), Some("Review"));
        assert_eq!(lookup("missing.key"), None);
    }
}
