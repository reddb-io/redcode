//! 1:1 port of `packages/app/src/shell/titlebar/tab-title.ts`.

use crate::util::session_title_fallback::is_fallback_title;

/// Draft, preparing, and untitled session tabs share one localized label.
pub fn session_tab_title<'a>(title: Option<&'a str>, fallback: &'a str) -> &'a str {
    match title {
        None | Some("") => fallback,
        Some(t) if is_fallback_title(Some(t)) => fallback,
        Some(t) => t,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_session_tab_titles_and_fallbacks() {
        let cases: &[(Option<&str>, &str, &str)] = &[
            (None, "Session", "Session"),
            (Some(""), "Sitzung", "Sitzung"),
            (
                Some("New session - 2026-07-30T18:45:03.662Z"),
                "Session",
                "Session",
            ),
            (
                Some("Child session - 2026-07-30T18:45:03.662Z"),
                "Sitzung",
                "Sitzung",
            ),
            (Some("Generated title"), "Session", "Generated title"),
            (Some("New session"), "Session", "New session"),
            (
                Some("New session - custom"),
                "Session",
                "New session - custom",
            ),
        ];
        for &(title, fallback, expected) in cases {
            assert_eq!(session_tab_title(title, fallback), expected);
        }
    }
}
