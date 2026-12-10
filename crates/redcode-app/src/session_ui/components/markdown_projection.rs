//! 1:1 port of `packages/session-ui/src/components/markdown-projection.ts`.

use crate::session_ui::components::markdown_stream::{Block, BlockMode, Projection};

pub fn completed_projection(text: &str) -> Projection {
    Projection {
        text: text.to_owned(),
        blocks: vec![Block {
            raw: text.to_owned(),
            src: text.to_owned(),
            mode: BlockMode::Full,
            language: None,
            complete: None,
        }],
    }
}

pub fn can_reuse_pending_block(current: Option<(BlockMode, &str)>, next: &Block) -> bool {
    let Some((mode, raw)) = current else {
        return false;
    };
    if mode != next.mode {
        return false;
    }
    if matches!(next.mode, BlockMode::Code | BlockMode::Live) {
        return next.raw.starts_with(raw);
    }
    raw == next.raw
}
