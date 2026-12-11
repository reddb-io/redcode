//! 1:1 port of `packages/gui-extensions/src/updater/i18n/en.ts`.
//! English-only UI string catalog for the `updater` GUI extension (Rule 8: English-only).

use std::collections::BTreeMap;

pub const DICT: &[(&str, &str)] = &[
    ("action.checkNow", "Check now"),
    ("action.checking", "Checking…"),
    ("toast.latest.title", "You're up to date"),
    (
        "toast.latest.description",
        "You're running the latest version of Redcode.",
    ),
    ("section.title", "Updates"),
    ("releaseNotes.title", "Release notes"),
    (
        "releaseNotes.description",
        "Show What's New popups after updates",
    ),
    ("check.title", "Check for updates"),
    (
        "check.description",
        "Manually check for updates and install if available",
    ),
    (
        "check.development",
        "This app does not run the redcode CLI of a Redcode installation, so update it where you installed it.",
    ),
    ("upgrade.title", "Update Redcode"),
    (
        "upgrade.description",
        "The CLI, the design app and the desktop app update together. Redcode quits and runs redcode upgrade; open it again with redcode desktop once the upgrade finishes.",
    ),
    (
        "upgrade.description.version",
        "Redcode {{version}} is available. The CLI, the design app and the desktop app update together. Redcode quits and runs redcode upgrade; open it again with redcode desktop once the upgrade finishes.",
    ),
    ("action.upgrade", "Update and quit"),
    ("menu.check", "Check for Updates…"),
    ("releaseNotes.action.getStarted", "Get started"),
    ("releaseNotes.action.next", "Next"),
    (
        "releaseNotes.action.hideFuture",
        "Don't show these in the future",
    ),
    ("releaseNotes.media.alt", "Release preview"),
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
        assert_eq!(lookup("section.title"), Some("Updates"));
        assert_eq!(lookup("missing.key"), None);
    }
}
