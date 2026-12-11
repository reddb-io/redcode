//! 1:1 port of `packages/app/src/providers/catalog/ids.ts`.

/// The integration that connects an OpenAI-compatible endpoint, including local servers.
pub const OPENAI_COMPATIBLE: &str = "openai-compatible";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_openai_compatible_integration_id() {
        assert_eq!(OPENAI_COMPATIBLE, "openai-compatible");
    }
}
