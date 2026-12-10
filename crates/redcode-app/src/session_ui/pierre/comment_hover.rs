//! 1:1 port of `packages/session-ui/src/pierre/comment-hover.ts`.

pub use crate::session_ui::pierre::comment_hover_machine::HoverCommentLine;
use crate::session_ui::pierre::comment_hover_machine::{
    HoverCommentEvent, HoverCommentState, HoverCommentSync, INITIAL_HOVER_COMMENT_STATE,
    select_hover_active, select_hover_line, transition_hover_comment,
};
use std::sync::{Arc, Mutex};

pub type GetHoveredLineFn = Arc<dyn Fn() -> Option<HoverCommentLine> + Send + Sync>;
pub type OnSelectLineFn = Arc<dyn Fn(HoverCommentLine) + Send + Sync>;

pub struct HoverCommentProps {
    pub label: String,
    pub get_hovered_line: GetHoveredLineFn,
    pub on_select: OnSelectLineFn,
}

#[derive(Clone)]
pub struct HoverComment {
    pub label: String,
    state: Arc<Mutex<HoverCommentState>>,
    connected: Arc<Mutex<bool>>,
    get_hovered_line: GetHoveredLineFn,
    on_select: OnSelectLineFn,
}

impl HoverComment {
    fn dispatch(&self, event: HoverCommentEvent) {
        let mut state = self.state.lock().unwrap();
        let next = transition_hover_comment(*state, event);
        if next != *state {
            *state = next;
        }
    }

    /// Marks whether the hover comment control is mounted in the view tree.
    pub fn set_connected(&self, connected: bool) {
        *self.connected.lock().unwrap() = connected;
    }

    /// Syncs the hovered line on pointermove/scroll/mouseenter when active and mounted.
    pub fn sync(&self) {
        if !self.can_reuse() || !*self.connected.lock().unwrap() {
            return;
        }
        let hovered = (self.get_hovered_line)();
        self.dispatch(HoverCommentEvent::HoverSynced(HoverCommentSync {
            line_number: hovered.map(|l| l.line_number),
            side: hovered.and_then(|l| l.side),
        }));
    }

    /// Triggers selection of the currently tracked hovered line.
    pub fn click(&self) {
        self.sync();
        let line = select_hover_line(*self.state.lock().unwrap());
        if let Some(line) = line {
            (self.on_select)(line);
        }
    }

    pub fn dispose(&self) {
        self.dispatch(HoverCommentEvent::Disposed);
    }

    pub fn can_reuse(&self) -> bool {
        select_hover_active(*self.state.lock().unwrap())
    }
}

pub fn create_hover_comment(props: HoverCommentProps) -> HoverComment {
    HoverComment {
        label: props.label,
        state: Arc::new(Mutex::new(INITIAL_HOVER_COMMENT_STATE)),
        connected: Arc::new(Mutex::new(false)),
        get_hovered_line: props.get_hovered_line,
        on_select: props.on_select,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_ui::pierre::comment_hover_machine::HoverCommentSide;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn tracks_the_last_line_and_removes_document_listeners_when_disposed() {
        let reads = Arc::new(AtomicUsize::new(0));
        let hovered = Arc::new(Mutex::new(Some(HoverCommentLine {
            line_number: 5,
            side: Some(HoverCommentSide::Additions),
        })));
        let selected = Arc::new(Mutex::new(Vec::<u32>::new()));

        let reads_ref = reads.clone();
        let hovered_ref = hovered.clone();
        let selected_ref = selected.clone();

        let comment = create_hover_comment(HoverCommentProps {
            label: "Comment".into(),
            get_hovered_line: Arc::new(move || {
                reads_ref.fetch_add(1, Ordering::SeqCst);
                *hovered_ref.lock().unwrap()
            }),
            on_select: Arc::new(move |line| {
                selected_ref.lock().unwrap().push(line.line_number);
            }),
        });
        comment.set_connected(true);

        // pointermove
        comment.sync();
        *hovered.lock().unwrap() = None;
        comment.click();
        assert_eq!(*selected.lock().unwrap(), vec![5]);

        let before_dispose = reads.load(Ordering::SeqCst);
        comment.dispose();
        // pointermove & scroll after dispose are ignored
        comment.sync();
        comment.sync();
        assert_eq!(reads.load(Ordering::SeqCst), before_dispose);
        assert!(!comment.can_reuse());
    }
}
