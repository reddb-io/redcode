//! 1:1 port of `packages/app/src/shell/commands/search-keydown.ts`.

pub const EDITABLE_SELECTOR: &str =
    "input, textarea, select, [contenteditable=''], [contenteditable='true']";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectionDirection {
    #[default]
    None,
    Forward,
    Backward,
}

/// Headless input element state mirroring the `HTMLInputElement` fields used by `handleDocumentSearchKeydown`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchInputState {
    pub value: String,
    pub selection_start: Option<usize>,
    pub selection_end: Option<usize>,
    pub selection_direction: SelectionDirection,
    pub focused: bool,
}

impl SearchInputState {
    pub fn new(value: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            selection_start: None,
            selection_end: None,
            selection_direction: SelectionDirection::None,
            focused: false,
        }
    }

    pub fn focus(&mut self) {
        self.focused = true;
    }

    pub fn set_selection_range(
        &mut self,
        start: usize,
        end: usize,
        direction: Option<SelectionDirection>,
    ) {
        self.selection_start = Some(start);
        self.selection_end = Some(end);
        self.selection_direction = direction.unwrap_or(SelectionDirection::None);
    }
}

/// Headless keyboard event payload mirroring the DOM `KeyboardEvent` properties read by `search-keydown.ts`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchKeyboardEvent {
    pub key: String,
    pub ctrl_key: bool,
    pub meta_key: bool,
    pub alt_key: bool,
    pub shift_key: bool,
    pub default_prevented: bool,
    pub propagation_stopped: bool,
    pub is_composing: bool,
    pub target_is_input: bool,
    pub target_is_editable: bool,
}

impl SearchKeyboardEvent {
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            ..Self::default()
        }
    }

    pub fn prevent_default(&mut self) {
        self.default_prevented = true;
    }

    pub fn stop_propagation(&mut self) {
        self.propagation_stopped = true;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum SearchKeyAction {
    SelectAll,
    Insert(String),
    DeleteBackward,
    DeleteForward,
    Move(isize),
    Home,
    End,
}

pub fn handle_document_search_keydown<F>(
    input: Option<&mut SearchInputState>,
    event: &mut SearchKeyboardEvent,
    input_value: &str,
    mut set_input_value: F,
) -> bool
where
    F: FnMut(String),
{
    let Some(input) = input else {
        return false;
    };

    if event.default_prevented || event.is_composing {
        return false;
    }

    if event.target_is_input || event.target_is_editable {
        return false;
    }

    let Some(action) = search_key_action(event) else {
        return false;
    };

    event.prevent_default();
    event.stop_propagation();
    input.focus();

    let len = input_value.chars().count();
    let start = input.selection_start.unwrap_or(len);
    let end = input.selection_end.unwrap_or(len);

    match action {
        SearchKeyAction::SelectAll => {
            input.set_selection_range(0, len, None);
            true
        }
        SearchKeyAction::Move(delta) => {
            move_selection(input, len, delta, event.shift_key);
            true
        }
        SearchKeyAction::Home => {
            set_boundary_selection(input, start, 0, event.shift_key);
            true
        }
        SearchKeyAction::End => {
            set_boundary_selection(input, start, len, event.shift_key);
            true
        }
        SearchKeyAction::DeleteBackward => {
            if start != end {
                return update_value(
                    input,
                    splice_chars(input_value, start, end, ""),
                    start,
                    &mut set_input_value,
                );
            }
            if start == 0 {
                return true;
            }
            update_value(
                input,
                splice_chars(input_value, start - 1, end, ""),
                start - 1,
                &mut set_input_value,
            )
        }
        SearchKeyAction::DeleteForward => {
            if start != end {
                return update_value(
                    input,
                    splice_chars(input_value, start, end, ""),
                    start,
                    &mut set_input_value,
                );
            }
            if end == len {
                return true;
            }
            update_value(
                input,
                splice_chars(input_value, start, end + 1, ""),
                start,
                &mut set_input_value,
            )
        }
        SearchKeyAction::Insert(value) => {
            let inserted = value.chars().count();
            update_value(
                input,
                splice_chars(input_value, start, end, &value),
                start + inserted,
                &mut set_input_value,
            )
        }
    }
}

fn search_key_action(event: &SearchKeyboardEvent) -> Option<SearchKeyAction> {
    if (event.ctrl_key || event.meta_key) && !event.alt_key && event.key.to_lowercase() == "a" {
        return Some(SearchKeyAction::SelectAll);
    }

    if event.ctrl_key || event.meta_key || event.alt_key {
        return None;
    }

    if event.key.encode_utf16().count() == 1 {
        return Some(SearchKeyAction::Insert(event.key.clone()));
    }

    match event.key.as_str() {
        "Backspace" => Some(SearchKeyAction::DeleteBackward),
        "Delete" => Some(SearchKeyAction::DeleteForward),
        "ArrowLeft" => Some(SearchKeyAction::Move(-1)),
        "ArrowRight" => Some(SearchKeyAction::Move(1)),
        "Home" => Some(SearchKeyAction::Home),
        "End" => Some(SearchKeyAction::End),
        _ => None,
    }
}

fn move_selection(input: &mut SearchInputState, len: usize, delta: isize, extend: bool) {
    let start = input.selection_start.unwrap_or(len);
    let end = input.selection_end.unwrap_or(len);

    if !extend && start != end {
        let caret = if delta < 0 { start } else { end };
        input.set_selection_range(caret, caret, None);
        return;
    }

    if !extend {
        let caret = (start as isize + delta).clamp(0, len as isize) as usize;
        input.set_selection_range(caret, caret, None);
        return;
    }

    let backward = input.selection_direction == SelectionDirection::Backward;
    let anchor = if backward { end } else { start };
    let focus = if backward { start } else { end };
    let next = (focus as isize + delta).clamp(0, len as isize) as usize;
    let direction = if next < anchor {
        SelectionDirection::Backward
    } else {
        SelectionDirection::Forward
    };
    input.set_selection_range(anchor.min(next), anchor.max(next), Some(direction));
}

fn set_boundary_selection(
    input: &mut SearchInputState,
    anchor: usize,
    focus: usize,
    extend: bool,
) {
    if !extend {
        input.set_selection_range(focus, focus, None);
        return;
    }

    let direction = if focus < anchor {
        SelectionDirection::Backward
    } else {
        SelectionDirection::Forward
    };
    input.set_selection_range(anchor.min(focus), anchor.max(focus), Some(direction));
}

fn splice_chars(input: &str, start: usize, end: usize, insert: &str) -> String {
    let prefix: String = input.chars().take(start).collect();
    let suffix: String = input.chars().skip(end).collect();
    format!("{prefix}{insert}{suffix}")
}

fn update_value<F>(
    input: &mut SearchInputState,
    value: String,
    caret: usize,
    set_input_value: &mut F,
) -> bool
where
    F: FnMut(String),
{
    input.value = value.clone();
    set_input_value(value);
    input.set_selection_range(caret, caret, None);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_missing_input_prevented_composing_and_editable_targets() {
        let mut event = SearchKeyboardEvent::new("a");
        assert!(!handle_document_search_keydown(None, &mut event, "", |_| {}));

        let mut input = SearchInputState::new("abc");

        let mut prevented = SearchKeyboardEvent {
            default_prevented: true,
            ..SearchKeyboardEvent::new("a")
        };
        assert!(!handle_document_search_keydown(
            Some(&mut input),
            &mut prevented,
            "abc",
            |_| {}
        ));

        let mut composing = SearchKeyboardEvent {
            is_composing: true,
            ..SearchKeyboardEvent::new("a")
        };
        assert!(!handle_document_search_keydown(
            Some(&mut input),
            &mut composing,
            "abc",
            |_| {}
        ));

        let mut same_target = SearchKeyboardEvent {
            target_is_input: true,
            ..SearchKeyboardEvent::new("a")
        };
        assert!(!handle_document_search_keydown(
            Some(&mut input),
            &mut same_target,
            "abc",
            |_| {}
        ));

        let mut editable_target = SearchKeyboardEvent {
            target_is_editable: true,
            ..SearchKeyboardEvent::new("a")
        };
        assert!(!handle_document_search_keydown(
            Some(&mut input),
            &mut editable_target,
            "abc",
            |_| {}
        ));

        let mut modifier = SearchKeyboardEvent {
            ctrl_key: true,
            ..SearchKeyboardEvent::new("c")
        };
        assert!(!handle_document_search_keydown(
            Some(&mut input),
            &mut modifier,
            "abc",
            |_| {}
        ));

        let mut enter = SearchKeyboardEvent::new("Enter");
        assert!(!handle_document_search_keydown(
            Some(&mut input),
            &mut enter,
            "abc",
            |_| {}
        ));
    }

    #[test]
    fn inserts_and_deletes_at_caret_and_selection() {
        let mut input = SearchInputState::new("hello");
        input.set_selection_range(5, 5, None);
        let mut latest = String::from("hello");

        let mut insert = SearchKeyboardEvent::new("!");
        assert!(handle_document_search_keydown(
            Some(&mut input),
            &mut insert,
            &latest.clone(),
            |v| latest = v,
        ));
        assert!(insert.default_prevented);
        assert!(insert.propagation_stopped);
        assert!(input.focused);
        assert_eq!(latest, "hello!");
        assert_eq!(input.value, "hello!");
        assert_eq!(input.selection_start, Some(6));
        assert_eq!(input.selection_end, Some(6));

        // Backspace deletes character before caret.
        let mut bs = SearchKeyboardEvent::new("Backspace");
        assert!(handle_document_search_keydown(
            Some(&mut input),
            &mut bs,
            &latest.clone(),
            |v| latest = v,
        ));
        assert_eq!(latest, "hello");
        assert_eq!(input.selection_start, Some(5));

        // Backspace at index 0 is handled without mutating value.
        input.set_selection_range(0, 0, None);
        let mut called = false;
        let mut bs_zero = SearchKeyboardEvent::new("Backspace");
        assert!(handle_document_search_keydown(
            Some(&mut input),
            &mut bs_zero,
            &latest.clone(),
            |_| called = true,
        ));
        assert!(!called);

        // Delete removes character after caret.
        let mut del = SearchKeyboardEvent::new("Delete");
        assert!(handle_document_search_keydown(
            Some(&mut input),
            &mut del,
            &latest.clone(),
            |v| latest = v,
        ));
        assert_eq!(latest, "ello");
        assert_eq!(input.selection_start, Some(0));

        // Delete at end is handled without mutating value.
        input.set_selection_range(4, 4, None);
        let mut called_end = false;
        let mut del_end = SearchKeyboardEvent::new("Delete");
        assert!(handle_document_search_keydown(
            Some(&mut input),
            &mut del_end,
            &latest.clone(),
            |_| called_end = true,
        ));
        assert!(!called_end);

        // Backspace / Delete over selection removes selected slice.
        input.set_selection_range(1, 3, None);
        let mut bs_sel = SearchKeyboardEvent::new("Backspace");
        assert!(handle_document_search_keydown(
            Some(&mut input),
            &mut bs_sel,
            &latest.clone(),
            |v| latest = v,
        ));
        assert_eq!(latest, "eo");
        assert_eq!(input.selection_start, Some(1));
        assert_eq!(input.selection_end, Some(1));
    }

    #[test]
    fn handles_select_all_arrow_navigation_and_shift_selection_boundaries() {
        let mut input = SearchInputState::new("abcd");

        let mut select_all = SearchKeyboardEvent {
            meta_key: true,
            ..SearchKeyboardEvent::new("A")
        };
        assert!(handle_document_search_keydown(
            Some(&mut input),
            &mut select_all,
            "abcd",
            |_| {}
        ));
        assert_eq!(input.selection_start, Some(0));
        assert_eq!(input.selection_end, Some(4));

        // ArrowLeft collapses range to start.
        let mut left = SearchKeyboardEvent::new("ArrowLeft");
        assert!(handle_document_search_keydown(
            Some(&mut input),
            &mut left,
            "abcd",
            |_| {}
        ));
        assert_eq!(input.selection_start, Some(0));
        assert_eq!(input.selection_end, Some(0));

        // Shift+ArrowRight extends forward.
        let mut shift_right = SearchKeyboardEvent {
            shift_key: true,
            ..SearchKeyboardEvent::new("ArrowRight")
        };
        assert!(handle_document_search_keydown(
            Some(&mut input),
            &mut shift_right,
            "abcd",
            |_| {}
        ));
        assert_eq!(input.selection_start, Some(0));
        assert_eq!(input.selection_end, Some(1));
        assert_eq!(input.selection_direction, SelectionDirection::Forward);

        // End moves to end; Shift+Home extends backward from current start.
        let mut end = SearchKeyboardEvent::new("End");
        assert!(handle_document_search_keydown(
            Some(&mut input),
            &mut end,
            "abcd",
            |_| {}
        ));
        assert_eq!(input.selection_start, Some(4));
        assert_eq!(input.selection_end, Some(4));

        let mut shift_home = SearchKeyboardEvent {
            shift_key: true,
            ..SearchKeyboardEvent::new("Home")
        };
        assert!(handle_document_search_keydown(
            Some(&mut input),
            &mut shift_home,
            "abcd",
            |_| {}
        ));
        assert_eq!(input.selection_start, Some(0));
        assert_eq!(input.selection_end, Some(4));
        assert_eq!(input.selection_direction, SelectionDirection::Backward);

        // Shift+ArrowRight from backward selection shrinks from the left focus edge.
        let mut shrink = SearchKeyboardEvent {
            shift_key: true,
            ..SearchKeyboardEvent::new("ArrowRight")
        };
        assert!(handle_document_search_keydown(
            Some(&mut input),
            &mut shrink,
            "abcd",
            |_| {}
        ));
        assert_eq!(input.selection_start, Some(1));
        assert_eq!(input.selection_end, Some(4));
        assert_eq!(input.selection_direction, SelectionDirection::Backward);
    }
}
