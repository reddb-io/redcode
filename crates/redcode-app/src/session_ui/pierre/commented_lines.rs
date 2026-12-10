//! 1:1 port of `packages/session-ui/src/pierre/commented-lines.ts`.

use crate::session_ui::pierre::diff_selection::{
    DiffRootSnapshot, DiffSelectionSide, SelectedLineRange, diff_line_index, diff_row_index,
};

pub type CommentSide = DiffSelectionSide;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnnotationNode {
    pub line_annotation: Option<String>,
    pub comment_selected: bool,
}

fn annotation_index(node: &AnnotationNode) -> Option<usize> {
    node.line_annotation
        .as_deref()?
        .split(',')
        .nth(1)?
        .trim()
        .parse::<usize>()
        .ok()
}

/// Computes which row indices and annotations should be marked `data-comment-selected` for diff views.
pub fn mark_commented_diff_lines(
    root: &DiffRootSnapshot,
    annotations: &mut [AnnotationNode],
    ranges: &[SelectedLineRange],
) -> Vec<bool> {
    for annotation in annotations.iter_mut() {
        annotation.comment_selected = false;
    }
    let mut row_selected = vec![false; root.rows.len()];
    if root.rows.is_empty() {
        return row_selected;
    }

    let split = root.split;
    for range in ranges {
        let Some(start) = diff_row_index(root, split, range.start, range.side) else {
            continue;
        };
        let same =
            range.end == range.start && (range.end_side.is_none() || range.end_side == range.side);
        let end = if same {
            Some(start)
        } else {
            diff_row_index(root, split, range.end, range.end_side.or(range.side))
        };
        let Some(end) = end else {
            continue;
        };

        let first = start.min(end);
        let last = start.max(end);

        for (i, row) in root.rows.iter().enumerate() {
            if let Some(idx) = diff_line_index(split, row)
                && (first..=last).contains(&idx)
            {
                row_selected[i] = true;
            }
        }

        for annotation in annotations.iter_mut() {
            if let Some(idx) = annotation_index(annotation)
                && (first..=last).contains(&idx)
            {
                annotation.comment_selected = true;
            }
        }
    }

    row_selected
}

/// Computes which 1-based file line numbers and annotations should be marked `data-comment-selected`.
pub fn mark_commented_file_lines(
    annotations: &mut [AnnotationNode],
    ranges: &[SelectedLineRange],
) -> Vec<usize> {
    for annotation in annotations.iter_mut() {
        annotation.comment_selected = false;
    }
    let mut marked_lines = Vec::new();

    for range in ranges {
        let start = range.start.min(range.end).max(1);
        let end = range.start.max(range.end);
        for line in start..=end {
            if !marked_lines.contains(&line) {
                marked_lines.push(line);
            }
        }
        for annotation in annotations.iter_mut() {
            if let Some(line) = annotation_index(annotation)
                && (start..=end).contains(&line)
            {
                annotation.comment_selected = true;
            }
        }
    }

    marked_lines
}
