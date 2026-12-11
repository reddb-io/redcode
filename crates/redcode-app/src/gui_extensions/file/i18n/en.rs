//! 1:1 port of `packages/gui-extensions/src/file/i18n/en.ts`.
//! English-only UI string catalog for the `file` GUI extension (Rule 8: English-only).

use std::collections::BTreeMap;

pub const DICT: &[(&str, &str)] = &[
    ("view.mode", "File view"),
    ("tree.all", "All files"),
    ("tree.empty", "No files"),
    ("tree.changes.one", "Files Changed {{count}}"),
    ("tree.changes.other", "Files Changed {{count}}"),
    ("tab.notFound", "File not found: {{name}}"),
    ("mobile.title", "Files"),
    ("mobile.openTabs", "Open files"),
    ("view.preview", "Preview"),
    ("view.source", "Source"),
    ("view.openInBrowser", "Open in browser"),
    ("view.binary", "Binary file · {{size}}"),
    ("view.table.rows.one", "{{count}} row"),
    ("view.table.rows.other", "{{count}} rows"),
    ("view.table.columns.one", "{{count}} column"),
    ("view.table.columns.other", "{{count}} columns"),
    (
        "view.table.truncated",
        "Showing the first {{shown}} of {{total}} rows.",
    ),
    ("view.properties", "Document properties"),
    ("view.properties.showAll", "Show all {{count}} properties"),
    (
        "view.fontSample",
        "Sphinx of black quartz, judge my vow.",
    ),
    ("open.in", "Open in"),
    ("open.ariaLabel", "Open in {{app}}"),
    ("open.menu", "Open options"),
    ("open.copyPath", "Copy path"),
    ("open.app.vscode", "VS Code"),
    ("open.app.cursor", "Cursor"),
    ("open.app.zed", "Zed"),
    ("open.app.textmate", "TextMate"),
    ("open.app.antigravity", "Antigravity"),
    ("open.app.terminal", "Terminal"),
    ("open.app.iterm2", "iTerm2"),
    ("open.app.ghostty", "Ghostty"),
    ("open.app.warp", "Warp"),
    ("open.app.xcode", "Xcode"),
    ("open.app.androidStudio", "Android Studio"),
    ("open.app.powershell", "PowerShell"),
    ("open.app.sublimeText", "Sublime Text"),
    ("selectToOpen", "Select a file to open"),
    ("open.finder", "Finder"),
    ("open.fileExplorer", "File Explorer"),
    ("open.fileManager", "File Manager"),
    ("command.open", "Open file"),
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
        assert_eq!(DICT.len(), 42);
        let map = dict();
        assert_eq!(map.len(), DICT.len());
        for &(k, v) in DICT {
            assert!(!k.is_empty());
            assert!(!v.is_empty());
            assert_eq!(lookup(k), Some(v));
        }
        assert_eq!(lookup("command.open"), Some("Open file"));
        assert_eq!(lookup("missing.key"), None);
    }
}
