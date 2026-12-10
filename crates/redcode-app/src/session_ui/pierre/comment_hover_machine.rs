//! 1:1 port of `packages/session-ui/src/pierre/comment-hover-machine.ts`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HoverCommentSide {
    Additions,
    Deletions,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HoverCommentLine {
    pub line_number: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<HoverCommentSide>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum HoverCommentState {
    Tracking { line: Option<HoverCommentLine> },
    Disposed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoverCommentSync {
    pub line_number: Option<u32>,
    pub side: Option<HoverCommentSide>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoverCommentEvent {
    HoverSynced(HoverCommentSync),
    Disposed,
}

pub const INITIAL_HOVER_COMMENT_STATE: HoverCommentState =
    HoverCommentState::Tracking { line: None };
pub const DISPOSED_HOVER_COMMENT_STATE: HoverCommentState = HoverCommentState::Disposed;

pub fn transition_hover_comment(
    state: HoverCommentState,
    event: HoverCommentEvent,
) -> HoverCommentState {
    let HoverCommentState::Tracking { line } = state else {
        return state;
    };
    match event {
        HoverCommentEvent::Disposed => DISPOSED_HOVER_COMMENT_STATE,
        HoverCommentEvent::HoverSynced(sync) => {
            let Some(line_number) = sync.line_number else {
                return state;
            };
            if let Some(current) = line
                && current.line_number == line_number
                && current.side == sync.side
            {
                return state;
            }
            HoverCommentState::Tracking {
                line: Some(HoverCommentLine {
                    line_number,
                    side: sync.side,
                }),
            }
        }
    }
}

pub const fn select_hover_active(state: HoverCommentState) -> bool {
    !matches!(state, HoverCommentState::Disposed)
}

pub const fn select_hover_line(state: HoverCommentState) -> Option<HoverCommentLine> {
    match state {
        HoverCommentState::Disposed => None,
        HoverCommentState::Tracking { line } => line,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hover(line_number: Option<u32>, side: Option<HoverCommentSide>) -> HoverCommentEvent {
        HoverCommentEvent::HoverSynced(HoverCommentSync { line_number, side })
    }

    #[test]
    fn keeps_last_hovered_line_until_disposed() {
        let hovered = transition_hover_comment(
            INITIAL_HOVER_COMMENT_STATE,
            hover(Some(12), Some(HoverCommentSide::Additions)),
        );
        assert_eq!(transition_hover_comment(hovered, hover(None, None)), hovered);
        assert_eq!(
            select_hover_line(hovered),
            Some(HoverCommentLine {
                line_number: 12,
                side: Some(HoverCommentSide::Additions),
            })
        );

        let disposed = transition_hover_comment(hovered, HoverCommentEvent::Disposed);
        assert_eq!(disposed, DISPOSED_HOVER_COMMENT_STATE);
        assert!(!select_hover_active(disposed));
        assert_eq!(select_hover_line(disposed), None);
        assert_eq!(
            transition_hover_comment(disposed, hover(Some(3), None)),
            disposed
        );
    }

    #[test]
    fn keeps_identity_when_hover_is_unchanged() {
        let hovered = transition_hover_comment(
            INITIAL_HOVER_COMMENT_STATE,
            hover(Some(7), Some(HoverCommentSide::Deletions)),
        );
        assert_eq!(
            transition_hover_comment(hovered, hover(Some(7), Some(HoverCommentSide::Deletions))),
            hovered
        );
    }
}
