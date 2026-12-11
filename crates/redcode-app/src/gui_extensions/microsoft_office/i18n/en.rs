//! 1:1 port of `packages/gui-extensions/src/microsoft-office/i18n/en.ts`.
//! English-only UI string catalog for the `microsoft-office` GUI extension (Rule 8: English-only).

use std::collections::BTreeMap;

pub const DICT: &[(&str, &str)] = &[
    ("pages.one", "{{count}} page"),
    ("pages.other", "{{count}} pages"),
    ("slides.one", "{{count}} slide"),
    ("slides.other", "{{count}} slides"),
    ("sheets.one", "{{count}} sheet"),
    ("sheets.other", "{{count}} sheets"),
    ("page", "Page {{number}}"),
    ("slide", "Slide {{number}}"),
    ("hiddenSlide", "Hidden slide"),
    ("slideFailed", "This slide could not be shown"),
    ("speakerNotes", "Speaker notes"),
    ("sheet.copyTooLarge", "The selection is too large to copy"),
    ("sheet.copyFailed", "The cells could not be copied"),
    ("sheet.openFailed", "This sheet could not be opened"),
    (
        "sheet.paintFailed",
        "This part of the sheet could not be shown",
    ),
    ("sheet.tabs", "Sheets"),
    (
        "problem.compound",
        "This file is password-protected or saved in an older Office format.",
    ),
    ("problem.format", "This file is not a valid Office document."),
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
        assert_eq!(DICT.len(), 18);
        let map = dict();
        assert_eq!(map.len(), DICT.len());
        for &(k, v) in DICT {
            assert!(!k.is_empty());
            assert!(!v.is_empty());
            assert_eq!(lookup(k), Some(v));
        }
        assert_eq!(lookup("sheet.tabs"), Some("Sheets"));
        assert_eq!(lookup("missing.key"), None);
    }
}
