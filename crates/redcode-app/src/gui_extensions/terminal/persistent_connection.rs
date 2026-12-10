//! 1:1 port of `packages/gui-extensions/src/terminal/persistent-connection.ts`.

use crate::util::base64::base64_to_bytes;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

const MAX_BUFFER: usize = 4 * 1024 * 1024;
const MAX_INPUT: usize = 64 * 1024;
const MAX_STEPS: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    pub cols: usize,
    pub rows: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub size: Size,
    pub checkpoint: String,
}

enum Step {
    Output(Vec<u8>),
    Resize(Size),
    Ready,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum PersistentPtyMessage {
    Attached {
        input_protocol: u64,
        size: Size,
        role: Option<String>,
    },
    Resized {
        cols: usize,
        rows: usize,
        checkpoint: String,
    },
    ReplayComplete,
    ControllerChanged {
        attachment_id: String,
    },
}

fn decode_persistent_pty_message(text: &str) -> Option<PersistentPtyMessage> {
    let value: Value = serde_json::from_str(text).ok()?;
    let obj = value.as_object()?;
    let kind = obj.get("type")?.as_str()?;
    match kind {
        "attached" => {
            let input_protocol = obj.get("inputProtocol")?.as_u64()?;
            let size_obj = obj.get("info")?.as_object()?.get("size")?.as_object()?;
            let cols = size_obj.get("cols")?.as_u64()? as usize;
            let rows = size_obj.get("rows")?.as_u64()? as usize;
            let role = obj.get("role").and_then(Value::as_str).map(str::to_string);
            Some(PersistentPtyMessage::Attached {
                input_protocol,
                size: Size { cols, rows },
                role,
            })
        }
        "resized" => {
            let cols = obj.get("cols")?.as_u64()? as usize;
            let rows = obj.get("rows")?.as_u64()? as usize;
            let checkpoint = obj.get("checkpoint")?.as_str()?.to_string();
            Some(PersistentPtyMessage::Resized {
                cols,
                rows,
                checkpoint,
            })
        }
        "replay_complete" => Some(PersistentPtyMessage::ReplayComplete),
        "controller_changed" => {
            let attachment_id = obj.get("attachmentID")?.as_str()?.to_string();
            Some(PersistentPtyMessage::ControllerChanged { attachment_id })
        }
        _ => None,
    }
}

fn persistent_pty_frame(size: Size, input: &[u8]) -> Vec<u8> {
    let cols = size.cols as u16;
    let rows = size.rows as u16;
    let mut frame = Vec::with_capacity(5 + input.len());
    frame.push(1);
    frame.push((cols >> 8) as u8);
    frame.push((cols & 0xff) as u8);
    frame.push((rows >> 8) as u8);
    frame.push((rows & 0xff) as u8);
    frame.extend_from_slice(input);
    frame
}

pub type WriteFn = Box<dyn Fn(Vec<u8>, Box<dyn FnOnce() + Send>) + Send + Sync>;
pub type ResizeFn = Box<dyn Fn(Size) + Send + Sync>;
pub type SendFn = Box<dyn Fn(Vec<u8>) + Send + Sync>;
pub type VoidFn = Box<dyn Fn() + Send + Sync>;

pub struct PersistentConnectionInput {
    pub attachment_id: String,
    pub write: WriteFn,
    pub resize: ResizeFn,
    pub send: SendFn,
    pub overflow: VoidFn,
    pub incompatible: VoidFn,
}

struct ConnectionState {
    queue: VecDeque<Step>,
    pending: Vec<Vec<u8>>,
    buffered: usize,
    pending_bytes: usize,
    writing: bool,
    applying_output: bool,
    attached: bool,
    controller: bool,
    restored: bool,
    wants_control: bool,
    stopped: bool,
    generation: u64,
    desired: Option<Size>,
    canonical: Option<Size>,
}

impl ConnectionState {
    fn new() -> Self {
        Self {
            queue: VecDeque::new(),
            pending: Vec::new(),
            buffered: 0,
            pending_bytes: 0,
            writing: false,
            applying_output: false,
            attached: false,
            controller: false,
            restored: false,
            wants_control: false,
            stopped: false,
            generation: 0,
            desired: None,
            canonical: None,
        }
    }
}

struct ConnectionInner {
    callbacks: PersistentConnectionInput,
    state: Mutex<ConnectionState>,
}

impl ConnectionInner {
    fn send_input(&self, bytes: Vec<u8>) {
        enum Action {
            None,
            Overflow,
            Send(Vec<u8>),
        }

        let action = {
            let mut state = self.state.lock().unwrap();
            if state.stopped {
                Action::None
            } else if !state.restored || !state.attached {
                if state.pending_bytes + bytes.len() > MAX_INPUT {
                    Action::Overflow
                } else {
                    state.pending_bytes += bytes.len();
                    state.pending.push(bytes);
                    Action::None
                }
            } else if let Some(size) = state.desired.or(state.canonical) {
                Action::Send(persistent_pty_frame(size, &bytes))
            } else {
                Action::None
            }
        };

        match action {
            Action::None => {}
            Action::Overflow => (self.callbacks.overflow)(),
            Action::Send(frame) => (self.callbacks.send)(frame),
        }
    }

    fn interact(&self) {
        let frame = {
            let mut state = self.state.lock().unwrap();
            if !state.attached || !state.restored {
                state.wants_control = true;
                None
            } else {
                state.desired.map(|size| persistent_pty_frame(size, &[]))
            }
        };

        if let Some(frame) = frame {
            (self.callbacks.send)(frame);
        }
    }

    fn run(self: &Arc<Self>) {
        loop {
            enum NextAction {
                Done,
                Resize(Size),
                Ready {
                    queued: Vec<Vec<u8>>,
                    should_interact: bool,
                },
                Write {
                    data: Vec<u8>,
                    generation: u64,
                },
            }

            let action = {
                let mut state = self.state.lock().unwrap();
                if state.writing || state.stopped {
                    NextAction::Done
                } else {
                    match state.queue.pop_front() {
                        None => NextAction::Done,
                        Some(Step::Resize(size)) => {
                            state.canonical = Some(size);
                            NextAction::Resize(size)
                        }
                        Some(Step::Ready) => {
                            state.restored = true;
                            let queued = std::mem::take(&mut state.pending);
                            state.pending_bytes = 0;
                            let should_interact =
                                queued.is_empty() && (state.controller || state.wants_control);
                            state.wants_control = false;
                            NextAction::Ready {
                                queued,
                                should_interact,
                            }
                        }
                        Some(Step::Output(data)) => {
                            state.writing = true;
                            state.applying_output = true;
                            let generation = state.generation;
                            NextAction::Write { data, generation }
                        }
                    }
                }
            };

            match action {
                NextAction::Done => return,
                NextAction::Resize(size) => {
                    (self.callbacks.resize)(size);
                }
                NextAction::Ready {
                    queued,
                    should_interact,
                } => {
                    for bytes in queued {
                        self.send_input(bytes);
                    }
                    if should_interact {
                        self.interact();
                    }
                }
                NextAction::Write { data, generation } => {
                    let len = data.len();
                    let inner = Arc::clone(self);
                    let done: Box<dyn FnOnce() + Send> = Box::new(move || {
                        let should_run = {
                            let mut state = inner.state.lock().unwrap();
                            if state.stopped {
                                false
                            } else {
                                if generation == state.generation {
                                    state.buffered = state.buffered.saturating_sub(len);
                                }
                                state.writing = false;
                                true
                            }
                        };
                        if should_run {
                            inner.run();
                        }
                    });
                    (self.callbacks.write)(data, done);
                    self.state.lock().unwrap().applying_output = false;
                    return;
                }
            }
        }
    }

    fn push(self: &Arc<Self>, step: Step) {
        let overflow = {
            let mut state = self.state.lock().unwrap();
            if state.stopped {
                return;
            }
            if state.queue.len() >= MAX_STEPS {
                true
            } else if let Step::Output(ref data) = step {
                if state.buffered + data.len() > MAX_BUFFER {
                    true
                } else {
                    state.buffered += data.len();
                    state.queue.push_back(step);
                    false
                }
            } else {
                state.queue.push_back(step);
                false
            }
        };

        if overflow {
            (self.callbacks.overflow)();
            return;
        }
        self.run();
    }

    fn checkpoint(self: &Arc<Self>, value: &str, reset: bool) {
        match base64_to_bytes(value) {
            Ok(data) => {
                let mut bytes = Vec::with_capacity(data.len() + if reset { 2 } else { 0 });
                if reset {
                    bytes.extend_from_slice(&[27, 99]);
                }
                bytes.extend_from_slice(&data);
                self.push(Step::Output(bytes));
            }
            Err(_) => (self.callbacks.incompatible)(),
        }
    }
}

pub struct PersistentConnection {
    inner: Arc<ConnectionInner>,
}

/// Serializes the server's replay, checkpoints and live output before accepting terminal input.
pub fn persistent_connection(input: PersistentConnectionInput) -> PersistentConnection {
    PersistentConnection {
        inner: Arc::new(ConnectionInner {
            callbacks: input,
            state: Mutex::new(ConnectionState::new()),
        }),
    }
}

impl PersistentConnection {
    pub fn restore(&self, snapshot: Snapshot) {
        self.inner.push(Step::Resize(snapshot.size));
        self.inner.checkpoint(&snapshot.checkpoint, true);
    }

    pub fn output(&self, data: Vec<u8>) {
        self.inner.push(Step::Output(data));
    }

    pub fn message(&self, text: &str) {
        let Some(message) = decode_persistent_pty_message(text) else {
            return;
        };
        match message {
            PersistentPtyMessage::Attached {
                input_protocol,
                size,
                role,
            } => {
                if input_protocol != 1 {
                    (self.inner.callbacks.incompatible)();
                    return;
                }
                {
                    let mut state = self.inner.state.lock().unwrap();
                    state.attached = true;
                    state.controller = role.as_deref() == Some("controller");
                }
                self.inner.push(Step::Resize(size));
            }
            PersistentPtyMessage::Resized {
                cols,
                rows,
                checkpoint,
            } => {
                self.inner.push(Step::Resize(Size { cols, rows }));
                self.inner.checkpoint(&checkpoint, true);
            }
            PersistentPtyMessage::ReplayComplete => {
                self.inner.push(Step::Ready);
            }
            PersistentPtyMessage::ControllerChanged { attachment_id } => {
                let should_interact = {
                    let mut state = self.inner.state.lock().unwrap();
                    let previous = state.controller;
                    state.controller = attachment_id == self.inner.callbacks.attachment_id;
                    state.controller && !previous && state.restored
                };
                if should_interact {
                    self.inner.interact();
                }
            }
        }
    }

    pub fn input(&self, value: &str) {
        if self.inner.state.lock().unwrap().applying_output {
            return;
        }
        self.inner.send_input(value.as_bytes().to_vec());
    }

    pub fn size(&self, size: Size) {
        let should_interact = {
            let mut state = self.inner.state.lock().unwrap();
            if state.desired == Some(size) {
                return;
            }
            state.desired = Some(size);
            state.controller && state.restored
        };
        if should_interact {
            self.inner.interact();
        }
    }

    pub fn interact(&self) {
        self.inner.interact();
    }

    pub fn reconnect(&self) {
        let mut state = self.inner.state.lock().unwrap();
        state.generation += 1;
        state.queue.clear();
        state.buffered = 0;
        state.attached = false;
        state.controller = false;
        state.restored = false;
    }

    pub fn dispose(&self) {
        let mut state = self.inner.state.lock().unwrap();
        state.stopped = true;
        state.generation += 1;
        state.queue.clear();
        state.pending.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::base64::bytes_to_base64;
    use std::sync::atomic::{AtomicUsize, Ordering};

    type DoneCallback = Box<dyn FnOnce() + Send>;

    #[test]
    fn restores_and_replays_in_order_before_transmitting_user_input() {
        let calls = Arc::new(Mutex::new(Vec::<String>::new()));
        let callbacks = Arc::new(Mutex::new(VecDeque::<DoneCallback>::new()));
        let sent = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));

        let calls_w = Arc::clone(&calls);
        let callbacks_w = Arc::clone(&callbacks);
        let calls_r = Arc::clone(&calls);
        let sent_s = Arc::clone(&sent);

        let connection = persistent_connection(PersistentConnectionInput {
            attachment_id: "client-1".to_string(),
            write: Box::new(move |data, done| {
                calls_w
                    .lock()
                    .unwrap()
                    .push(format!("write:{}", String::from_utf8_lossy(&data)));
                callbacks_w.lock().unwrap().push_back(done);
            }),
            resize: Box::new(move |size| {
                calls_r
                    .lock()
                    .unwrap()
                    .push(format!("size:{}x{}", size.cols, size.rows));
            }),
            send: Box::new(move |frame| {
                sent_s.lock().unwrap().push(frame);
            }),
            overflow: Box::new(|| panic!("unexpected overflow")),
            incompatible: Box::new(|| panic!("unexpected protocol")),
        });

        connection.size(Size { cols: 90, rows: 30 });
        connection.restore(Snapshot {
            size: Size { cols: 80, rows: 24 },
            checkpoint: bytes_to_base64(b"snapshot"),
        });
        connection.message(
            r#"{"type":"attached","inputProtocol":1,"info":{"size":{"cols":80,"rows":24}},"role":"controller"}"#,
        );
        connection.output(b"replay".to_vec());
        connection.input("hello");
        connection.message(r#"{"type":"replay_complete"}"#);

        assert!(sent.lock().unwrap().is_empty());
        assert_eq!(
            *calls.lock().unwrap(),
            vec!["size:80x24", "write:\x1bcsnapshot"]
        );

        let done1 = callbacks.lock().unwrap().pop_front().unwrap();
        done1();
        assert_eq!(
            *calls.lock().unwrap(),
            vec!["size:80x24", "write:\x1bcsnapshot", "size:80x24", "write:replay"]
        );

        let done2 = callbacks.lock().unwrap().pop_front().unwrap();
        done2();
        let frames = sent.lock().unwrap();
        assert_eq!(frames.len(), 1);
        assert_eq!(&frames[0][..5], &[1, 0, 90, 0, 30]);
        assert_eq!(&frames[0][5..], b"hello");

        connection.dispose();
    }

    #[test]
    fn bounds_output_if_the_renderer_cannot_keep_up() {
        let overflow = Arc::new(AtomicUsize::new(0));
        let overflow_cb = Arc::clone(&overflow);

        let connection = persistent_connection(PersistentConnectionInput {
            attachment_id: "slow".to_string(),
            write: Box::new(|_, _| {}),
            resize: Box::new(|_| {}),
            send: Box::new(|_| {}),
            overflow: Box::new(move || {
                overflow_cb.fetch_add(1, Ordering::SeqCst);
            }),
            incompatible: Box::new(|| panic!("unexpected protocol")),
        });

        connection.output(vec![0u8; 4 * 1024 * 1024]);
        connection.output(vec![0u8; 1]);
        assert_eq!(overflow.load(Ordering::SeqCst), 1);
        connection.dispose();
    }

    #[test]
    fn reconnection_keeps_unsent_input_and_ignores_completion_of_an_obsolete_render() {
        let callbacks = Arc::new(Mutex::new(VecDeque::<DoneCallback>::new()));
        let sent = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));

        let callbacks_w = Arc::clone(&callbacks);
        let sent_s = Arc::clone(&sent);

        let connection = persistent_connection(PersistentConnectionInput {
            attachment_id: "client".to_string(),
            write: Box::new(move |_data, done| {
                callbacks_w.lock().unwrap().push_back(done);
            }),
            resize: Box::new(|_| {}),
            send: Box::new(move |frame| {
                sent_s.lock().unwrap().push(frame);
            }),
            overflow: Box::new(|| panic!("unexpected overflow")),
            incompatible: Box::new(|| panic!("unexpected protocol")),
        });

        let attached = r#"{"type":"attached","inputProtocol":1,"info":{"size":{"cols":80,"rows":24}}}"#;
        connection.restore(Snapshot {
            size: Size { cols: 80, rows: 24 },
            checkpoint: bytes_to_base64(b"old"),
        });
        connection.input("queued");
        connection.reconnect();
        connection.restore(Snapshot {
            size: Size { cols: 80, rows: 24 },
            checkpoint: bytes_to_base64(b"new"),
        });
        connection.message(attached);
        connection.message(r#"{"type":"replay_complete"}"#);

        assert_eq!(callbacks.lock().unwrap().len(), 1);
        let done1 = callbacks.lock().unwrap().pop_front().unwrap();
        done1();
        assert!(sent.lock().unwrap().is_empty());
        assert_eq!(callbacks.lock().unwrap().len(), 1);

        let done2 = callbacks.lock().unwrap().pop_front().unwrap();
        done2();
        let frames = sent.lock().unwrap();
        assert_eq!(frames.len(), 1);
        assert_eq!(&frames[0][5..], b"queued");
    }
}
