//! 1:1 port of `packages/session-ui/src/pierre/selection-bridge.ts`.

use crate::session_ui::pierre::diff_selection::{DiffSelectionSide, SelectedLineRange};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerMode {
    None,
    Text,
    Numbers,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineSpan {
    pub start: usize,
    pub end: usize,
}

pub fn format_selected_line_label<F>(range: LineSpan, mut t: F) -> String
where
    F: FnMut(&'static str, &BTreeMap<&'static str, usize>) -> String,
{
    let start = range.start.min(range.end);
    let end = range.start.max(range.end);
    if start == end {
        let mut params = BTreeMap::new();
        params.insert("line", start);
        return t("ui.sessionReview.selection.line", &params);
    }
    let mut params = BTreeMap::new();
    params.insert("start", start);
    params.insert("end", end);
    t("ui.sessionReview.selection.lines", &params)
}

pub fn preview_selected_lines(source: &str, range: LineSpan) -> Option<String> {
    let start = range.start.min(range.end).max(1);
    let end = range.start.max(range.end);
    let all: Vec<&str> = source.split('\n').collect();
    if start > all.len() || end < start {
        return None;
    }
    let slice_end = end.min(all.len());
    let lines = &all[start - 1..slice_end];
    if lines.is_empty() {
        return None;
    }
    Some(lines.iter().take(2).copied().collect::<Vec<_>>().join("\n"))
}

pub fn clone_selected_line_range(range: &SelectedLineRange) -> SelectedLineRange {
    *range
}

pub fn line_in_selected_range(
    range: Option<&SelectedLineRange>,
    line: usize,
    side: Option<DiffSelectionSide>,
) -> bool {
    let Some(range) = range else {
        return false;
    };
    let start = range.start.min(range.end);
    let end = range.start.max(range.end);
    if line < start || line > end {
        return false;
    }
    let Some(side) = side else {
        return true;
    };
    let first = range.side;
    let last = range.end_side.or(first);
    match (first, last) {
        (None, None) => true,
        (Some(s), None) | (None, Some(s)) => s == side,
        (Some(f), Some(l)) if f == l => f == side,
        (Some(f), _) if line == start => f == side,
        (_, Some(l)) if line == end => l == side,
        _ => true,
    }
}

pub fn is_single_line_selection(range: Option<&SelectedLineRange>) -> bool {
    let Some(range) = range else {
        return false;
    };
    range.start == range.end && (range.end_side.is_none() || range.end_side == range.side)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextRange {
    pub start_container: usize,
    pub start_offset: usize,
    pub end_container: usize,
    pub end_offset: usize,
}

pub fn to_range(source: TextRange) -> TextRange {
    source
}

pub fn restore_shadow_text_selection<F>(range: Option<TextRange>, apply: F)
where
    F: FnOnce(TextRange),
{
    if let Some(range) = range {
        apply(range);
    }
}

#[derive(Clone, Debug)]
pub struct LineNumberSelectionBridge {
    mode: PointerMode,
    line: Option<usize>,
    moved: bool,
    pending: bool,
}

impl LineNumberSelectionBridge {
    fn clear(&mut self) {
        self.mode = PointerMode::None;
        self.line = None;
        self.moved = false;
    }

    pub fn begin(&mut self, number_column: bool, next: Option<usize>) {
        if !number_column {
            self.mode = PointerMode::Text;
            return;
        }
        self.mode = PointerMode::Numbers;
        self.line = next;
        self.moved = false;
    }

    pub fn track(&mut self, buttons: u32, next: Option<usize>) -> bool {
        if self.mode != PointerMode::Numbers {
            return false;
        }
        if (buttons & 1) == 0 {
            self.clear();
            return true;
        }
        if let (Some(next), Some(line)) = (next, self.line)
            && next != line
        {
            self.moved = true;
        }
        true
    }

    pub fn finish(&mut self) -> PointerMode {
        let current = self.mode;
        self.pending = current == PointerMode::Numbers && self.moved;
        self.clear();
        current
    }

    pub fn consume(&mut self, range: Option<&SelectedLineRange>) -> bool {
        let result = self.pending && !is_single_line_selection(range);
        self.pending = false;
        result
    }

    pub fn reset(&mut self) {
        self.pending = false;
        self.clear();
    }
}

pub fn create_line_number_selection_bridge() -> LineNumberSelectionBridge {
    LineNumberSelectionBridge {
        mode: PointerMode::None,
        line: None,
        moved: false,
        pending: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_previews_and_tracks_line_number_drag_selection() {
        let label = format_selected_line_label(LineSpan { start: 5, end: 3 }, |key, p| {
            format!("{key}:{}-{}", p["start"], p["end"])
        });
        assert_eq!(label, "ui.sessionReview.selection.lines:3-5");
        assert_eq!(
            preview_selected_lines("a\nb\nc\nd", LineSpan { start: 2, end: 4 }).as_deref(),
            Some("b\nc")
        );

        let mut bridge = create_line_number_selection_bridge();
        bridge.begin(true, Some(2));
        assert!(bridge.track(1, Some(4)));
        assert_eq!(bridge.finish(), PointerMode::Numbers);
        assert!(bridge.consume(Some(&SelectedLineRange {
            start: 2,
            end: 4,
            side: None,
            end_side: None,
        })));
    }
}
