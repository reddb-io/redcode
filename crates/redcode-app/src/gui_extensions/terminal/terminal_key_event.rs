//! 1:1 port of `packages/gui-extensions/src/terminal/terminal-key-event.ts`.

/// Minimal keyboard event fields inspected by [`terminal_key_input`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TerminalKeyEvent {
    pub key: String,
    pub meta_key: bool,
    pub ctrl_key: bool,
    pub alt_key: bool,
    pub shift_key: bool,
}

/// Maps `Cmd+Backspace` (with no other modifiers) to `Ctrl+U` (`\x15`) for terminal input.
pub fn terminal_key_input(event: &TerminalKeyEvent) -> Option<&'static str> {
    if !event.meta_key || event.ctrl_key || event.alt_key || event.shift_key {
        return None;
    }

    if !event.key.eq_ignore_ascii_case("backspace") {
        return None;
    }

    Some("\x15")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str, meta: bool, ctrl: bool, alt: bool, shift: bool) -> TerminalKeyEvent {
        TerminalKeyEvent {
            key: name.to_string(),
            meta_key: meta,
            ctrl_key: ctrl,
            alt_key: alt,
            shift_key: shift,
        }
    }

    #[test]
    fn maps_meta_backspace_case_insensitively_to_kill_line() {
        assert_eq!(
            terminal_key_input(&key("Backspace", true, false, false, false)),
            Some("\x15")
        );
        assert_eq!(
            terminal_key_input(&key("backspace", true, false, false, false)),
            Some("\x15")
        );
        assert_eq!(
            terminal_key_input(&key("BACKSPACE", true, false, false, false)),
            Some("\x15")
        );
    }

    #[test]
    fn ignores_missing_meta_extra_modifiers_and_other_keys() {
        assert_eq!(
            terminal_key_input(&key("Backspace", false, false, false, false)),
            None
        );
        assert_eq!(
            terminal_key_input(&key("Backspace", true, true, false, false)),
            None
        );
        assert_eq!(
            terminal_key_input(&key("Backspace", true, false, true, false)),
            None
        );
        assert_eq!(
            terminal_key_input(&key("Backspace", true, false, false, true)),
            None
        );
        assert_eq!(
            terminal_key_input(&key("Delete", true, false, false, false)),
            None
        );
        assert_eq!(
            terminal_key_input(&key("Enter", true, false, false, false)),
            None
        );
    }
}
