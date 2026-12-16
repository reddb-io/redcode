//! Each tab owns an isolated WebView2 child. Only geometry travels down its private pipe.
use std::{
    io::Write,
    process::{Child, Stdio},
    sync::{Arc, Mutex},
};

#[cfg(windows)]
fn owner() -> Option<isize> {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetForegroundWindow() -> isize;
        fn GetAncestor(window: isize, flags: u32) -> isize;
        fn GetWindowThreadProcessId(window: isize, pid: *mut u32) -> u32;
    }
    let mut pid = 0;
    // SAFETY: only read the foreground root and its process on a user action.
    let hwnd = unsafe {
        let hwnd = GetAncestor(GetForegroundWindow(), 2);
        GetWindowThreadProcessId(hwnd, &mut pid);
        hwnd
    };
    (hwnd != 0 && pid == std::process::id()).then_some(hwnd)
}
#[cfg(not(windows))]
fn owner() -> Option<isize> {
    None
}

struct Surface {
    child: Child,
    last: [i32; 4],
}
impl Drop for Surface {
    fn drop(&mut self) {
        // EOF closes the private views even if a workspace disappears during startup.
        self.child.stdin.take();
    }
}

#[derive(Clone)]
pub struct Tab(Arc<Mutex<Surface>>);
impl Tab {
    pub fn place(&self, rect: [f32; 4], viewport: [f32; 2]) -> bool {
        if viewport.iter().any(|n| !n.is_finite() || *n <= 0.) {
            return false;
        }
        let [x, y, w, h] = rect;
        let [vw, vh] = viewport;
        let next = [x / vw, y / vh, (x + w) / vw, (y + h) / vh]
            .map(|v| (v.clamp(0., 1.) * 100000.).round() as i32);
        self.send(next)
    }
    fn send(&self, next: [i32; 4]) -> bool {
        let Ok(mut state) = self.0.lock() else {
            return false;
        };
        if !matches!(state.child.try_wait(), Ok(None)) {
            return false;
        }
        if state.last == next {
            return true;
        }
        let [x, y, r, b] = next;
        let Some(pipe) = state.child.stdin.as_mut() else {
            return false;
        };
        if writeln!(pipe, "{x} {y} {r} {b}").is_err() {
            return false;
        }
        state.last = next;
        true
    }
    pub fn hide(&self) {
        self.send([0; 4]);
    }
}

#[derive(Default)]
pub struct Tabs {
    items: Vec<(usize, Tab)>,
    selected: Option<usize>,
    sequence: usize,
}
impl Tabs {
    pub fn open(&mut self, url: Option<&str>) -> Result<(), &'static str> {
        let parent = owner().ok_or(if cfg!(windows) {
            "Focus the Redcode window and try again."
        } else {
            "Browser tabs require Windows and WebView2."
        })?;
        let mut cmd = super::computer_use::preview_command()?;
        cmd.arg("--workspace")
            .arg(std::process::id().to_string())
            .arg(parent.to_string());
        if let Some(url) = url {
            cmd.arg(url);
        }
        let child = cmd
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|_| "Browser unavailable. Check the native installation.")?;
        self.leave();
        self.sequence += 1;
        self.items.push((
            self.sequence,
            Tab(Arc::new(Mutex::new(Surface {
                child,
                last: [0; 4],
            }))),
        ));
        self.selected = Some(self.sequence);
        Ok(())
    }
    pub fn current(&self) -> Option<usize> {
        self.selected
    }
    pub fn surface(&self) -> Option<Tab> {
        self.items
            .iter()
            .find(|(id, _)| Some(*id) == self.selected)
            .map(|(_, tab)| tab.clone())
    }
    pub fn ids(&self) -> impl Iterator<Item = usize> + '_ {
        self.items.iter().map(|(id, _)| *id)
    }
    pub fn leave(&mut self) {
        if let Some(tab) = self.surface() {
            tab.hide()
        }
        self.selected = None;
    }
    pub fn select(&mut self, id: usize) {
        let prev = self.selected;
        self.leave();
        if prev != Some(id) && self.ids().any(|n| n == id) {
            self.selected = Some(id);
        }
    }
    pub fn close(&mut self, id: usize) {
        if self.selected == Some(id) {
            self.leave()
        }
        self.items.retain(|(key, _)| *key != id);
    }
}
