//! A workspace tab is a native child window. Its parent only sends layout frames.
use super::Message;
use std::io::BufRead;
use tao::{
    event_loop::EventLoopProxy,
    platform::windows::{WindowBuilderExtWindows, WindowExtWindows},
    window::{Window, WindowBuilder},
};

#[link(name = "user32")]
unsafe extern "system" {
    fn GetWindowLongW(hwnd: isize, index: i32) -> i32;
    fn SetWindowLongW(hwnd: isize, index: i32, value: i32) -> i32;
    fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    fn GetClientRect(hwnd: isize, rect: *mut [i32; 4]) -> i32;
    fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
}

#[derive(Clone, Copy)]
pub(super) struct Parent {
    hwnd: isize,
    pid: u32,
}
impl Parent {
    pub(super) fn parse() -> Result<Self, &'static str> {
        let mut args = std::env::args().skip(2);
        let pid = args
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or("Missing parent process")?;
        let hwnd = args
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or("Missing parent window")?;
        let parent = Self { hwnd, pid };
        parent.valid().then_some(parent).ok_or("Workspace closed")
    }
    fn valid(self) -> bool {
        let mut actual = 0;
        // SAFETY: the output pointer names a live u32. The workspace owns the handle.
        unsafe { GetWindowThreadProcessId(self.hwnd, &mut actual) };
        actual != 0 && self.pid == actual
    }
    pub(super) fn attach(self, builder: WindowBuilder) -> WindowBuilder {
        builder
            .with_decorations(false)
            .with_undecorated_shadow(false)
            .with_resizable(false)
            .with_parent_window(self.hwnd)
    }
    pub(super) fn listen(self, proxy: EventLoopProxy<Message>) {
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                if !self.valid() {
                    break;
                }
                let values = line
                    .split_whitespace()
                    .map(str::parse::<i32>)
                    .collect::<Result<Vec<_>, _>>();
                let Ok(values) = values else { break };
                let Ok(frame) = <[i32; 4]>::try_from(values) else {
                    break;
                };
                if !frame.iter().all(|n| (0..=100000).contains(n))
                    || proxy.send_event(Message::Frame(frame)).is_err()
                {
                    break;
                }
            }
            let _ = proxy.send_event(Message::Detached);
        });
    }
    pub(super) fn place(self, window: &Window, frame: [i32; 4]) {
        let mut client = [0; 4];
        // SAFETY: Win32 RECT consists of four consecutive signed 32-bit coordinates.
        if !self.valid() || unsafe { GetClientRect(self.hwnd, &mut client) } == 0 {
            return;
        }
        let [x, y, r, b] = std::array::from_fn(|i| {
            (i64::from(frame[i]) * i64::from(client[2 + i % 2]) / 100000) as i32
        });
        // SWP_NOACTIVATE keeps the user's keyboard focus as the panel resizes.
        // Tao reserves a sizing border even for undecorated windows on Windows 11.
        // This child is sized exclusively by the workspace.
        let style = unsafe { GetWindowLongW(window.hwnd(), -16) };
        let bare = style & !0x00cf0000;
        if bare != style {
            unsafe { SetWindowLongW(window.hwnd(), -16, bare) };
        }
        let flags = 0x10
            | 0x20
            | if r > x && b > y {
                0x40
            } else {
                0x80 | 0x01 | 0x02
            };
        unsafe { SetWindowPos(window.hwnd(), 0, x, y, r - x, b - y, flags) };
    }
}
