//! 1:1 port of `packages/session-ui/src/pierre/diff-selection.ts`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffSelectionSide {
    Additions,
    Deletions,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectedLineRange {
    pub start: usize,
    pub end: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<DiffSelectionSide>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_side: Option<DiffSelectionSide>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiffRowNode {
    pub line: Option<usize>,
    pub alt_line: Option<usize>,
    pub line_type: Option<String>,
    pub line_index: Option<String>,
    pub code_deletions: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiffRootSnapshot {
    pub split: bool,
    pub rows: Vec<DiffRowNode>,
}

pub fn find_diff_side(node: &DiffRowNode) -> DiffSelectionSide {
    if let Some(line_type) = node.line_type.as_deref() {
        if line_type == "change-deletion" {
            return DiffSelectionSide::Deletions;
        }
        if line_type == "change-addition" || line_type == "change-additions" {
            return DiffSelectionSide::Additions;
        }
    }
    if node.code_deletions {
        DiffSelectionSide::Deletions
    } else {
        DiffSelectionSide::Additions
    }
}

pub fn diff_line_index(split: bool, node: &DiffRowNode) -> Option<usize> {
    let raw = node.line_index.as_deref().filter(|s| !s.is_empty())?;
    let values: Vec<usize> = raw
        .split(',')
        .filter_map(|x| x.trim().parse::<usize>().ok())
        .collect();
    if values.is_empty() {
        return None;
    }
    if !split {
        return Some(values[0]);
    }
    if values.len() == 2 {
        return Some(values[1]);
    }
    Some(values[0])
}

pub fn diff_row_index(
    root: &DiffRootSnapshot,
    split: bool,
    line: usize,
    side: Option<DiffSelectionSide>,
) -> Option<usize> {
    let rows: Vec<&DiffRowNode> = root
        .rows
        .iter()
        .filter(|row| row.line == Some(line) || row.alt_line == Some(line))
        .collect();
    if rows.is_empty() {
        return None;
    }
    let target = side.unwrap_or(DiffSelectionSide::Additions);
    for row in rows {
        if find_diff_side(row) == target {
            return diff_line_index(split, row);
        }
        if row.alt_line == Some(line) {
            return diff_line_index(split, row);
        }
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffSelectionFix {
    /// Diff root unavailable or no lines rendered yet (`undefined` in TS).
    Unresolved,
    /// Selection cleared / stale against rendered rows (`null` in TS).
    Cleared,
    /// Valid (possibly swapped) selection range.
    Resolved(SelectedLineRange),
}

pub fn fix_diff_selection(
    root: Option<&DiffRootSnapshot>,
    range: Option<SelectedLineRange>,
) -> DiffSelectionFix {
    let Some(range) = range else {
        return DiffSelectionFix::Cleared;
    };
    let Some(root) = root else {
        return DiffSelectionFix::Unresolved;
    };
    let split = root.split;
    let start = diff_row_index(root, split, range.start, range.side);
    let end = diff_row_index(root, split, range.end, range.end_side.or(range.side));

    let (Some(start), Some(end)) = (start, end) else {
        let has_any_line = root
            .rows
            .iter()
            .any(|r| r.line.is_some() || r.alt_line.is_some());
        if !has_any_line {
            return DiffSelectionFix::Unresolved;
        }
        return DiffSelectionFix::Cleared;
    };

    if start <= end {
        return DiffSelectionFix::Resolved(range);
    }

    let side = range.end_side.or(range.side);
    let swapped = SelectedLineRange {
        start: range.end,
        end: range.start,
        side,
        end_side: if range.end_side.is_some() && range.side.is_some() {
            range.side
        } else {
            None
        },
    };
    DiffSelectionFix::Resolved(swapped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swaps_inverted_diff_selection_rows() {
        let root = DiffRootSnapshot {
            split: false,
            rows: vec![
                DiffRowNode {
                    line: Some(10),
                    alt_line: None,
                    line_type: Some("change-deletion".into()),
                    line_index: Some("1".into()),
                    code_deletions: true,
                },
                DiffRowNode {
                    line: Some(5),
                    alt_line: None,
                    line_type: Some("change-addition".into()),
                    line_index: Some("2".into()),
                    code_deletions: false,
                },
            ],
        };
        let DiffSelectionFix::Resolved(fixed) = fix_diff_selection(
            Some(&root),
            Some(SelectedLineRange {
                start: 5,
                end: 10,
                side: Some(DiffSelectionSide::Additions),
                end_side: Some(DiffSelectionSide::Deletions),
            }),
        ) else {
            panic!("expected Resolved");
        };
        assert_eq!(fixed.start, 10);
        assert_eq!(fixed.end, 5);
        assert_eq!(fixed.side, Some(DiffSelectionSide::Deletions));
        assert_eq!(fixed.end_side, Some(DiffSelectionSide::Additions));
    }
}
