//! 1:1 port of `packages/app/src/session/search.ts`.

/// Returns `true` when `value` matches the wire shape of a session identifier
/// (starts with `"ses_"` and exceeds 20 UTF-16 code units, matching JS `value.length > 20`).
pub fn looks_like_session_id(value: &str) -> bool {
    value.encode_utf16().count() > 20 && value.starts_with("ses_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_valid_session_ids_and_rejects_short_or_wrong_prefix() {
        assert!(looks_like_session_id("ses_12345678901234567"));
        assert!(looks_like_session_id("ses_01JXYZABCDEF1234567890"));
        assert!(!looks_like_session_id("ses_1234567890123456")); // length 20
        assert!(!looks_like_session_id("ses_short"));
        assert!(!looks_like_session_id("msg_12345678901234567890"));
        assert!(!looks_like_session_id(""));
        assert!(!looks_like_session_id(" ses_12345678901234567890"));
    }

    #[test]
    fn counts_utf16_code_units_like_javascript_string_length() {
        // "ses_" (4) + 8 supplementary-plane emojis (16 UTF-16 units) = 20 -> false
        let exact_twenty = format!("ses_{}", "😀".repeat(8));
        assert_eq!(exact_twenty.encode_utf16().count(), 20);
        assert!(!looks_like_session_id(&exact_twenty));

        // "ses_" (4) + 9 supplementary-plane emojis (18 UTF-16 units) = 22 -> true
        let over_twenty = format!("ses_{}", "😀".repeat(9));
        assert_eq!(over_twenty.encode_utf16().count(), 22);
        assert!(looks_like_session_id(&over_twenty));
    }
}
