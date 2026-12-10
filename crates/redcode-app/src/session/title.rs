//! 1:1 port of `packages/app/src/session/title.ts`.

use crate::util::session_title_fallback::display_label;

pub fn session_label(title: Option<&str>, parent_id: Option<&str>) -> String {
    display_label(title, parent_id)
}

fn is_fallback_prefix(title: &str) -> Option<&'static str> {
    let (prefix, rest) = if let Some(rest) = title.strip_prefix("New session - ") {
        ("New session", rest)
    } else {
        let rest = title.strip_prefix("Child session - ")?;
        ("Child session", rest)
    };
    let b = rest.as_bytes();
    if b.len() != 24 {
        return None;
    }
    let digits = |idxs: &[usize]| idxs.iter().all(|&i| b[i].is_ascii_digit());
    if digits(&[0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15, 17, 18, 20, 21, 22])
        && b[4] == b'-'
        && b[7] == b'-'
        && b[10] == b'T'
        && b[13] == b':'
        && b[16] == b':'
        && b[19] == b'.'
        && b[23] == b'Z'
    {
        Some(prefix)
    } else {
        None
    }
}

pub fn session_title(title: Option<&str>) -> Option<&str> {
    let title = title?;
    if title.is_empty() {
        return Some(title);
    }
    Some(is_fallback_prefix(title).unwrap_or(title))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collapses_timestamped_session_titles() {
        assert_eq!(session_title(None), None);
        assert_eq!(
            session_title(Some("New session - 2026-07-30T18:45:03.662Z")),
            Some("New session")
        );
        assert_eq!(
            session_title(Some("Child session - 2026-07-30T18:45:03.662Z")),
            Some("Child session")
        );
        assert_eq!(session_title(Some("Custom")), Some("Custom"));
        assert_eq!(session_label(None, None), "New session");
        assert_eq!(session_label(None, Some("ses_1")), "Child session");
    }
}
