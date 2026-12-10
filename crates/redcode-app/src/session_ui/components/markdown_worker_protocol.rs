//! 1:1 port of `packages/session-ui/src/components/markdown-worker-protocol.ts`.

use crate::session_ui::components::markdown_stream::Block;
use serde::{Deserialize, Serialize};

pub type MarkdownToken = (String, String);

/// Projections and highlight streams keep separate per-key caches, so a disposal names the one it clears.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MarkdownWorkerLaneTarget {
    Project,
    Highlight,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum MarkdownWorkerRequest {
    Parse {
        id: u64,
        text: String,
    },
    Project {
        id: u64,
        key: String,
        text: String,
        live: bool,
    },
    Highlight {
        id: u64,
        key: String,
        text: String,
        language: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        complete: Option<bool>,
    },
    Dispose {
        target: MarkdownWorkerLaneTarget,
        key: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HighlightWorkerResponse {
    pub id: u64,
    pub key: String,
    pub language: String,
    pub reset: bool,
    pub stable: Vec<MarkdownToken>,
    pub unstable: Vec<MarkdownToken>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum MarkdownWorkerResponse {
    Parse {
        id: u64,
        html: String,
    },
    Project {
        id: u64,
        key: String,
        from: usize,
        blocks: Vec<Block>,
    },
    Highlight(HighlightWorkerResponse),
    Error {
        id: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        key: Option<String>,
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkdownWorkerState {
    pub id: u64,
    pub generation: u64,
    pub language: String,
    pub stable: Vec<MarkdownToken>,
    pub unstable: Vec<MarkdownToken>,
}

pub fn should_release_markdown_worker_state(
    complete: bool,
    latest_id: Option<u64>,
    response_id: u64,
) -> bool {
    complete && latest_id == Some(response_id)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectionBlocksDiff {
    pub from: usize,
    pub blocks: Vec<Block>,
}

/// A streamed answer keeps its settled blocks, so each projection response carries only the blocks
/// from the first one that changed since the previous response for its key.
pub fn diff_projection_blocks(previous: Option<&[Block]>, next: &[Block]) -> ProjectionBlocksDiff {
    let from = match previous {
        None => 0,
        Some(prev) => next
            .iter()
            .enumerate()
            .find(|(index, block)| prev.get(*index) != Some(*block))
            .map(|(index, _)| index)
            .unwrap_or(next.len()),
    };
    ProjectionBlocksDiff {
        from,
        blocks: next[from..].to_vec(),
    }
}

pub fn apply_projection_blocks(
    previous: Option<&[Block]>,
    from: usize,
    blocks: &[Block],
) -> Vec<Block> {
    let mut out: Vec<Block> = previous
        .map(|prev| prev[..from.min(prev.len())].to_vec())
        .unwrap_or_default();
    out.extend_from_slice(blocks);
    out
}

pub fn markdown_block_key(
    owner: &str,
    cache_key: Option<&str>,
    index: usize,
    mode: &str,
) -> String {
    match cache_key.filter(|k| !k.is_empty()) {
        Some(k) => format!("{owner}:{k}:{index}:{mode}"),
        None => format!("{owner}:block:{index}"),
    }
}

pub fn apply_markdown_worker_response(
    state: Option<&MarkdownWorkerState>,
    response: HighlightWorkerResponse,
) -> MarkdownWorkerState {
    if let Some(current) = state
        && response.id <= current.id
    {
        return current.clone();
    }
    let generation = state.map(|s| s.generation).unwrap_or(0) + u64::from(response.reset);
    let stable = if response.reset {
        response.stable
    } else {
        let mut combined = state.map(|s| s.stable.clone()).unwrap_or_default();
        combined.extend(response.stable);
        combined
    };
    MarkdownWorkerState {
        id: response.id,
        generation,
        language: response.language,
        stable,
        unstable: response.unstable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(content: &str) -> MarkdownToken {
        (content.to_owned(), String::new())
    }

    fn response(
        id: u64,
        reset: bool,
        stable: Vec<MarkdownToken>,
        unstable: Vec<MarkdownToken>,
    ) -> HighlightWorkerResponse {
        HighlightWorkerResponse {
            id,
            key: "code".to_owned(),
            language: "typescript".to_owned(),
            reset,
            stable,
            unstable,
        }
    }

    #[test]
    fn accumulates_stable_worker_tokens_and_replaces_unstable_tail() {
        let first = apply_markdown_worker_response(
            None,
            response(1, true, vec![token("one\n")], vec![token("tw")]),
        );
        let second = apply_markdown_worker_response(
            Some(&first),
            response(2, false, vec![token("two\n")], vec![token("three")]),
        );
        let stable: Vec<&str> = second.stable.iter().map(|(c, _)| c.as_str()).collect();
        let unstable: Vec<&str> = second.unstable.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(stable, vec!["one\n", "two\n"]);
        assert_eq!(unstable, vec!["three"]);
        assert_eq!(second.language, "typescript");
    }

    #[test]
    fn increments_generation_only_when_worker_resets_token_identity() {
        let first = apply_markdown_worker_response(None, response(1, true, vec![token("const")], vec![]));
        let append =
            apply_markdown_worker_response(Some(&first), response(2, false, vec![token(" x")], vec![]));
        let replacement = apply_markdown_worker_response(
            Some(&append),
            response(3, true, vec![token("let y")], vec![]),
        );
        assert_eq!([first.generation, append.generation, replacement.generation], [1, 1, 2]);
    }

    #[test]
    fn ignores_stale_worker_responses_and_resets_replacement_streams() {
        let current = MarkdownWorkerState {
            id: 2,
            generation: 1,
            language: "typescript".to_owned(),
            stable: vec![token("current")],
            unstable: vec![],
        };
        assert_eq!(
            apply_markdown_worker_response(
                Some(&current),
                response(1, false, vec![token("stale")], vec![])
            ),
            current
        );
        let replaced = apply_markdown_worker_response(
            Some(&current),
            response(3, true, vec![token("replacement")], vec![]),
        );
        let stable: Vec<&str> = replaced.stable.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(stable, vec!["replacement"]);
    }

    #[test]
    fn releases_only_latest_completed_worker_state() {
        assert!(should_release_markdown_worker_state(true, Some(4), 4));
        assert!(!should_release_markdown_worker_state(true, Some(5), 4));
        assert!(!should_release_markdown_worker_state(false, Some(4), 4));
    }

    #[test]
    fn prefixes_pending_and_dispatched_block_keys_with_component_owner() {
        assert_eq!(
            markdown_block_key("owner", Some("message"), 2, "code"),
            "owner:message:2:code"
        );
        assert_eq!(markdown_block_key("owner", None, 2, "code"), "owner:block:2");
    }
}
