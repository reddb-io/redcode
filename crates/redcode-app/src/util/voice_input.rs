//! 1:1 port of `packages/util/src/voice-input.ts`.
//!
//! A recording owns one draft snapshot; late results can never follow focus to another draft.

use crate::util::voice_realtime::{VoiceRealtimeAccess, VoiceRealtimeFinish};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoicePhase {
    #[default]
    Idle,
    Preparing,
    Recording,
    Transcribing,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceError {
    Permission,
    Unavailable,
    Capture,
    Transcription,
    Changed,
    Empty,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VoiceState {
    pub phase: VoicePhase,
    pub seconds: u64,
    pub level: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<VoiceError>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transcript: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub retry: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftSnapshot {
    pub owner: String,
    pub revision: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceOpError {
    pub name: String,
    pub message: String,
}

impl VoiceOpError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            name: "Error".to_owned(),
            message: message.into(),
        }
    }

    pub fn dom(name: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            message: message.into(),
        }
    }
}

/// Shared cancellation signal analogous to JS `AbortController`/`AbortSignal`.
#[derive(Clone, Default)]
pub struct AbortHandle {
    inner: Rc<RefCell<AbortInner>>,
}

#[derive(Default)]
struct AbortInner {
    aborted: bool,
    listeners: Vec<Box<dyn FnOnce()>>,
}

impl AbortHandle {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_aborted(&self) -> bool {
        self.inner.borrow().aborted
    }

    pub fn abort(&self) {
        let listeners = {
            let mut inner = self.inner.borrow_mut();
            if inner.aborted {
                return;
            }
            inner.aborted = true;
            std::mem::take(&mut inner.listeners)
        };
        for listener in listeners {
            listener();
        }
    }

    pub fn on_abort(&self, listener: impl FnOnce() + 'static) {
        let mut inner = self.inner.borrow_mut();
        if inner.aborted {
            drop(inner);
            listener();
        } else {
            inner.listeners.push(Box::new(listener));
        }
    }
}

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T>>>;
pub type SamplesCallback = Box<dyn FnMut(&[u8])>;

pub struct RecorderStartOptions {
    pub signal: AbortHandle,
    pub device: Option<String>,
    pub update: Box<dyn FnMut(u64, f64)>,
    pub finish: Box<dyn FnMut()>,
    pub samples: Option<SamplesCallback>,
}

pub trait VoiceRecorderClient {
    fn start(&mut self, options: RecorderStartOptions) -> BoxFuture<Result<(), VoiceOpError>>;
    fn stop(&mut self) -> BoxFuture<Result<Vec<u8>, VoiceOpError>>;
    fn cancel(&mut self);
}

pub trait VoiceRealtimeClient {
    fn start(
        &mut self,
        access: VoiceRealtimeAccess,
        signal: AbortHandle,
    ) -> BoxFuture<Result<(), VoiceOpError>>;
    fn send(&mut self, pcm: &[u8]);
    fn finish(&mut self) -> BoxFuture<VoiceRealtimeFinish>;
    fn cancel(&mut self);
    fn text(&self) -> String;
}

pub type RecorderFactory = Box<dyn FnMut() -> Rc<RefCell<dyn VoiceRecorderClient>>>;
pub type ReadDraftFn = Box<dyn FnMut() -> DraftSnapshot>;
pub type PrepareFn = Box<dyn FnMut() -> BoxFuture<Result<Option<VoiceRealtimeAccess>, VoiceOpError>>>;
pub type RealtimeFactory =
    Box<dyn FnMut(Box<dyn FnMut(String)>) -> Rc<RefCell<dyn VoiceRealtimeClient>>>;
pub type TranscribeFn =
    Box<dyn FnMut(Vec<u8>, AbortHandle) -> BoxFuture<Result<String, VoiceOpError>>>;
pub type InsertFn = Box<dyn FnMut(String)>;
pub type ChangeFn = Box<dyn FnMut(&VoiceState)>;

pub struct VoiceInputConfig {
    pub recorder: RecorderFactory,
    pub read: ReadDraftFn,
    pub prepare: PrepareFn,
    pub realtime: Option<RealtimeFactory>,
    pub transcribe: TranscribeFn,
    pub insert: InsertFn,
    pub change: ChangeFn,
}

struct VoiceInputInner {
    config: VoiceInputConfig,
    op_seq: u64,
    operation: Option<(u64, AbortHandle)>,
    recorder: Option<Rc<RefCell<dyn VoiceRecorderClient>>>,
    captured: Option<DraftSnapshot>,
    audio: Option<Vec<u8>>,
    recovery: String,
    realtime_failure: String,
    live: Option<Rc<RefCell<dyn VoiceRealtimeClient>>>,
    state: VoiceState,
}

impl VoiceInputInner {
    fn is_current(&self, op_id: u64, signal: &AbortHandle) -> bool {
        self.operation.as_ref().is_some_and(|(id, _)| *id == op_id) && !signal.is_aborted()
    }

    fn emit_change(&mut self) {
        let snapshot = self.state.clone();
        (self.config.change)(&snapshot);
    }

    fn set_failed(&mut self, error: VoiceError) {
        self.state.phase = VoicePhase::Error;
        self.state.error = Some(error);
        self.state.level = 0.0;
        self.state.retry = self.audio.is_some();
        self.emit_change();
    }

    fn insert_text(&mut self, text: String) {
        if text.is_empty() {
            if !self.recovery.is_empty() {
                self.state.transcript = Some(self.recovery.clone());
                self.emit_change();
            }
            self.set_failed(VoiceError::Empty);
            return;
        }
        let draft = (self.config.read)();
        let matches = self
            .captured
            .as_ref()
            .is_some_and(|c| c.owner == draft.owner && c.revision == draft.revision);
        if !matches {
            self.state.transcript = Some(text);
            self.emit_change();
            self.set_failed(VoiceError::Changed);
            return;
        }
        (self.config.insert)(text);
        self.audio = None;
        self.state.phase = VoicePhase::Idle;
        self.state.retry = false;
        self.state.transcript = None;
        self.state.live = None;
        self.emit_change();
    }
}

#[derive(Clone)]
pub struct VoiceInputController {
    inner: Rc<RefCell<VoiceInputInner>>,
}

/// A recording owns one draft snapshot; late results can never follow focus to another draft.
pub fn create_voice_input(config: VoiceInputConfig) -> VoiceInputController {
    VoiceInputController {
        inner: Rc::new(RefCell::new(VoiceInputInner {
            config,
            op_seq: 0,
            operation: None,
            recorder: None,
            captured: None,
            audio: None,
            recovery: String::new(),
            realtime_failure: String::new(),
            live: None,
            state: VoiceState::default(),
        })),
    }
}

impl VoiceInputController {
    pub fn state(&self) -> VoiceState {
        self.inner.borrow().state.clone()
    }

    pub fn busy(&self) -> bool {
        matches!(
            self.inner.borrow().state.phase,
            VoicePhase::Preparing | VoicePhase::Recording | VoicePhase::Transcribing
        )
    }

    async fn transcribe_op(&self, op_id: u64, signal: AbortHandle) {
        let fut = {
            let mut inner = self.inner.borrow_mut();
            let Some(audio) = inner.audio.clone() else {
                return;
            };
            inner.state.phase = VoicePhase::Transcribing;
            inner.state.error = None;
            inner.state.detail = None;
            inner.state.level = 0.0;
            inner.state.retry = false;
            inner.emit_change();
            (inner.config.transcribe)(audio, signal.clone())
        };

        match fut.await {
            Ok(raw) => {
                let mut inner = self.inner.borrow_mut();
                if !inner.is_current(op_id, &signal) {
                    return;
                }
                inner.insert_text(raw.trim().to_owned());
            }
            Err(error) => {
                let mut inner = self.inner.borrow_mut();
                if !inner.is_current(op_id, &signal) {
                    return;
                }
                let detail_parts: Vec<&str> = [
                    inner.realtime_failure.as_str(),
                    error.message.as_str(),
                ]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect();
                inner.state.detail = Some(detail_parts.join(" · "));
                if !inner.recovery.is_empty() {
                    inner.state.transcript = Some(inner.recovery.clone());
                }
                inner.set_failed(VoiceError::Transcription);
            }
        }
    }

    pub async fn start(&self, device: Option<String>) {
        if self.busy() {
            return;
        }
        let (op_id, signal, prepare_fut) = {
            let mut inner = self.inner.borrow_mut();
            if let Some((_, old)) = inner.operation.take() {
                old.abort();
            }
            if let Some(old_live) = inner.live.take() {
                old_live.borrow_mut().cancel();
            }
            inner.op_seq += 1;
            let op_id = inner.op_seq;
            let signal = AbortHandle::new();
            inner.operation = Some((op_id, signal.clone()));
            inner.captured = Some((inner.config.read)());
            inner.audio = None;
            inner.recovery.clear();
            inner.realtime_failure.clear();
            inner.state = VoiceState {
                phase: VoicePhase::Preparing,
                seconds: 0,
                level: 0.0,
                error: None,
                detail: None,
                transcript: None,
                live: None,
                retry: false,
            };
            inner.emit_change();
            let fut = (inner.config.prepare)();
            (op_id, signal, fut)
        };

        let mut capture_started = false;
        let result: Result<(), VoiceOpError> = async {
            let access = prepare_fut.await?;
            {
                let mut inner = self.inner.borrow_mut();
                if !inner.is_current(op_id, &signal) {
                    return Ok(());
                }
                let draft = (inner.config.read)();
                let same = inner
                    .captured
                    .as_ref()
                    .is_some_and(|c| c.owner == draft.owner && c.revision == draft.revision);
                if !same {
                    inner.set_failed(VoiceError::Changed);
                    return Ok(());
                }
            }

            if let Some(access) = access {
                let (stream, start_fut) = {
                    let mut inner = self.inner.borrow_mut();
                    let Some(factory) = inner.config.realtime.as_mut() else {
                        return Err(VoiceOpError::new("Realtime transcription unavailable"));
                    };
                    let weak_inner = Rc::clone(&self.inner);
                    let sig_clone = signal.clone();
                    let stream = factory(Box::new(move |text| {
                        let mut st = weak_inner.borrow_mut();
                        if st.is_current(op_id, &sig_clone) {
                            st.state.live = Some(text);
                            st.emit_change();
                        }
                    }));
                    inner.live = Some(Rc::clone(&stream));
                    let fut = stream.borrow_mut().start(access, signal.clone());
                    (stream, fut)
                };
                start_fut.await?;
                if !self.inner.borrow().is_current(op_id, &signal) {
                    stream.borrow_mut().cancel();
                    return Ok(());
                }
            }

            let (capture, start_fut) = {
                let mut inner = self.inner.borrow_mut();
                let capture = (inner.config.recorder)();
                inner.recorder = Some(Rc::clone(&capture));
                let stream = inner.live.clone();
                capture_started = true;

                let upd_inner = Rc::clone(&self.inner);
                let upd_sig = signal.clone();
                let samples_cb: Option<SamplesCallback> = stream.map(|s| {
                    Box::new(move |pcm: &[u8]| s.borrow_mut().send(pcm)) as SamplesCallback
                });

                let fut = capture.borrow_mut().start(RecorderStartOptions {
                    signal: signal.clone(),
                    device,
                    update: Box::new(move |seconds, level| {
                        let mut st = upd_inner.borrow_mut();
                        if st.is_current(op_id, &upd_sig) && st.state.phase == VoicePhase::Recording
                        {
                            st.state.seconds = seconds;
                            st.state.level = level;
                            st.emit_change();
                        }
                    }),
                    finish: Box::new(|| {}),
                    samples: samples_cb,
                });
                (capture, fut)
            };

            start_fut.await?;
            {
                let mut inner = self.inner.borrow_mut();
                if !inner.is_current(op_id, &signal) {
                    capture.borrow_mut().cancel();
                    return Ok(());
                }
                inner.state.phase = VoicePhase::Recording;
                inner.emit_change();
            }
            Ok(())
        }
        .await;

        if let Err(error) = result {
            let mut inner = self.inner.borrow_mut();
            if !inner.is_current(op_id, &signal) {
                return;
            }
            inner.state.detail = Some(error.message.clone());
            if let Some(rec) = inner.recorder.as_ref() {
                rec.borrow_mut().cancel();
            }
            if let Some(stream) = inner.live.take() {
                stream.borrow_mut().cancel();
            }
            let kind = if matches!(error.name.as_str(), "NotAllowedError" | "SecurityError") {
                VoiceError::Permission
            } else if error.message == "unavailable" {
                VoiceError::Unavailable
            } else if capture_started {
                VoiceError::Capture
            } else {
                VoiceError::Transcription
            };
            inner.set_failed(kind);
        }
    }

    pub async fn finish(&self) {
        let (op_id, signal, stop_fut) = {
            let mut inner = self.inner.borrow_mut();
            if inner.state.phase != VoicePhase::Recording {
                return;
            }
            let Some((op_id, signal)) = inner.operation.clone() else {
                return;
            };
            let Some(recorder) = inner.recorder.clone() else {
                return;
            };
            inner.state.phase = VoicePhase::Transcribing;
            inner.state.level = 0.0;
            inner.emit_change();
            let fut = recorder.borrow_mut().stop();
            (op_id, signal, fut)
        };

        let recording = match stop_fut.await {
            Ok(bytes) => bytes,
            Err(_) => {
                let mut inner = self.inner.borrow_mut();
                if inner.is_current(op_id, &signal) {
                    let recovered = inner.live.as_ref().map(|s| s.borrow().text().trim().to_owned());
                    if let Some(stream) = inner.live.take() {
                        stream.borrow_mut().cancel();
                    }
                    if let Some(text) = recovered.filter(|t| !t.is_empty()) {
                        inner.state.transcript = Some(text);
                    }
                    inner.set_failed(VoiceError::Capture);
                }
                return;
            }
        };

        let live_fut = {
            let mut inner = self.inner.borrow_mut();
            if !inner.is_current(op_id, &signal) {
                return;
            }
            inner.audio = Some(recording);
            inner
                .live
                .clone()
                .map(|stream| stream.borrow_mut().finish())
        };

        if let Some(fut) = live_fut {
            let result = fut.await;
            let mut inner = self.inner.borrow_mut();
            if !inner.is_current(op_id, &signal) {
                return;
            }
            inner.live = None;
            let trimmed = result.text.trim().to_owned();
            if result.complete && !trimmed.is_empty() {
                inner.insert_text(trimmed);
                return;
            }
            inner.recovery = trimmed;
            inner.realtime_failure = result.detail.unwrap_or_default();
        }

        self.transcribe_op(op_id, signal).await;
    }

    pub async fn retry(&self) {
        let target = {
            let inner = self.inner.borrow();
            if inner.state.phase != VoicePhase::Error || inner.audio.is_none() {
                return;
            }
            inner.operation.clone()
        };
        if let Some((op_id, signal)) = target {
            self.transcribe_op(op_id, signal).await;
        }
    }

    pub fn cancel(&self) {
        let mut inner = self.inner.borrow_mut();
        if let Some((_, op)) = inner.operation.take() {
            op.abort();
        }
        if let Some(rec) = inner.recorder.take() {
            rec.borrow_mut().cancel();
        }
        if let Some(stream) = inner.live.take() {
            stream.borrow_mut().cancel();
        }
        inner.audio = None;
        inner.recovery.clear();
        inner.realtime_failure.clear();
        inner.state = VoiceState {
            phase: VoicePhase::Idle,
            seconds: 0,
            level: 0.0,
            error: None,
            detail: None,
            transcript: None,
            live: None,
            retry: false,
        };
        inner.emit_change();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

    #[derive(Clone)]
    struct Deferred<T> {
        slot: Rc<RefCell<Option<T>>>,
    }

    impl<T> Deferred<T> {
        fn new() -> Self {
            Self {
                slot: Rc::new(RefCell::new(None)),
            }
        }
        fn resolve(&self, value: T) {
            *self.slot.borrow_mut() = Some(value);
        }
        fn future(&self) -> BoxFuture<T>
        where
            T: 'static,
        {
            struct DeferredFut<T>(Rc<RefCell<Option<T>>>);
            impl<T> Future for DeferredFut<T> {
                type Output = T;
                fn poll(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<T> {
                    match self.0.borrow_mut().take() {
                        Some(v) => Poll::Ready(v),
                        None => Poll::Pending,
                    }
                }
            }
            Box::pin(DeferredFut(Rc::clone(&self.slot)))
        }
    }

    fn noop_waker() -> Waker {
        fn clone(_: *const ()) -> RawWaker {
            RawWaker::new(std::ptr::null(), &VTABLE)
        }
        fn noop(_: *const ()) {}
        static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, noop, noop, noop);
        unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) }
    }

    fn poll_once<F: Future>(fut: &mut Pin<Box<F>>) -> Poll<F::Output> {
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        fut.as_mut().poll(&mut cx)
    }

    fn block_ready<F: Future>(fut: F) -> F::Output {
        let mut boxed = Box::pin(fut);
        match poll_once(&mut boxed) {
            Poll::Ready(v) => v,
            Poll::Pending => panic!("expected future to be ready"),
        }
    }

    struct StubRecorder {
        on_start: Box<dyn FnMut() -> BoxFuture<Result<(), VoiceOpError>>>,
        on_stop: Box<dyn FnMut() -> BoxFuture<Result<Vec<u8>, VoiceOpError>>>,
        on_cancel: Box<dyn FnMut()>,
    }

    impl VoiceRecorderClient for StubRecorder {
        fn start(&mut self, _options: RecorderStartOptions) -> BoxFuture<Result<(), VoiceOpError>> {
            (self.on_start)()
        }
        fn stop(&mut self) -> BoxFuture<Result<Vec<u8>, VoiceOpError>> {
            (self.on_stop)()
        }
        fn cancel(&mut self) {
            (self.on_cancel)()
        }
    }

    struct StubRealtime {
        on_start: Box<dyn FnMut() -> BoxFuture<Result<(), VoiceOpError>>>,
        on_finish: Box<dyn FnMut() -> BoxFuture<VoiceRealtimeFinish>>,
        on_cancel: Box<dyn FnMut()>,
        text_value: String,
    }

    impl VoiceRealtimeClient for StubRealtime {
        fn start(
            &mut self,
            _access: VoiceRealtimeAccess,
            _signal: AbortHandle,
        ) -> BoxFuture<Result<(), VoiceOpError>> {
            (self.on_start)()
        }
        fn send(&mut self, _pcm: &[u8]) {}
        fn finish(&mut self) -> BoxFuture<VoiceRealtimeFinish> {
            (self.on_finish)()
        }
        fn cancel(&mut self) {
            (self.on_cancel)()
        }
        fn text(&self) -> String {
            self.text_value.clone()
        }
    }

    #[test]
    fn releases_capture_before_transcription_preserves_changed_drafts_and_retries_retained_audio() {
        let events = Rc::new(RefCell::new(Vec::<&'static str>::new()));
        let draft = Rc::new(RefCell::new("draft".to_owned()));
        let calls = Rc::new(RefCell::new(0usize));
        let deferred: Deferred<Result<String, VoiceOpError>> = Deferred::new();

        let ev_rec = Rc::clone(&events);
        let draft_read = Rc::clone(&draft);
        let ev_tr = Rc::clone(&events);
        let calls_tr = Rc::clone(&calls);
        let def_tr = deferred.clone();
        let draft_ins = Rc::clone(&draft);

        let voice = create_voice_input(VoiceInputConfig {
            recorder: Box::new(move || {
                let ev1 = Rc::clone(&ev_rec);
                let ev2 = Rc::clone(&ev_rec);
                let ev3 = Rc::clone(&ev_rec);
                Rc::new(RefCell::new(StubRecorder {
                    on_start: Box::new(move || {
                        ev1.borrow_mut().push("record");
                        Box::pin(async { Ok(()) })
                    }),
                    on_stop: Box::new(move || {
                        ev2.borrow_mut().push("released");
                        Box::pin(async { Ok(b"audio".to_vec()) })
                    }),
                    on_cancel: Box::new(move || {
                        ev3.borrow_mut().push("cancel");
                    }),
                }))
            }),
            read: Box::new(move || DraftSnapshot {
                owner: "session-a".into(),
                revision: draft_read.borrow().clone(),
            }),
            prepare: Box::new(|| Box::pin(async { Ok(None) })),
            realtime: None,
            transcribe: Box::new(move |_, _| {
                ev_tr.borrow_mut().push("transcribe");
                let mut c = calls_tr.borrow_mut();
                *c += 1;
                if *c == 1 {
                    Box::pin(async { Err(VoiceOpError::new("offline")) })
                } else {
                    def_tr.future()
                }
            }),
            insert: Box::new(move |text| {
                draft_ins.borrow_mut().push_str(&text);
            }),
            change: Box::new(|_| {}),
        });

        block_ready(voice.start(None));
        assert!(voice.busy());
        block_ready(voice.finish());
        assert_eq!(*events.borrow(), vec!["record", "released", "transcribe"]);
        let st = voice.state();
        assert_eq!(st.phase, VoicePhase::Error);
        assert_eq!(st.error, Some(VoiceError::Transcription));
        assert!(st.retry);

        let mut retry_fut = Box::pin(voice.retry());
        assert!(matches!(poll_once(&mut retry_fut), Poll::Pending));
        *draft.borrow_mut() = "typed while waiting".into();
        deferred.resolve(Ok("spoken".into()));
        assert!(matches!(poll_once(&mut retry_fut), Poll::Ready(())));
        assert_eq!(*draft.borrow(), "typed while waiting");
        let st2 = voice.state();
        assert_eq!(st2.error, Some(VoiceError::Changed));
        assert_eq!(st2.transcript.as_deref(), Some("spoken"));

        voice.cancel();
        let st3 = voice.state();
        assert_eq!(st3.phase, VoicePhase::Idle);
        assert_eq!(st3.transcript, None);
        assert!(!st3.retry);
    }

    #[test]
    fn ignores_late_transcription_after_cancel_or_owner_change() {
        for action in ["cancel", "owner"] {
            let deferred: Deferred<Result<String, VoiceOpError>> = Deferred::new();
            let entered = Rc::new(RefCell::new(false));
            let owner = Rc::new(RefCell::new("a".to_owned()));
            let inserted = Rc::new(RefCell::new(Vec::<String>::new()));

            let owner_read = Rc::clone(&owner);
            let owner_abort = Rc::clone(&owner);
            let entered_tr = Rc::clone(&entered);
            let def_tr = deferred.clone();
            let ins_ref = Rc::clone(&inserted);

            let voice = create_voice_input(VoiceInputConfig {
                recorder: Box::new(|| {
                    Rc::new(RefCell::new(StubRecorder {
                        on_start: Box::new(|| Box::pin(async { Ok(()) })),
                        on_stop: Box::new(|| Box::pin(async { Ok(b"audio".to_vec()) })),
                        on_cancel: Box::new(|| {}),
                    }))
                }),
                read: Box::new(move || DraftSnapshot {
                    owner: owner_read.borrow().clone(),
                    revision: "original".into(),
                }),
                prepare: Box::new(|| Box::pin(async { Ok(None) })),
                realtime: None,
                transcribe: Box::new(move |_, signal| {
                    *entered_tr.borrow_mut() = true;
                    if action == "cancel" {
                        let o = Rc::clone(&owner_abort);
                        signal.on_abort(move || *o.borrow_mut() = "cancelled".into());
                    }
                    def_tr.future()
                }),
                insert: Box::new(move |text| ins_ref.borrow_mut().push(text)),
                change: Box::new(|_| {}),
            });

            block_ready(voice.start(None));
            let mut pending = Box::pin(voice.finish());
            assert!(matches!(poll_once(&mut pending), Poll::Pending));
            assert!(*entered.borrow());
            if action == "cancel" {
                voice.cancel();
            } else {
                *owner.borrow_mut() = "b".into();
            }
            deferred.resolve(Ok("late result".into()));
            assert!(matches!(poll_once(&mut pending), Poll::Ready(())));
            assert!(inserted.borrow().is_empty());
            assert_eq!(
                voice.state().phase,
                if action == "cancel" {
                    VoicePhase::Idle
                } else {
                    VoicePhase::Error
                }
            );
        }
    }

    #[test]
    fn late_microphone_permission_cannot_cancel_a_newer_recording() {
        let pending: Deferred<Result<(), VoiceOpError>> = Deferred::new();
        let started = Rc::new(RefCell::new(false));
        let cancelled = Rc::new(RefCell::new(Vec::<usize>::new()));
        let instance = Rc::new(RefCell::new(0usize));

        let pend_ref = pending.clone();
        let started_ref = Rc::clone(&started);
        let cancel_ref = Rc::clone(&cancelled);
        let inst_ref = Rc::clone(&instance);

        let voice = create_voice_input(VoiceInputConfig {
            recorder: Box::new(move || {
                let mut n = inst_ref.borrow_mut();
                *n += 1;
                let id = *n;
                let pend = pend_ref.clone();
                let st = Rc::clone(&started_ref);
                let canc = Rc::clone(&cancel_ref);
                Rc::new(RefCell::new(StubRecorder {
                    on_start: Box::new(move || {
                        if id == 1 {
                            *st.borrow_mut() = true;
                            pend.future()
                        } else {
                            Box::pin(async { Ok(()) })
                        }
                    }),
                    on_stop: Box::new(|| Box::pin(async { Ok(Vec::new()) })),
                    on_cancel: Box::new(move || canc.borrow_mut().push(id)),
                }))
            }),
            read: Box::new(|| DraftSnapshot {
                owner: "a".into(),
                revision: String::new(),
            }),
            prepare: Box::new(|| Box::pin(async { Ok(None) })),
            realtime: None,
            transcribe: Box::new(|_, _| Box::pin(async { Ok(String::new()) })),
            insert: Box::new(|_| {}),
            change: Box::new(|_| {}),
        });

        let mut first = Box::pin(voice.start(None));
        assert!(matches!(poll_once(&mut first), Poll::Pending));
        assert!(*started.borrow());
        voice.cancel();
        block_ready(voice.start(None));
        pending.resolve(Ok(()));
        assert!(matches!(poll_once(&mut first), Poll::Ready(())));
        assert_eq!(voice.state().phase, VoicePhase::Recording);
        assert_eq!(*cancelled.borrow(), vec![1, 1]);
        voice.cancel();
    }

    #[test]
    fn realtime_falls_back_to_retained_audio_and_preserves_the_partial_transcript_when_offline() {
        type PublishSlot = Rc<RefCell<Option<Box<dyn FnMut(String)>>>>;
        let publish_cb: PublishSlot = Rc::new(RefCell::new(None));
        let calls = Rc::new(RefCell::new(0usize));
        let inserted = Rc::new(RefCell::new(Vec::<String>::new()));

        let pub_ref = Rc::clone(&publish_cb);
        let calls_ref = Rc::clone(&calls);
        let ins_ref = Rc::clone(&inserted);

        let voice = create_voice_input(VoiceInputConfig {
            recorder: Box::new(|| {
                Rc::new(RefCell::new(StubRecorder {
                    on_start: Box::new(|| Box::pin(async { Ok(()) })),
                    on_stop: Box::new(|| Box::pin(async { Ok(b"audio".to_vec()) })),
                    on_cancel: Box::new(|| {}),
                }))
            }),
            read: Box::new(|| DraftSnapshot {
                owner: "session-a".into(),
                revision: "draft".into(),
            }),
            prepare: Box::new(|| {
                Box::pin(async {
                    Ok(Some(VoiceRealtimeAccess {
                        token: "single-use".into(),
                        url: "wss://example.invalid".into(),
                        language: None,
                    }))
                })
            }),
            realtime: Some(Box::new(move |publish| {
                *pub_ref.borrow_mut() = Some(publish);
                Rc::new(RefCell::new(StubRealtime {
                    on_start: Box::new(|| Box::pin(async { Ok(()) })),
                    on_finish: Box::new(|| {
                        Box::pin(async {
                            VoiceRealtimeFinish {
                                text: "partial speech".into(),
                                complete: false,
                                detail: Some("WebSocket closed (code 1006)".into()),
                            }
                        })
                    }),
                    on_cancel: Box::new(|| {}),
                    text_value: "partial speech".into(),
                }))
            })),
            transcribe: Box::new(move |_, _| {
                let mut c = calls_ref.borrow_mut();
                *c += 1;
                if *c == 1 {
                    Box::pin(async { Err(VoiceOpError::new("offline")) })
                } else {
                    Box::pin(async { Ok("complete speech".into()) })
                }
            }),
            insert: Box::new(move |text| ins_ref.borrow_mut().push(text)),
            change: Box::new(|_| {}),
        });

        block_ready(voice.start(None));
        if let Some(cb) = publish_cb.borrow_mut().as_mut() {
            cb("partial speech".into());
        }
        assert_eq!(voice.state().live.as_deref(), Some("partial speech"));
        block_ready(voice.finish());
        let st = voice.state();
        assert_eq!(st.phase, VoicePhase::Error);
        assert_eq!(st.transcript.as_deref(), Some("partial speech"));
        assert!(st.retry);
        assert_eq!(
            st.detail.as_deref(),
            Some("WebSocket closed (code 1006) · offline")
        );
        assert!(inserted.borrow().is_empty());

        block_ready(voice.retry());
        assert_eq!(*inserted.borrow(), vec!["complete speech"]);
        assert_eq!(voice.state().phase, VoicePhase::Idle);
    }

    #[test]
    fn realtime_never_inserts_a_transcript_into_a_changed_draft() {
        let owner = Rc::new(RefCell::new("first".to_owned()));
        let inserted = Rc::new(RefCell::new(Vec::<String>::new()));

        let owner_read = Rc::clone(&owner);
        let ins_ref = Rc::clone(&inserted);

        let voice = create_voice_input(VoiceInputConfig {
            recorder: Box::new(|| {
                Rc::new(RefCell::new(StubRecorder {
                    on_start: Box::new(|| Box::pin(async { Ok(()) })),
                    on_stop: Box::new(|| Box::pin(async { Ok(b"audio".to_vec()) })),
                    on_cancel: Box::new(|| {}),
                }))
            }),
            read: Box::new(move || DraftSnapshot {
                owner: owner_read.borrow().clone(),
                revision: "draft".into(),
            }),
            prepare: Box::new(|| {
                Box::pin(async {
                    Ok(Some(VoiceRealtimeAccess {
                        token: "single-use".into(),
                        url: "wss://example.invalid".into(),
                        language: None,
                    }))
                })
            }),
            realtime: Some(Box::new(|_| {
                Rc::new(RefCell::new(StubRealtime {
                    on_start: Box::new(|| Box::pin(async { Ok(()) })),
                    on_finish: Box::new(|| {
                        Box::pin(async {
                            VoiceRealtimeFinish {
                                text: "spoken".into(),
                                complete: true,
                                detail: None,
                            }
                        })
                    }),
                    on_cancel: Box::new(|| {}),
                    text_value: "spoken".into(),
                }))
            })),
            transcribe: Box::new(|_, _| {
                Box::pin(async { Err(VoiceOpError::new("unexpected batch fallback")) })
            }),
            insert: Box::new(move |text| ins_ref.borrow_mut().push(text)),
            change: Box::new(|_| {}),
        });

        block_ready(voice.start(None));
        *owner.borrow_mut() = "second".into();
        block_ready(voice.finish());
        assert!(inserted.borrow().is_empty());
        let st = voice.state();
        assert_eq!(st.error, Some(VoiceError::Changed));
        assert_eq!(st.transcript.as_deref(), Some("spoken"));
    }

    #[test]
    fn a_late_realtime_connection_cannot_cancel_the_next_recording() {
        let pending: Deferred<Result<(), VoiceOpError>> = Deferred::new();
        let started = Rc::new(RefCell::new(false));
        let cancelled = Rc::new(RefCell::new(Vec::<usize>::new()));
        let instance = Rc::new(RefCell::new(0usize));

        let pend_ref = pending.clone();
        let started_ref = Rc::clone(&started);
        let cancel_ref = Rc::clone(&cancelled);
        let inst_ref = Rc::clone(&instance);

        let voice = create_voice_input(VoiceInputConfig {
            recorder: Box::new(|| {
                Rc::new(RefCell::new(StubRecorder {
                    on_start: Box::new(|| Box::pin(async { Ok(()) })),
                    on_stop: Box::new(|| Box::pin(async { Ok(Vec::new()) })),
                    on_cancel: Box::new(|| {}),
                }))
            }),
            read: Box::new(|| DraftSnapshot {
                owner: "a".into(),
                revision: String::new(),
            }),
            prepare: Box::new(|| {
                Box::pin(async {
                    Ok(Some(VoiceRealtimeAccess {
                        token: "one-use".into(),
                        url: "wss://example.invalid".into(),
                        language: None,
                    }))
                })
            }),
            realtime: Some(Box::new(move |_| {
                let mut n = inst_ref.borrow_mut();
                *n += 1;
                let id = *n;
                let pend = pend_ref.clone();
                let st = Rc::clone(&started_ref);
                let canc = Rc::clone(&cancel_ref);
                Rc::new(RefCell::new(StubRealtime {
                    on_start: Box::new(move || {
                        if id == 1 {
                            *st.borrow_mut() = true;
                            pend.future()
                        } else {
                            Box::pin(async { Ok(()) })
                        }
                    }),
                    on_finish: Box::new(|| {
                        Box::pin(async {
                            VoiceRealtimeFinish {
                                text: String::new(),
                                complete: false,
                                detail: None,
                            }
                        })
                    }),
                    on_cancel: Box::new(move || canc.borrow_mut().push(id)),
                    text_value: String::new(),
                }))
            })),
            transcribe: Box::new(|_, _| Box::pin(async { Ok(String::new()) })),
            insert: Box::new(|_| {}),
            change: Box::new(|_| {}),
        });

        let mut first = Box::pin(voice.start(None));
        assert!(matches!(poll_once(&mut first), Poll::Pending));
        assert!(*started.borrow());
        voice.cancel();
        block_ready(voice.start(None));
        pending.resolve(Ok(()));
        assert!(matches!(poll_once(&mut first), Poll::Ready(())));
        assert_eq!(voice.state().phase, VoicePhase::Recording);
        assert_eq!(*cancelled.borrow(), vec![1, 1]);
        voice.cancel();
    }
}
