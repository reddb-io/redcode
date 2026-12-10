//! 1:1 port of `packages/gui-extensions/src/microsoft-office/sheet-cells.ts`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellAddr {
    pub row: usize,
    pub col: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellRange {
    pub top: usize,
    pub left: usize,
    pub bottom: usize,
    pub right: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Selection {
    pub anchor: CellAddr,
    pub focus: CellAddr,
}

pub fn selection_at(cell: CellAddr) -> Selection {
    Selection {
        anchor: cell,
        focus: cell,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum XlsxAnchor {
    Cell { a1: String },
    Range { a1: String },
    Other,
}

/// The sheet's last cell, zero-based: row 1,048,576 in column XFD.
pub const LAST_CELL: CellAddr = CellAddr {
    row: 1_048_575,
    col: 16_383,
};

/// A column's letters, such as "A", "Z" or "AA".
pub fn column_name(index: usize) -> String {
    let prefix = if index < 26 {
        String::new()
    } else {
        column_name(index / 26 - 1)
    };
    let letter = (b'A' + (index % 26) as u8) as char;
    format!("{prefix}{letter}")
}

/// The cells an export anchor names: one range for a cell or range anchor, none for any other kind.
pub fn anchor_range(anchor: &XlsxAnchor) -> Vec<CellRange> {
    let a1 = match anchor {
        XlsxAnchor::Cell { a1 } | XlsxAnchor::Range { a1 } => a1,
        XlsxAnchor::Other => return Vec::new(),
    };
    parse_range(a1).into_iter().collect()
}

fn column_index(letters: &str) -> Option<usize> {
    if letters.is_empty() || letters.len() > 3 || !letters.bytes().all(|b| b.is_ascii_alphabetic())
    {
        return None;
    }
    let total = letters.bytes().fold(0usize, |acc, b| {
        acc * 26 + ((b.to_ascii_uppercase() - b'A') as usize + 1)
    });
    total.checked_sub(1)
}

fn parse_cell(a1: &str) -> Option<CellAddr> {
    let s = a1.strip_prefix('$').unwrap_or(a1);
    let letter_end = s
        .bytes()
        .take_while(|b| b.is_ascii_alphabetic())
        .count();
    if letter_end == 0 || letter_end > 3 {
        return None;
    }
    let col = column_index(&s[..letter_end])?;
    let rest = &s[letter_end..];
    let digits = rest.strip_prefix('$').unwrap_or(rest);
    if digits.is_empty()
        || digits.starts_with('0')
        || !digits.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let row_1based: usize = digits.parse().ok()?;
    let row = row_1based.checked_sub(1)?;
    if col > LAST_CELL.col || row > LAST_CELL.row {
        return None;
    }
    Some(CellAddr { row, col })
}

/// An A1 cell or range, such as "B2" or "A1:F20"; None for anything else.
pub fn parse_range(a1: &str) -> Option<CellRange> {
    let corners: Vec<&str> = a1.split(':').collect();
    let first = parse_cell(corners.first().copied().unwrap_or(""))?;
    let last = if corners.len() == 1 {
        first
    } else if corners.len() == 2 {
        parse_cell(corners[1])?
    } else {
        return None;
    };

    Some(CellRange {
        top: first.row.min(last.row),
        left: first.col.min(last.col),
        bottom: first.row.max(last.row),
        right: first.col.max(last.col),
    })
}

fn overlaps(a: CellRange, b: CellRange) -> bool {
    a.left <= b.right && a.right >= b.left && a.top <= b.bottom && a.bottom >= b.top
}

/// Grows a range until it covers every merged cell it touches, as Excel selects.
pub fn cover_merges(range: CellRange, merges: &[CellRange]) -> CellRange {
    let grown = merges.iter().fold(range, |current, &merge| {
        if overlaps(current, merge) {
            CellRange {
                top: current.top.min(merge.top),
                left: current.left.min(merge.left),
                bottom: current.bottom.max(merge.bottom),
                right: current.right.max(merge.right),
            }
        } else {
            current
        }
    });
    if grown == range {
        grown
    } else {
        cover_merges(grown, merges)
    }
}

fn collapsed(selection: Selection) -> bool {
    selection.anchor == selection.focus
}

fn past(from: usize, to: usize, low: usize, high: usize) -> isize {
    if to > from {
        high as isize + 1
    } else if to < from {
        low as isize - 1
    } else {
        from as isize
    }
}

/// Moves a collapsed selection the way Excel moves its active cell around merged cells.
pub fn settle_merges(previous: Selection, next: Selection, merges: &[CellRange]) -> Selection {
    if !collapsed(next) {
        return next;
    }
    let Some(&merge) = merges.iter().find(|&&c| contains(c, next.focus)) else {
        return next;
    };
    if !collapsed(previous) || !contains(merge, previous.focus) {
        return selection_at(CellAddr {
            row: merge.top,
            col: merge.left,
        });
    }

    let cell = CellAddr {
        row: past(previous.focus.row, next.focus.row, merge.top, merge.bottom)
            .clamp(0, LAST_CELL.row as isize) as usize,
        col: past(previous.focus.col, next.focus.col, merge.left, merge.right)
            .clamp(0, LAST_CELL.col as isize) as usize,
    };

    let landed = merges.iter().find(|&&c| contains(c, cell));
    selection_at(match landed {
        Some(m) => CellAddr {
            row: m.top,
            col: m.left,
        },
        None => cell,
    })
}

/// A run of hidden rows or columns, zero-based and inclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Rows,
    Columns,
}

/// Hidden row spans such as "5:7", or column spans such as "C:D", as the export lists them.
pub fn parse_spans(spans: &[&str], axis: Axis) -> Vec<Span> {
    spans
        .iter()
        .filter_map(|span| {
            let mut parts = span.split(':');
            let first = parts.next().unwrap_or("");
            let last = parts.next().unwrap_or(first);
            let (start, end) = match axis {
                Axis::Rows => {
                    let s: usize = first.parse().ok()?;
                    let e: usize = last.parse().ok()?;
                    (s.checked_sub(1)?, e.checked_sub(1)?)
                }
                Axis::Columns => (column_index(first)?, column_index(last)?),
            };
            (end >= start).then_some(Span { start, end })
        })
        .collect()
}

fn clear(from: usize, to: usize, spans: &[Span], last: usize) -> usize {
    let Some(span) = spans.iter().find(|s| to >= s.start && to <= s.end) else {
        return to;
    };
    if to == from {
        return to;
    }
    let next = if to > from {
        span.end as isize + 1
    } else {
        span.start as isize - 1
    };
    if next < 0 || next > last as isize {
        return from;
    }
    clear(from, next as usize, spans, last)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HiddenSpans {
    pub rows: Vec<Span>,
    pub columns: Vec<Span>,
}

/// Moves a selection's focus off hidden rows and columns, on in the direction it moved.
pub fn skip_hidden(from: CellAddr, selection: Selection, hidden: &HiddenSpans) -> Selection {
    let focus = CellAddr {
        row: clear(from.row, selection.focus.row, &hidden.rows, LAST_CELL.row),
        col: clear(from.col, selection.focus.col, &hidden.columns, LAST_CELL.col),
    };
    if focus == selection.focus {
        return selection;
    }
    if collapsed(selection) {
        return selection_at(focus);
    }
    Selection {
        anchor: selection.anchor,
        focus,
    }
}

/// Whether a row or column lies in one of the hidden spans.
pub fn hidden_at(spans: &[Span], index: usize) -> bool {
    spans.iter().any(|span| index >= span.start && index <= span.end)
}

/// Runs an engine call that may fail on input it cannot take, returning None on error.
pub fn attempt<T, E>(run: impl FnOnce() -> Result<T, E>) -> Option<T> {
    run().ok()
}

/// Whether a range holds a cell.
pub fn contains(range: CellRange, cell: CellAddr) -> bool {
    cell.row >= range.top
        && cell.row <= range.bottom
        && cell.col >= range.left
        && cell.col <= range.right
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_columns_as_excel_does_up_to_the_last_one() {
        let got: Vec<String> = [0, 1, 25, 26, 27, 51, 52, 701, 702, LAST_CELL.col]
            .into_iter()
            .map(column_name)
            .collect();
        assert_eq!(
            got,
            vec!["A", "B", "Z", "AA", "AB", "AZ", "BA", "ZZ", "AAA", "XFD"]
        );
    }

    #[test]
    fn reads_cells_and_ranges_absolute_or_not_in_either_corner_order() {
        assert_eq!(
            parse_range("B2"),
            Some(CellRange {
                top: 1,
                left: 1,
                bottom: 1,
                right: 1
            })
        );
        assert_eq!(
            parse_range("A1:F20"),
            Some(CellRange {
                top: 0,
                left: 0,
                bottom: 19,
                right: 5
            })
        );
        assert_eq!(
            parse_range("$F$20:a1"),
            Some(CellRange {
                top: 0,
                left: 0,
                bottom: 19,
                right: 5
            })
        );
        assert_eq!(
            parse_range("XFD1048576"),
            Some(CellRange {
                top: LAST_CELL.row,
                left: LAST_CELL.col,
                bottom: LAST_CELL.row,
                right: LAST_CELL.col
            })
        );
    }

    #[test]
    fn rejects_anything_else_including_cells_past_the_sheet() {
        for bad in ["", "A0", "1A", "XFE1", "A1048577", "A1:", "Sheet1!A1"] {
            assert_eq!(parse_range(bad), None, "expected None for {bad:?}");
        }
    }

    #[test]
    fn reads_hidden_row_and_column_spans_and_drops_malformed_ones() {
        assert_eq!(
            parse_spans(&["5:7", "10", "0:1", "9:8", "x"], Axis::Rows),
            vec![Span { start: 4, end: 6 }, Span { start: 9, end: 9 }]
        );
        assert_eq!(
            parse_spans(&["C:D", "AA", "D:C", "1:2"], Axis::Columns),
            vec![Span { start: 2, end: 3 }, Span { start: 26, end: 26 }]
        );
    }

    #[test]
    fn tells_whether_an_index_lies_in_a_span_ends_included() {
        let spans = [Span { start: 2, end: 4 }];
        let got: Vec<bool> = [1, 2, 3, 4, 5]
            .into_iter()
            .map(|i| hidden_at(&spans, i))
            .collect();
        assert_eq!(got, vec![false, true, true, true, false]);
    }

    #[test]
    fn grows_a_range_over_every_merge_it_touches() {
        let merges = [
            CellRange {
                top: 1,
                left: 2,
                bottom: 4,
                right: 3,
            },
            CellRange {
                top: 0,
                left: 1,
                bottom: 1,
                right: 2,
            },
            CellRange {
                top: 10,
                left: 10,
                bottom: 11,
                right: 11,
            },
        ];
        assert_eq!(
            cover_merges(
                CellRange {
                    top: 0,
                    left: 0,
                    bottom: 0,
                    right: 1
                },
                &merges
            ),
            CellRange {
                top: 0,
                left: 0,
                bottom: 4,
                right: 3
            }
        );
        assert_eq!(
            cover_merges(
                CellRange {
                    top: 6,
                    left: 6,
                    bottom: 7,
                    right: 7
                },
                &merges
            ),
            CellRange {
                top: 6,
                left: 6,
                bottom: 7,
                right: 7
            }
        );
    }

    #[test]
    fn settle_merges_handles_entry_exit_and_clear_ranges() {
        let merges = [CellRange {
            top: 2,
            left: 2,
            bottom: 4,
            right: 3,
        }];
        assert_eq!(
            settle_merges(
                selection_at(CellAddr { row: 1, col: 3 }),
                selection_at(CellAddr { row: 2, col: 3 }),
                &merges
            ),
            selection_at(CellAddr { row: 2, col: 2 })
        );
        assert_eq!(
            settle_merges(
                selection_at(CellAddr { row: 2, col: 2 }),
                selection_at(CellAddr { row: 3, col: 2 }),
                &merges
            ),
            selection_at(CellAddr { row: 5, col: 2 })
        );
        assert_eq!(
            settle_merges(
                selection_at(CellAddr { row: 2, col: 2 }),
                selection_at(CellAddr { row: 2, col: 1 }),
                &merges
            ),
            selection_at(CellAddr { row: 2, col: 1 })
        );
        assert_eq!(
            settle_merges(
                selection_at(CellAddr { row: 2, col: 2 }),
                selection_at(CellAddr { row: 2, col: 3 }),
                &merges
            ),
            selection_at(CellAddr { row: 2, col: 4 })
        );
        let range = Selection {
            anchor: CellAddr { row: 0, col: 0 },
            focus: CellAddr { row: 3, col: 3 },
        };
        let clear = selection_at(CellAddr { row: 8, col: 8 });
        assert_eq!(
            settle_merges(selection_at(CellAddr { row: 0, col: 0 }), range, &merges),
            range
        );
        assert_eq!(
            settle_merges(selection_at(CellAddr { row: 7, col: 8 }), clear, &merges),
            clear
        );
    }

    #[test]
    fn skip_hidden_moves_past_hidden_spans_and_respects_boundaries() {
        let hidden = HiddenSpans {
            rows: vec![Span { start: 2, end: 3 }],
            columns: vec![Span { start: 0, end: 1 }],
        };
        assert_eq!(
            skip_hidden(
                CellAddr { row: 1, col: 4 },
                selection_at(CellAddr { row: 2, col: 4 }),
                &hidden
            ),
            selection_at(CellAddr { row: 4, col: 4 })
        );
        assert_eq!(
            skip_hidden(
                CellAddr { row: 4, col: 4 },
                selection_at(CellAddr { row: 3, col: 4 }),
                &hidden
            ),
            selection_at(CellAddr { row: 1, col: 4 })
        );
        assert_eq!(
            skip_hidden(
                CellAddr { row: 0, col: 2 },
                selection_at(CellAddr { row: 0, col: 1 }),
                &hidden
            ),
            selection_at(CellAddr { row: 0, col: 2 })
        );
        let range = Selection {
            anchor: CellAddr { row: 0, col: 4 },
            focus: CellAddr { row: 2, col: 4 },
        };
        let clear = selection_at(CellAddr { row: 6, col: 6 });
        assert_eq!(
            skip_hidden(CellAddr { row: 1, col: 4 }, range, &hidden),
            Selection {
                anchor: CellAddr { row: 0, col: 4 },
                focus: CellAddr { row: 4, col: 4 }
            }
        );
        assert_eq!(
            skip_hidden(CellAddr { row: 5, col: 6 }, clear, &hidden),
            clear
        );
    }
}
