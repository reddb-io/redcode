//! 1:1 port of `packages/gui-extensions/src/design/i18n/en.ts`.
//! English-only UI string catalog for the `design` GUI extension (Rule 8: English-only).

use std::collections::BTreeMap;

pub const DICT: &[(&str, &str)] = &[
    ("command.title", "Show designs"),
    (
        "command.description",
        "Open the Design tab with this session's designs and their review state",
    ),
    ("tab.title", "Design"),
    ("title", "Designs"),
    ("workspace.conversation", "Conversation"),
    ("workspace.loading", "Opening Design preview…"),
    ("workspace.present", "Present"),
    ("workspace.annotate", "Annotate"),
    ("workspace.notes", "Notes"),
    ("workspace.more", "More Design actions"),
    ("workspace.focus", "Focus preview"),
    ("workspace.split", "Conversation beside preview"),
    (
        "workspace.settings",
        "Revision, variants and preview settings",
    ),
    ("workspace.jobs", "Verification and jobs"),
    ("workspace.fit", "Fit to area"),
    ("workspace.actual", "Actual size"),
    ("refresh", "Refresh designs"),
    ("review.open", "Open review"),
    ("review.external", "Open in system browser"),
    ("review.failed", "Couldn’t open the Design review"),
    (
        "notice.unreachable",
        "Could not ask the server for the Design review link.",
    ),
    (
        "notice.browserDisabled",
        "Browser launch is disabled by {{variable}}. Design review: {{url}}",
    ),
    (
        "notice.alreadyOpen",
        "The Design review is already open in a browser tab; switch to it there. {{url}}",
    ),
    (
        "notice.pending",
        "A Design review tab was just requested, or a review page just closed; no new tab was opened. Design review: {{url}}",
    ),
    ("notice.opened", "Design review: {{url}}"),
    (
        "notice.launchFailed",
        "Could not open a browser. Design review: {{url}}",
    ),
    ("notice.network", "On another device: {{network}}"),
    ("loading", "Loading designs…"),
    ("error", "Couldn’t load the designs"),
    (
        "empty",
        "No designs in this session yet. Ask the Design agent to start one.",
    ),
    ("status.draft", "Draft"),
    ("status.review", "In review"),
    ("status.approved", "Approved"),
    ("status.closed", "Closed"),
    ("target.web", "Web"),
    ("target.app", "App"),
    ("target.ios", "iOS app"),
    ("target.android", "Android app"),
    ("target.presentation", "Presentation"),
    ("revision", "Revision {{revision}}"),
    ("approvedRevision", "Approved revision {{revision}}"),
    ("system", "Design system: {{name}}"),
    ("approve", "Approve"),
    ("approve.title", "Approve this design?"),
    (
        "approve.confirm",
        "Approve revision {{revision}} of {{name}} as a whole. Its decisions and acceptance criteria are frozen and the session continues in Plan. To approve a single variant, use the review page.",
    ),
    ("approve.done", "Design approved"),
    ("approve.done.plan", "Design approved. Continuing in Plan."),
    ("approve.failed", "Couldn’t approve the design"),
    ("reopen", "Reopen review"),
    ("reopen.failed", "Couldn’t reopen the design review"),
    ("revision.ordinal", "R{{ordinal}}"),
    ("round", "Round {{round}}"),
    ("round.ending", "Ending after this round"),
    ("round.open.one", "{{count}} open"),
    ("round.open.other", "{{count}} open"),
    ("round.resolved.one", "{{count}} resolved"),
    ("round.resolved.other", "{{count}} resolved"),
    ("round.partial.one", "{{count}} partial"),
    ("round.partial.other", "{{count}} partial"),
    ("round.unresolved.one", "{{count}} unresolved"),
    ("round.unresolved.other", "{{count}} unresolved"),
    ("round.accepted.one", "{{count}} won't fix"),
    ("round.accepted.other", "{{count}} won't fix"),
    (
        "round.earlier.one",
        "{{count}} note of an earlier round has no outcome",
    ),
    (
        "round.earlier.other",
        "{{count}} notes of earlier rounds have no outcome",
    ),
    ("round.more", "+{{count}} more"),
    ("round.less", "Show less"),
    ("note.open", "Open"),
    ("note.resolved", "Resolved"),
    ("note.partial", "Partial"),
    ("note.unresolved", "Unresolved"),
    ("note.accepted", "Won't fix"),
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
        assert_eq!(DICT.len(), 72);
        let map = dict();
        assert_eq!(map.len(), DICT.len());
        for &(k, v) in DICT {
            assert!(!k.is_empty());
            assert!(!v.is_empty());
            assert_eq!(lookup(k), Some(v));
        }
        assert_eq!(lookup("tab.title"), Some("Design"));
        assert_eq!(lookup("missing.key"), None);
    }
}
