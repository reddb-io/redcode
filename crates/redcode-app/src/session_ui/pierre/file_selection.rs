//! 1:1 port of `packages/session-ui/src/pierre/file-selection.ts`.

use crate::session_ui::pierre::diff_selection::{DiffSelectionSide, SelectedLineRange};

/// Host-independent DOM node view for file/diff line selection queries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectionNodeInfo {
    pub is_element: bool,
    pub in_root: bool,
    pub line: Option<usize>,
    pub alt_line: Option<usize>,
    pub has_code_ancestor: bool,
    pub code_has_deletions_attr: bool,
}

pub fn find_element(node: Option<&SelectionNodeInfo>) -> Option<&SelectionNodeInfo> {
    node.filter(|n| n.is_element || n.line.is_some() || n.alt_line.is_some() || n.has_code_ancestor)
}

pub fn find_file_line_number(node: Option<&SelectionNodeInfo>) -> Option<usize> {
    find_element(node)?.line
}

pub fn find_diff_line_number(node: Option<&SelectionNodeInfo>) -> Option<usize> {
    let el = find_element(node)?;
    el.line.or(el.alt_line)
}

pub fn find_code_selection_side(node: Option<&SelectionNodeInfo>) -> Option<DiffSelectionSide> {
    let el = find_element(node)?;
    if !el.has_code_ancestor {
        return None;
    }
    if el.code_has_deletions_attr {
        Some(DiffSelectionSide::Deletions)
    } else {
        Some(DiffSelectionSide::Additions)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShadowSelectionInput<'a> {
    pub is_collapsed: bool,
    pub start_node: Option<&'a SelectionNodeInfo>,
    pub end_node: Option<&'a SelectionNodeInfo>,
    pub preserved_text: Option<String>,
    pub preserve_text_selection: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShadowLineSelection {
    pub range: SelectedLineRange,
    pub text: Option<String>,
}

pub fn read_shadow_line_selection<FL, FS>(
    input: &ShadowSelectionInput<'_>,
    line_for_node: FL,
    side_for_node: Option<FS>,
) -> Option<ShadowLineSelection>
where
    FL: Fn(Option<&SelectionNodeInfo>) -> Option<usize>,
    FS: Fn(Option<&SelectionNodeInfo>) -> Option<DiffSelectionSide>,
{
    if input.is_collapsed {
        return None;
    }
    let start_node = input.start_node?;
    let end_node = input.end_node?;
    if !start_node.in_root || !end_node.in_root {
        return None;
    }

    let start = line_for_node(Some(start_node))?;
    let end = line_for_node(Some(end_node))?;

    let start_side = side_for_node
        .as_ref()
        .and_then(|f| f(Some(start_node)));
    let end_side = side_for_node.as_ref().and_then(|f| f(Some(end_node)));
    let side = start_side.or(end_side);
    let resolved_end_side = match (side, end_side) {
        (Some(s), Some(e)) if e != s => Some(e),
        _ => None,
    };

    Some(ShadowLineSelection {
        range: SelectedLineRange {
            start,
            end,
            side,
            end_side: resolved_end_side,
        },
        text: if input.preserve_text_selection {
            input.preserved_text.clone()
        } else {
            None
        },
    })
}
