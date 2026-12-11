//! 1:1 port of `packages/gui-extensions/src/terminal/focus.ts`.

/// Component selector queried inside a terminal wrapper element.
pub const TERMINAL_COMPONENT_SELECTOR: &str = r#"[data-component="terminal"]"#;

/// Returns the DOM wrapper element id for a terminal session id.
pub fn terminal_wrapper_id(id: &str) -> String {
    format!("terminal-wrapper-{id}")
}

/// Focus options passed to DOM focus calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FocusOptions {
    pub prevent_scroll: bool,
}

/// Event constructor variant dispatched when focusing a canvas/non-textarea terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerDownEventKind {
    PointerEvent,
    MouseEvent,
}

/// Synthetic `pointerdown` event dispatched when no child `<textarea>` exists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PointerDownEvent {
    pub kind: PointerDownEventKind,
    pub event_type: &'static str,
    pub bubbles: bool,
    pub cancelable: bool,
}

/// Headless abstraction over a mounted `[data-component="terminal"]` element.
pub trait TerminalFocusTarget {
    fn has_textarea(&self) -> bool;
    fn focus_textarea(&mut self, options: FocusOptions);
    fn focus_terminal(&mut self, options: FocusOptions);
    fn dispatch_pointer_down(&mut self, event: PointerDownEvent);

    fn supports_pointer_event(&self) -> bool {
        true
    }
}

/// Headless document host capable of locating a terminal element by its wrapper id.
pub trait TerminalFocusHost {
    fn find_terminal(&mut self, wrapper_id: &str) -> Option<&mut dyn TerminalFocusTarget>;
}

/// Focuses the terminal identified by `id`, preferring its nested `<textarea>` when present
/// and otherwise focusing the terminal container and dispatching a `pointerdown` event.
pub fn focus_terminal_by_id(host: &mut dyn TerminalFocusHost, id: &str) -> bool {
    let wrapper_id = terminal_wrapper_id(id);
    let Some(terminal) = host.find_terminal(&wrapper_id) else {
        return false;
    };

    let options = FocusOptions {
        prevent_scroll: true,
    };

    if terminal.has_textarea() {
        terminal.focus_textarea(options);
        return true;
    }

    terminal.focus_terminal(options);
    let kind = if terminal.supports_pointer_event() {
        PointerDownEventKind::PointerEvent
    } else {
        PointerDownEventKind::MouseEvent
    };
    terminal.dispatch_pointer_down(PointerDownEvent {
        kind,
        event_type: "pointerdown",
        bubbles: true,
        cancelable: true,
    });

    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct MockTerminal {
        has_textarea: bool,
        supports_pointer_event: bool,
        textarea_focus: Vec<FocusOptions>,
        terminal_focus: Vec<FocusOptions>,
        dispatched: Vec<PointerDownEvent>,
    }

    impl TerminalFocusTarget for MockTerminal {
        fn has_textarea(&self) -> bool {
            self.has_textarea
        }

        fn focus_textarea(&mut self, options: FocusOptions) {
            self.textarea_focus.push(options);
        }

        fn focus_terminal(&mut self, options: FocusOptions) {
            self.terminal_focus.push(options);
        }

        fn dispatch_pointer_down(&mut self, event: PointerDownEvent) {
            self.dispatched.push(event);
        }

        fn supports_pointer_event(&self) -> bool {
            self.supports_pointer_event
        }
    }

    #[derive(Default)]
    struct MockHost {
        terminals: HashMap<String, MockTerminal>,
    }

    impl TerminalFocusHost for MockHost {
        fn find_terminal(&mut self, wrapper_id: &str) -> Option<&mut dyn TerminalFocusTarget> {
            self.terminals
                .get_mut(wrapper_id)
                .map(|target| target as &mut dyn TerminalFocusTarget)
        }
    }

    #[test]
    fn returns_false_when_terminal_wrapper_is_missing() {
        let mut host = MockHost::default();
        assert!(!focus_terminal_by_id(&mut host, "pty_1"));
    }

    #[test]
    fn focuses_textarea_with_prevent_scroll_without_dispatching_pointerdown() {
        let mut host = MockHost::default();
        host.terminals.insert(
            "terminal-wrapper-pty_1".to_string(),
            MockTerminal {
                has_textarea: true,
                supports_pointer_event: true,
                ..MockTerminal::default()
            },
        );

        assert!(focus_terminal_by_id(&mut host, "pty_1"));
        let term = host.terminals.get("terminal-wrapper-pty_1").unwrap();
        assert_eq!(
            term.textarea_focus,
            vec![FocusOptions {
                prevent_scroll: true
            }]
        );
        assert!(term.terminal_focus.is_empty());
        assert!(term.dispatched.is_empty());
    }

    #[test]
    fn focuses_terminal_and_dispatches_pointer_or_mouse_event_when_no_textarea() {
        let mut host = MockHost::default();
        host.terminals.insert(
            "terminal-wrapper-pty_pointer".to_string(),
            MockTerminal {
                has_textarea: false,
                supports_pointer_event: true,
                ..MockTerminal::default()
            },
        );
        host.terminals.insert(
            "terminal-wrapper-pty_mouse".to_string(),
            MockTerminal {
                has_textarea: false,
                supports_pointer_event: false,
                ..MockTerminal::default()
            },
        );

        assert!(focus_terminal_by_id(&mut host, "pty_pointer"));
        let pointer_term = host.terminals.get("terminal-wrapper-pty_pointer").unwrap();
        assert_eq!(
            pointer_term.terminal_focus,
            vec![FocusOptions {
                prevent_scroll: true
            }]
        );
        assert_eq!(
            pointer_term.dispatched,
            vec![PointerDownEvent {
                kind: PointerDownEventKind::PointerEvent,
                event_type: "pointerdown",
                bubbles: true,
                cancelable: true,
            }]
        );

        assert!(focus_terminal_by_id(&mut host, "pty_mouse"));
        let mouse_term = host.terminals.get("terminal-wrapper-pty_mouse").unwrap();
        assert_eq!(
            mouse_term.dispatched,
            vec![PointerDownEvent {
                kind: PointerDownEventKind::MouseEvent,
                event_type: "pointerdown",
                bubbles: true,
                cancelable: true,
            }]
        );
    }
}
