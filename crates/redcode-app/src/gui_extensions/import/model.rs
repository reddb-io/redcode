//! 1:1 port of `packages/gui-extensions/src/import/model.ts`.

use serde_json::Value;

/// The session a conflict names when the server reports the session as already imported.
pub fn existing_session(error: &Value) -> Option<String> {
    let obj = error.as_object()?;
    if obj.get("name").and_then(Value::as_str) != Some("ConflictError") {
        return None;
    }
    obj.get("resource").and_then(Value::as_str).map(str::to_string)
}

/// Whether an import failed because the session's recorded folder does not exist on the server's machine.
pub fn missing_directory(error: &Value) -> bool {
    error
        .as_object()
        .and_then(|obj| obj.get("name"))
        .and_then(Value::as_str)
        == Some("LocationNotFoundError")
}

const UNITS: [(&str, i64); 5] = [
    ("year", 365 * 86_400_000),
    ("month", 30 * 86_400_000),
    ("day", 86_400_000),
    ("hour", 3_600_000),
    ("minute", 60_000),
];

/// How long before `now` a time was, in the locale's words, such as "5 minutes ago" or "yesterday".
pub fn ago(time: i64, now: i64, _locale: &str) -> String {
    let elapsed = (now - time).max(0);
    let Some((unit, step)) = UNITS.iter().copied().find(|(_, step)| elapsed >= *step) else {
        return "now".to_string();
    };
    let count = elapsed / step;
    match (unit, count) {
        ("year", 1) => "last year".to_string(),
        ("year", n) => format!("{n} years ago"),
        ("month", 1) => "last month".to_string(),
        ("month", n) => format!("{n} months ago"),
        ("day", 1) => "yesterday".to_string(),
        ("day", n) => format!("{n} days ago"),
        ("hour", 1) => "1 hour ago".to_string(),
        ("hour", n) => format!("{n} hours ago"),
        ("minute", 1) => "1 minute ago".to_string(),
        ("minute", n) => format!("{n} minutes ago"),
        _ => "now".to_string(),
    }
}

/// A folder short enough for a list row: its last two segments after an ellipsis when it has more.
pub fn short_folder(directory: &str) -> String {
    let segments: Vec<&str> = directory
        .split(['\\', '/'])
        .filter(|s| !s.is_empty())
        .collect();

    if segments.len() <= 2 {
        return directory.to_string();
    }

    let len = segments.len();
    format!("…/{}/{}", segments[len - 2], segments[len - 1])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_conflict_names_the_session_imported_earlier() {
        let error = json!({
            "name": "ConflictError",
            "_tag": "ConflictError",
            "message": "Session already imported: ses_1",
            "resource": "ses_1"
        });

        assert_eq!(existing_session(&error).as_deref(), Some("ses_1"));
        assert!(!missing_directory(&error));
    }

    #[test]
    fn other_failures_name_no_session() {
        assert_eq!(
            existing_session(&json!({ "name": "ConflictError", "message": "Busy" })),
            None
        );
        assert_eq!(
            existing_session(&json!({
                "name": "SessionNotFoundError",
                "message": "Gone",
                "resource": "ses_1"
            })),
            None
        );
        assert_eq!(existing_session(&json!("ConflictError")), None);
    }

    #[test]
    fn a_missing_folder_is_told_apart() {
        assert!(missing_directory(&json!({
            "name": "LocationNotFoundError",
            "message": "The session's directory…"
        })));
        assert!(!missing_directory(&json!({
            "name": "Error",
            "message": "Failed"
        })));
    }

    #[test]
    fn words_the_update_time_relative_to_now() {
        let now: i64 = 1_791_547_200_000;
        assert_eq!(ago(now - 10_000, now, "en"), "now");
        assert_eq!(ago(now - 5 * 60_000, now, "en"), "5 minutes ago");
        assert_eq!(ago(now - 3 * 3_600_000, now, "en"), "3 hours ago");
        assert_eq!(ago(now - 86_400_000, now, "en"), "yesterday");
        assert_eq!(ago(now - 40 * 86_400_000, now, "en"), "last month");
        // A clock behind the server never reads as the future.
        assert_eq!(ago(now + 60_000, now, "en"), "now");
    }

    #[test]
    fn shortens_folders_to_their_last_two_segments() {
        assert_eq!(short_folder("/Users/kit/code/redcode"), "…/code/redcode");
        assert_eq!(
            short_folder("C:\\Users\\kit\\code\\redcode"),
            "…/code/redcode"
        );
        assert_eq!(short_folder("/srv/app"), "/srv/app");
    }
}
