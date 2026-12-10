//! 1:1 port of `packages/app/src/session/message-id-from-hash.ts`.

pub fn message_id_from_hash(hash: &str) -> Option<String> {
    let value = hash.strip_prefix('#').unwrap_or(hash);
    let rest = value.strip_prefix("message-")?;
    if rest.is_empty() {
        None
    } else {
        Some(rest.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_message_id_from_url_hash() {
        assert_eq!(
            message_id_from_hash("#message-msg_123").as_deref(),
            Some("msg_123")
        );
        assert_eq!(
            message_id_from_hash("message-msg_abc").as_deref(),
            Some("msg_abc")
        );
        assert_eq!(message_id_from_hash("#message-"), None);
        assert_eq!(message_id_from_hash("#other"), None);
    }
}
