//! 1:1 port of `packages/session-ui/src/components/markdown-code-state.ts`.

use crate::session_ui::components::markdown_worker_protocol::MarkdownToken;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderedCodeState {
    pub language: String,
    pub generation: u64,
    pub stable_count: usize,
    pub unstable: Vec<MarkdownToken>,
    pub raw: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NextCodeState<'a> {
    pub language: &'a str,
    pub generation: u64,
    pub stable_count: usize,
    pub raw: &'a str,
}

pub fn should_reset_code_tokens(
    previous: Option<&RenderedCodeState>,
    next: NextCodeState<'_>,
) -> bool {
    let Some(previous) = previous else {
        return true;
    };
    previous.language != next.language
        || previous.generation != next.generation
        || next.stable_count < previous.stable_count
        || !next.raw.starts_with(&previous.raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn previous() -> RenderedCodeState {
        RenderedCodeState {
            language: "ts".to_owned(),
            generation: 1,
            stable_count: 3,
            unstable: vec![],
            raw: "```ts\nconst x = 1\n```".to_owned(),
        }
    }

    #[test]
    fn resets_tokens_for_non_prefix_replacement_with_same_generation_and_count() {
        let prev = previous();
        assert!(should_reset_code_tokens(
            Some(&prev),
            NextCodeState {
                language: "ts",
                generation: 1,
                stable_count: 3,
                raw: "```ts\nlet y = 2\n```",
            }
        ));
    }

    #[test]
    fn retains_tokens_for_append_only_streaming_update() {
        let prev = previous();
        let next_raw = format!("{}\nmore", prev.raw);
        assert!(!should_reset_code_tokens(
            Some(&prev),
            NextCodeState {
                language: "ts",
                generation: 1,
                stable_count: 4,
                raw: &next_raw,
            }
        ));
    }
}
