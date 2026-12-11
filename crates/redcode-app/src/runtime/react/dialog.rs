//! 1:1 port of `packages/app/src/runtime/react/dialog.ts`.

pub use crate::ui::context::dialog::use_native_dialog;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::context::dialog::DialogStack;

    #[test]
    fn use_native_dialog_marks_layer_native_and_tracks_open_state() {
        let mut stack = DialogStack::new();
        assert!(!use_native_dialog(&mut stack, "missing"));

        let id = stack
            .push(Some("settings".to_owned()), None, None, None)
            .expect("pushes dialog");

        assert!(use_native_dialog(&mut stack, &id));
        assert!(stack.active().is_some_and(|layer| layer.native));
        assert!(!stack.is_modal(&id));

        stack.close(Some(&id), 0);
        assert!(!use_native_dialog(&mut stack, &id));
    }
}
