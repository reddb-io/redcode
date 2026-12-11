//! 1:1 port of `packages/app/src/new-session/layout.ts`.

/// Allows the prompt to extend 80px beyond each side of the 720px wordmark.
pub const NEW_SESSION_CONTENT_WIDTH: &str = "w-full max-w-[880px] px-0";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_new_session_content_width_token() {
        assert_eq!(NEW_SESSION_CONTENT_WIDTH, "w-full max-w-[880px] px-0");
        assert!(NEW_SESSION_CONTENT_WIDTH.contains("max-w-[880px]"));
    }
}
