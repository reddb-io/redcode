//! 1:1 port of `packages/app/src/runtime/platform/keyboard.ts`.

/// Detects whether an on-screen software keyboard is covering the bottom safe-area inset.
/// Ignores pinch zoom and small browser-chrome shifts (> 100px delta required while editing).
pub fn is_software_keyboard_open(
    editing: bool,
    root_client_height: f64,
    viewport_height: f64,
    viewport_scale: f64,
) -> bool {
    editing && (root_client_height - viewport_height * viewport_scale) > 100.0
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyboardInsets {
    pub keyboard_open: bool,
}

impl KeyboardInsets {
    pub fn sync(
        &mut self,
        editing: bool,
        root_client_height: f64,
        viewport_height: f64,
        viewport_scale: f64,
    ) -> Option<&'static str> {
        self.keyboard_open =
            is_software_keyboard_open(editing, root_client_height, viewport_height, viewport_scale);
        if self.keyboard_open {
            Some("0px")
        } else {
            None
        }
    }
}
