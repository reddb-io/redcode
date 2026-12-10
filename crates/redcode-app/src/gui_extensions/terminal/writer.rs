//! 1:1 port of `packages/gui-extensions/src/terminal/writer.ts`.

use std::cell::RefCell;
use std::rc::Rc;

/// Count UTF-16 code units, including the write xterm is still parsing: at most 8 MiB of text.
const MAX_BUFFERED_CHARS: usize = 4 * 1024 * 1024;
const MAX_CHUNKS: usize = 1024;

pub type VoidCallback = Box<dyn FnOnce()>;
pub type WriteFn = Box<dyn FnMut(String, Option<VoidCallback>)>;
pub type ScheduleFn = Box<dyn FnMut(VoidCallback)>;

struct WriterInner {
    write: WriteFn,
    schedule: ScheduleFn,
    chunks: Vec<String>,
    waits: Vec<VoidCallback>,
    scheduled: bool,
    writing: bool,
    buffered: usize,
}

pub struct TerminalWriter {
    inner: Rc<RefCell<WriterInner>>,
}

fn settle(inner: &Rc<RefCell<WriterInner>>) {
    let waits = {
        let mut state = inner.borrow_mut();
        if state.scheduled || state.writing || !state.chunks.is_empty() {
            return;
        }
        if state.waits.is_empty() {
            return;
        }
        std::mem::take(&mut state.waits)
    };
    for cb in waits {
        cb();
    }
}

fn schedule_run(inner: &Rc<RefCell<WriterInner>>) {
    let weak = Rc::clone(inner);
    let callback: VoidCallback = Box::new(move || run(&weak));
    // Extract schedule temporarily or call via RefCell borrow_mut carefully:
    // Notice `schedule` only queues the callback without synchronously re-borrowing `inner`.
    (inner.borrow_mut().schedule)(callback);
}

fn run(inner: &Rc<RefCell<WriterInner>>) {
    let payload = {
        let mut state = inner.borrow_mut();
        if state.writing {
            return;
        }
        state.scheduled = false;
        if state.chunks.is_empty() {
            drop(state);
            settle(inner);
            return;
        }
        let items = std::mem::take(&mut state.chunks);
        state.writing = true;
        let length: usize = items.iter().map(|s| s.encode_utf16().count()).sum();
        let joined = items.concat();
        (joined, length)
    };

    let (data, length) = payload;
    let inner_done = Rc::clone(inner);
    let done: VoidCallback = Box::new(move || {
        let should_schedule = {
            let mut state = inner_done.borrow_mut();
            state.buffered = state.buffered.saturating_sub(length);
            state.writing = false;
            if !state.chunks.is_empty() {
                if state.scheduled {
                    false
                } else {
                    state.scheduled = true;
                    true
                }
            } else {
                false
            }
        };
        if should_schedule {
            schedule_run(&inner_done);
        } else {
            settle(&inner_done);
        }
    });

    (inner.borrow_mut().write)(data, Some(done));
}

impl TerminalWriter {
    pub fn push(&self, data: &str) -> bool {
        if data.is_empty() {
            return true;
        }
        let utf16_len = data.encode_utf16().count();
        let should_schedule = {
            let mut state = self.inner.borrow_mut();
            if state.buffered + utf16_len > MAX_BUFFERED_CHARS || state.chunks.len() >= MAX_CHUNKS {
                return false;
            }
            state.buffered += utf16_len;
            state.chunks.push(data.to_string());
            if state.scheduled || state.writing {
                false
            } else {
                state.scheduled = true;
                true
            }
        };
        if should_schedule {
            schedule_run(&self.inner);
        }
        true
    }

    pub fn flush(&self, done: Option<VoidCallback>) {
        let idle = {
            let state = self.inner.borrow();
            !state.scheduled && !state.writing && state.chunks.is_empty()
        };
        if idle {
            if let Some(cb) = done {
                cb();
            }
            return;
        }
        if let Some(cb) = done {
            self.inner.borrow_mut().waits.push(cb);
        }
        run(&self.inner);
    }
}

pub fn terminal_writer(write: WriteFn, schedule: ScheduleFn) -> TerminalWriter {
    TerminalWriter {
        inner: Rc::new(RefCell::new(WriterInner {
            write,
            schedule,
            chunks: Vec::new(),
            waits: Vec::new(),
            scheduled: false,
            writing: false,
            buffered: 0,
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[test]
    fn bounds_pending_terminal_output_while_rendering_is_blocked_and_accepts_again_after_draining() {
        let completions: Rc<RefCell<VecDeque<VoidCallback>>> = Rc::new(RefCell::new(VecDeque::new()));
        let scheduled: Rc<RefCell<VecDeque<VoidCallback>>> = Rc::new(RefCell::new(VecDeque::new()));
        let events: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));

        let c_w = Rc::clone(&completions);
        let e_w = Rc::clone(&events);
        let s_w = Rc::clone(&scheduled);

        let writer = terminal_writer(
            Box::new(move |data, done| {
                e_w.borrow_mut().push(data);
                if let Some(cb) = done {
                    c_w.borrow_mut().push_back(cb);
                }
            }),
            Box::new(move |flush| {
                s_w.borrow_mut().push_back(flush);
            }),
        );

        assert!(writer.push("first"));
        scheduled.borrow_mut().pop_front().unwrap()();

        let chunk = "x".repeat(1024 * 1024);
        let mut accepted = 0usize;
        while accepted < 16 && writer.push(&chunk) {
            accepted += 1;
        }
        assert!(accepted <= 4);
        assert!(!writer.push(&chunk));

        completions.borrow_mut().pop_front().unwrap()();
        scheduled.borrow_mut().pop_front().unwrap()();
        completions.borrow_mut().pop_front().unwrap()();

        assert_eq!(events.borrow().concat(), format!("first{}", chunk.repeat(accepted)));
        assert!(writer.push("resumed"));
        scheduled.borrow_mut().pop_front().unwrap()();
        completions.borrow_mut().pop_front().unwrap()();
        assert_eq!(events.borrow().last().map(String::as_str), Some("resumed"));
    }

    #[test]
    fn final_flush_preserves_output_queued_behind_in_flight_write() {
        let scheduled: Rc<RefCell<VecDeque<VoidCallback>>> = Rc::new(RefCell::new(VecDeque::new()));
        let completions: Rc<RefCell<VecDeque<VoidCallback>>> = Rc::new(RefCell::new(VecDeque::new()));
        let events: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));

        let c_w = Rc::clone(&completions);
        let e_w = Rc::clone(&events);
        let s_w = Rc::clone(&scheduled);

        let writer = terminal_writer(
            Box::new(move |data, done| {
                e_w.borrow_mut().push(data);
                if let Some(cb) = done {
                    c_w.borrow_mut().push_back(cb);
                }
            }),
            Box::new(move |flush| {
                s_w.borrow_mut().push_back(flush);
            }),
        );

        writer.push("build started\r\n");
        scheduled.borrow_mut().pop_front().unwrap()();
        writer.push("\x1b[32mPASS\x1b[0m ");
        writer.push("session/history.test.ts\r\n");

        let e_f = Rc::clone(&events);
        writer.flush(Some(Box::new(move || {
            e_f.borrow_mut().push("persist and dispose".to_string());
        })));

        assert_eq!(*events.borrow(), vec!["build started\r\n"]);
        completions.borrow_mut().pop_front().unwrap()();
        scheduled.borrow_mut().pop_front().unwrap()();
        assert_eq!(
            *events.borrow(),
            vec![
                "build started\r\n",
                "\x1b[32mPASS\x1b[0m session/history.test.ts\r\n",
            ]
        );
        completions.borrow_mut().pop_front().unwrap()();
        assert_eq!(
            *events.borrow(),
            vec![
                "build started\r\n",
                "\x1b[32mPASS\x1b[0m session/history.test.ts\r\n",
                "persist and dispose",
            ]
        );
    }
}
