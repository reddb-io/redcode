//! 1:1 port of `packages/gui-extensions/src/browser/i18n/en.ts`.
//! English-only UI string catalog for the `browser` GUI extension (Rule 8: English-only).

use std::collections::BTreeMap;

pub const DICT: &[(&str, &str)] = &[
    ("profile.enable", "Keep site data for this conversation"),
    ("profile.clear", "Turn off and clear saved site data"),
    ("profile.failed", "Couldn’t change the browser profile"),
    ("command.open", "Open browser"),
    ("command.reload", "Reload browser page"),
    ("command.inspect", "Select an element in the browser page"),
    ("command.address", "Focus browser address"),
    ("tab.title", "Browser"),
    ("tab.new", "New tab"),
    ("address.label", "Browser address"),
    ("address.search", "Search or enter a URL"),
    ("address.suggestions", "Suggestions"),
    ("refused.web", "Only web pages can open here."),
    (
        "refused.workspace",
        "Only web pages and files inside this session's workspace can open here.",
    ),
    (
        "refused.credentials",
        "Addresses with a user name or password can't open here.",
    ),
    ("inspect", "Select an element to comment on"),
    (
        "inspect.active",
        "Click an element in the page to comment on it. Press Escape to cancel.",
    ),
    ("inspect.pageShortcut", "While the page has focus"),
    ("action.stop", "Stop"),
    (
        "replaced",
        "Browser control moved to another desktop window.",
    ),
    (
        "unsupported",
        "This desktop app does not support the browser pane.",
    ),
    (
        "suspended",
        "Browser suspended. Interact with this session to reconnect.",
    ),
    ("home.title", "Open a page"),
    (
        "home.description",
        "Preview your app, read docs, or browse the web.",
    ),
    ("home.recent", "Recent"),
    ("failed.title", "URL can't be reached"),
    (
        "failed.description",
        "Check the URL and your connection, then try again.",
    ),
    ("action.reload", "Reload"),
    ("site.info", "Site information"),
    ("site.secure", "Connection is secure"),
    ("site.insecure", "Connection is not secure"),
    (
        "site.insecure.description",
        "Don't enter passwords or other private information on this page.",
    ),
    ("site.local", "Local server"),
    (
        "site.local.description",
        "Local addresses open on the machine that runs the Redcode server.",
    ),
    ("site.file", "Workspace file"),
    (
        "site.file.description",
        "Only files inside this session's workspace can open here.",
    ),
    (
        "site.network",
        "Pages load through the network of {{server}}.",
    ),
    ("site.cookies", "Cookies and site data"),
    ("site.cookies.count.one", "{{count}} cookie in use"),
    ("site.cookies.count.other", "{{count}} cookies in use"),
    ("site.cookies.clear", "Clear"),
    ("site.permissions", "Permissions are blocked"),
    (
        "site.permissions.description",
        "Camera, microphone, location, and notifications don't work in this browser.",
    ),
    ("site.agent", "The agent can use this page"),
    (
        "site.agent.description",
        "It can read the page, run scripts, and fill in forms.",
    ),
    ("page.add", "Add page to session"),
    ("page.placeholder", "Add context about this page"),
    ("external.open", "Open in system browser"),
    (
        "external.unavailable",
        "This address only works on the server's machine.",
    ),
    ("options", "Browser options"),
    ("zoom.in", "Zoom in"),
    ("zoom.out", "Zoom out"),
    ("zoom.reset", "Reset zoom"),
    ("zoom.percent", "{{percent}}%"),
    ("link.copy", "Copy link"),
    ("history.clear", "Clear browsing history"),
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
        assert_eq!(DICT.len(), 56);
        let map = dict();
        assert_eq!(map.len(), DICT.len());
        for &(k, v) in DICT {
            assert!(!k.is_empty());
            assert!(!v.is_empty());
            assert_eq!(lookup(k), Some(v));
        }
        assert_eq!(lookup("tab.title"), Some("Browser"));
        assert_eq!(lookup("missing.key"), None);
    }
}
