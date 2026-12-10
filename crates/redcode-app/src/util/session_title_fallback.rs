//! 1:1 port of `packages/util/src/session-title-fallback.ts`.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionTitleInfo<'a> {
    pub title: Option<&'a str>,
    pub parent_id: Option<&'a str>,
    pub created_ms: i64,
}

fn is_fallback_pattern(s: &str) -> Option<&'static str> {
    let (prefix, rest) = if let Some(rest) = s.strip_prefix("New session - ") {
        ("New session", rest)
    } else {
        let rest = s.strip_prefix("Child session - ")?;
        ("Child session", rest)
    };
    let b = rest.as_bytes();
    // YYYY-MM-DDTHH:MM:SS.sssZ -> 24 bytes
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

/// Formats epoch milliseconds as JS `Date.prototype.toISOString()` (`YYYY-MM-DDTHH:MM:SS.sssZ`).
fn format_iso_utc(created_ms: i64) -> String {
    let secs = created_ms.div_euclid(1000);
    let millis = created_ms.rem_euclid(1000);
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let hour = sod / 3600;
    let minute = (sod % 3600) / 60;
    let second = sod % 60;

    // Howard Hinnant's civil_from_days (days since 1970-01-01).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

fn fallback(parent_id: Option<&str>, created_ms: i64) -> String {
    let prefix = if parent_id.is_some_and(|p| !p.is_empty()) {
        "Child"
    } else {
        "New"
    };
    format!("{prefix} session - {}", format_iso_utc(created_ms))
}

/// Supplies the timestamped title required by compatibility surfaces.
pub fn with_timestamped_fallback(info: &SessionTitleInfo<'_>) -> String {
    match info.title {
        Some(title) => title.to_owned(),
        None => fallback(info.parent_id, info.created_ms),
    }
}

/// Supplies a compact human label and collapses historical timestamped fallbacks.
pub fn display_label(title: Option<&str>, parent_id: Option<&str>) -> String {
    match title {
        None | Some("") => {
            if parent_id.is_some_and(|p| !p.is_empty()) {
                "Child session".to_owned()
            } else {
                "New session".to_owned()
            }
        }
        Some(t) => is_fallback_pattern(t).unwrap_or(t).to_owned(),
    }
}

/// Recognizes missing and historical root or child fallback titles.
pub fn is_fallback_title(title: Option<&str>) -> bool {
    match title {
        None => true,
        Some(t) => is_fallback_pattern(t).is_some(),
    }
}

/// Recognizes a missing title or the exact root fallback for this session.
pub fn is_exact_root_fallback(title: Option<&str>, created_ms: i64) -> bool {
    match title {
        None => true,
        Some(t) => t == fallback(None, created_ms),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supplies_timestamped_compatibility_titles() {
        let root = SessionTitleInfo {
            title: None,
            parent_id: None,
            created_ms: 0,
        };
        let child = SessionTitleInfo {
            title: None,
            parent_id: Some("ses_parent"),
            created_ms: 0,
        };
        assert_eq!(
            with_timestamped_fallback(&root),
            "New session - 1970-01-01T00:00:00.000Z"
        );
        assert_eq!(
            with_timestamped_fallback(&child),
            "Child session - 1970-01-01T00:00:00.000Z"
        );
        assert_eq!(
            with_timestamped_fallback(&SessionTitleInfo {
                title: Some("Generated title"),
                ..root
            }),
            "Generated title"
        );
        assert_eq!(
            with_timestamped_fallback(&SessionTitleInfo {
                title: Some(""),
                ..root
            }),
            ""
        );
    }

    #[test]
    fn supplies_compact_display_labels() {
        assert_eq!(display_label(None, None), "New session");
        assert_eq!(display_label(None, Some("ses_parent")), "Child session");
        assert_eq!(display_label(Some(""), Some("ses_parent")), "Child session");
        assert_eq!(
            display_label(Some("New session - 2026-07-30T18:45:03.662Z"), None),
            "New session"
        );
        assert_eq!(
            display_label(Some("Child session - 2026-07-30T18:45:03.662Z"), None),
            "Child session"
        );
        assert_eq!(display_label(Some("Generated title"), None), "Generated title");
    }

    #[test]
    fn recognizes_historical_fallback_titles() {
        assert!(is_fallback_title(None));
        assert!(is_fallback_title(Some(
            "New session - 2026-07-30T18:45:03.662Z"
        )));
        assert!(is_fallback_title(Some(
            "Child session - 2026-07-30T18:45:03.662Z"
        )));
        assert!(!is_fallback_title(Some("")));
        assert!(!is_fallback_title(Some("New session - custom")));
    }

    #[test]
    fn recognizes_only_the_fallback_associated_with_a_session() {
        assert!(is_exact_root_fallback(None, 0));
        assert!(is_exact_root_fallback(
            Some("New session - 1970-01-01T00:00:00.000Z"),
            0
        ));
        assert!(!is_exact_root_fallback(
            Some("New session - 2099-01-01T00:00:00.000Z"),
            0
        ));
        assert!(!is_exact_root_fallback(
            Some("Child session - 1970-01-01T00:00:00.000Z"),
            0
        ));
    }
}
