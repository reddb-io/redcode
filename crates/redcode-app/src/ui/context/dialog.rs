//! 1:1 port of `packages/ui/src/context/dialog.tsx`.
//!
//! Pure dialog stack and layer coordination state; visual rendering is owned by
//! `reddb-io-design-system-gpui` native modal components (Rule 6).

use std::collections::{HashMap, HashSet};

pub const DIALOG_EXIT_DURATION_MS: u64 = 100;

pub type DialogCallback = Box<dyn FnOnce() + Send>;

pub struct DialogLayerState {
    pub id: String,
    pub closing: bool,
    pub backdrop_dismiss: bool,
    pub native: bool,
    on_close: Option<DialogCallback>,
    dispose: Option<DialogCallback>,
    restore_focus: Option<DialogCallback>,
}

impl DialogLayerState {
    pub fn set_backdrop_dismiss(&mut self, value: bool) {
        self.backdrop_dismiss = value;
    }

    pub fn set_native(&mut self, value: bool) {
        self.native = value;
    }

    pub fn is_closing(&self) -> bool {
        self.closing
    }
}

#[derive(Default)]
pub struct DialogStack {
    stack: Vec<DialogLayerState>,
    closing_timers: HashMap<String, u64>,
    exiting: HashSet<String>,
    lock: bool,
    disposed: bool,
    next_id: u64,
}

impl DialogStack {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.stack.len()
    }

    pub fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }

    pub fn active(&self) -> Option<&DialogLayerState> {
        self.stack.last()
    }

    pub fn active_mut(&mut self) -> Option<&mut DialogLayerState> {
        self.stack.last_mut()
    }

    pub fn layer(&self, id: &str) -> usize {
        self.stack
            .iter()
            .position(|item| item.id == id)
            .unwrap_or(0)
    }

    pub fn z_index(&self, id: &str) -> usize {
        50 + self.layer(id) * 10
    }

    pub fn is_modal(&self, id: &str) -> bool {
        let Some(entry) = self.stack.iter().find(|item| item.id == id) else {
            return false;
        };
        if entry.native {
            return false;
        }
        self.stack
            .iter()
            .rev()
            .find(|item| !self.exiting.contains(&item.id))
            .is_some_and(|top| top.id == id)
    }

    pub fn push(
        &mut self,
        id: Option<String>,
        on_close: Option<DialogCallback>,
        dispose: Option<DialogCallback>,
        restore_focus: Option<DialogCallback>,
    ) -> Option<String> {
        if self.disposed {
            return None;
        }
        self.lock = false;
        self.mount(id, on_close, dispose, restore_focus)
    }

    pub fn show(
        &mut self,
        id: Option<String>,
        on_close: Option<DialogCallback>,
        dispose: Option<DialogCallback>,
        restore_focus: Option<DialogCallback>,
    ) -> Option<String> {
        if self.disposed {
            return None;
        }
        self.dispose_all(true);
        self.lock = false;
        self.mount(id, on_close, dispose, restore_focus)
    }

    /// Programmatic close. Without an id it closes the top dialog, one at a time; with an id it never waits.
    pub fn close(&mut self, id: Option<&str>, now_ms: u64) -> Option<String> {
        let target_idx = match id {
            Some(target_id) => self.stack.iter().position(|item| item.id == target_id)?,
            None => self.stack.len().checked_sub(1)?,
        };
        let target_id = self.stack[target_idx].id.clone();
        if self.closing_timers.contains_key(&target_id) || (id.is_none() && self.lock) {
            return None;
        }
        self.lock = true;
        self.begin_exit(target_idx, now_ms);
        Some(target_id)
    }

    /// Escape or backdrop click: only the top dialog, and one per exit animation.
    pub fn dismiss(&mut self, id: Option<&str>, now_ms: u64) -> Option<String> {
        let top_idx = self.stack.len().checked_sub(1)?;
        let top_id = self.stack[top_idx].id.clone();
        if id.is_some_and(|expected| expected != top_id)
            || self.closing_timers.contains_key(&top_id)
            || self.lock
        {
            return None;
        }
        self.lock = true;
        self.begin_exit(top_idx, now_ms);
        Some(top_id)
    }

    /// Completes any closing dialogs whose exit window (`100ms`) has elapsed by `now_ms`.
    pub fn flush_exits(&mut self, now_ms: u64) {
        let due: Vec<String> = self
            .closing_timers
            .iter()
            .filter_map(|(id, &deadline)| (now_ms >= deadline).then_some(id.clone()))
            .collect();
        for id in due {
            self.closing_timers.remove(&id);
            if self.closing_timers.is_empty() {
                self.lock = false;
            }
            self.exiting.remove(&id);
            if let Some(pos) = self.stack.iter().position(|item| item.id == id) {
                let removed = self.stack.remove(pos);
                if let Some(dispose) = removed.dispose {
                    dispose();
                }
                if removed.native
                    && let Some(restore) = removed.restore_focus
                {
                    restore();
                }
            }
        }
    }

    pub fn dispose_provider(&mut self) {
        self.disposed = true;
        self.dispose_all(false);
    }

    fn mount(
        &mut self,
        id: Option<String>,
        on_close: Option<DialogCallback>,
        dispose: Option<DialogCallback>,
        restore_focus: Option<DialogCallback>,
    ) -> Option<String> {
        if self.disposed {
            return None;
        }
        let id = id.unwrap_or_else(|| {
            self.next_id += 1;
            format!("dialog-{}", self.next_id)
        });
        self.stack.push(DialogLayerState {
            id: id.clone(),
            closing: false,
            backdrop_dismiss: true,
            native: false,
            on_close,
            dispose,
            restore_focus,
        });
        Some(id)
    }

    fn begin_exit(&mut self, index: usize, now_ms: u64) {
        let entry = &mut self.stack[index];
        entry.closing = true;
        let id = entry.id.clone();
        self.closing_timers
            .insert(id.clone(), now_ms + DIALOG_EXIT_DURATION_MS);
        self.exiting.insert(id);
        if let Some(on_close) = entry.on_close.take() {
            on_close();
        }
    }

    fn dispose_all(&mut self, notify: bool) {
        let items = std::mem::take(&mut self.stack);
        let exited: HashSet<String> = self.closing_timers.keys().cloned().collect();
        self.closing_timers.clear();
        self.exiting.clear();
        for mut item in items {
            if notify
                && !exited.contains(&item.id)
                && let Some(on_close) = item.on_close.take()
            {
                on_close();
            }
            if let Some(dispose) = item.dispose.take() {
                dispose();
            }
        }
    }
}

pub type DialogProvider = DialogStack;

pub fn use_dialog(stack: &mut DialogStack) -> &mut DialogStack {
    stack
}

pub fn use_dialog_layer<'a>(
    stack: &'a mut DialogStack,
    id: &str,
) -> Option<&'a mut DialogLayerState> {
    stack.stack.iter_mut().find(|item| item.id == id)
}

pub fn use_native_dialog(stack: &mut DialogStack, id: &str) -> bool {
    let Some(layer) = use_dialog_layer(stack, id) else {
        return false;
    };
    layer.set_native(true);
    !layer.is_closing()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    #[test]
    fn stacks_replaces_and_flushes_dialog_exits() {
        let mut stack = DialogStack::new();
        let closed_a = Arc::new(AtomicUsize::new(0));
        let closed_a_cb = Arc::clone(&closed_a);
        let id_a = stack
            .push(
                Some("a".to_owned()),
                Some(Box::new(move || {
                    closed_a_cb.fetch_add(1, Ordering::SeqCst);
                })),
                None,
                None,
            )
            .unwrap();
        let id_b = stack.push(Some("b".to_owned()), None, None, None).unwrap();

        assert_eq!(stack.z_index(&id_a), 50);
        assert_eq!(stack.z_index(&id_b), 60);
        assert!(stack.is_modal(&id_b));
        assert!(!stack.is_modal(&id_a));

        assert_eq!(stack.dismiss(None, 0).as_deref(), Some("b"));
        assert!(stack.is_modal(&id_a));
        stack.flush_exits(DIALOG_EXIT_DURATION_MS);
        assert_eq!(stack.len(), 1);

        stack.show(Some("c".to_owned()), None, None, None);
        assert_eq!(closed_a.load(Ordering::SeqCst), 1);
        assert_eq!(stack.active().map(|d| d.id.as_str()), Some("c"));
    }
}
