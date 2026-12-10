//! 1:1 port of `packages/session-ui/src/components/markdown-worker.ts`.

use crate::session_ui::components::markdown_stream::Projection;
use crate::session_ui::components::markdown_worker_machine::{
    INITIAL_MARKDOWN_WORKER_STATE, MarkdownWorkerEffect, MarkdownWorkerEvent,
    MarkdownWorkerMachineState, WorkerRejectReason, transition_markdown_worker,
};
use crate::session_ui::components::markdown_worker_protocol::{
    MarkdownWorkerRequest, MarkdownWorkerResponse, MarkdownWorkerState,
};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::rc::Rc;
use tokio::sync::oneshot;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkdownWorkerDisposedError;

impl fmt::Display for MarkdownWorkerDisposedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Markdown worker request disposed")
    }
}

impl std::error::Error for MarkdownWorkerDisposedError {}

pub const MARKDOWN_WORKER_DISPOSED: MarkdownWorkerDisposedError = MarkdownWorkerDisposedError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkdownWorkerSupersededError;

impl fmt::Display for MarkdownWorkerSupersededError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Markdown worker request superseded")
    }
}

impl std::error::Error for MarkdownWorkerSupersededError {}

pub const MARKDOWN_WORKER_SUPERSEDED: MarkdownWorkerSupersededError = MarkdownWorkerSupersededError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkdownWorkerUnavailableError(pub String);

impl fmt::Display for MarkdownWorkerUnavailableError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for MarkdownWorkerUnavailableError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkdownWorkerError {
    Disposed,
    Superseded,
    Unavailable(String),
    Error(String),
}

impl fmt::Display for MarkdownWorkerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Disposed => fmt::Display::fmt(&MARKDOWN_WORKER_DISPOSED, f),
            Self::Superseded => fmt::Display::fmt(&MARKDOWN_WORKER_SUPERSEDED, f),
            Self::Unavailable(msg) | Self::Error(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for MarkdownWorkerError {}

fn rejection(reason: WorkerRejectReason) -> MarkdownWorkerError {
    match reason {
        WorkerRejectReason::Disposed => MarkdownWorkerError::Disposed,
        WorkerRejectReason::Superseded => MarkdownWorkerError::Superseded,
        WorkerRejectReason::Unavailable { message } => MarkdownWorkerError::Unavailable(message),
        WorkerRejectReason::Error { message } => MarkdownWorkerError::Error(message),
    }
}

pub type MessageHandler = Box<dyn FnMut(MarkdownWorkerResponse)>;
pub type ErrorHandler = Box<dyn FnMut(Option<String>)>;
pub type MessageErrorHandler = Box<dyn FnMut()>;
pub type TimerCallback = Box<dyn FnOnce()>;
pub type ParseSettle = Box<dyn FnOnce(Result<String, MarkdownWorkerError>)>;

/// The part of a `Worker` the client uses.
pub trait MarkdownWorkerPort {
    fn set_on_message(&mut self, handler: Option<MessageHandler>);
    fn set_on_error(&mut self, handler: Option<ErrorHandler>);
    fn set_on_message_error(&mut self, handler: Option<MessageErrorHandler>);
    fn post_message(&mut self, message: MarkdownWorkerRequest) -> Result<(), String>;
    fn terminate(&mut self);
}

/// Host timer abstraction (`setTimeout` / `clearTimeout`) for deterministic testing and runtime injection.
pub trait WorkerTimerHost {
    fn set_timeout(&mut self, delay_ms: u64, callback: TimerCallback) -> u64;
    fn clear_timeout(&mut self, id: u64);
}

/// Lightweight abort signal mirror for `parse_markdown`.
#[derive(Clone, Default)]
pub struct WorkerAbortController {
    inner: Rc<RefCell<AbortState>>,
}

#[derive(Default)]
struct AbortState {
    aborted: bool,
    listeners: Vec<(u64, Box<dyn FnOnce()>)>,
    next_id: u64,
}

#[derive(Clone)]
pub struct WorkerAbortSignal {
    inner: Rc<RefCell<AbortState>>,
}

impl WorkerAbortController {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn signal(&self) -> WorkerAbortSignal {
        WorkerAbortSignal {
            inner: Rc::clone(&self.inner),
        }
    }

    pub fn abort(&self) {
        let listeners = {
            let mut state = self.inner.borrow_mut();
            if state.aborted {
                return;
            }
            state.aborted = true;
            std::mem::take(&mut state.listeners)
        };
        for (_, cb) in listeners {
            cb();
        }
    }
}

impl WorkerAbortSignal {
    pub fn aborted(&self) -> bool {
        self.inner.borrow().aborted
    }

    fn add_listener(&self, cb: Box<dyn FnOnce()>) -> u64 {
        let mut state = self.inner.borrow_mut();
        state.next_id += 1;
        let id = state.next_id;
        state.listeners.push((id, cb));
        id
    }

    fn remove_listener(&self, id: u64) {
        self.inner.borrow_mut().listeners.retain(|(lid, _)| *lid != id);
    }
}

enum Resolver {
    Parse(ParseSettle),
    Project(oneshot::Sender<Result<Projection, MarkdownWorkerError>>),
    Highlight(oneshot::Sender<Result<MarkdownWorkerState, MarkdownWorkerError>>),
}

impl Resolver {
    fn reject(self, error: MarkdownWorkerError) {
        match self {
            Self::Parse(settle) => settle(Err(error)),
            Self::Project(tx) => {
                let _ = tx.send(Err(error));
            }
            Self::Highlight(tx) => {
                let _ = tx.send(Err(error));
            }
        }
    }
}

struct Run<W: MarkdownWorkerPort> {
    worker: Rc<RefCell<W>>,
    watchdog: Option<u64>,
}

type SpawnFn<W> = Box<dyn FnMut() -> Result<Rc<RefCell<W>>, String>>;

struct ClientInner<W: MarkdownWorkerPort, T: WorkerTimerHost> {
    state: MarkdownWorkerMachineState,
    queue: VecDeque<MarkdownWorkerEvent>,
    draining: bool,
    resolvers: HashMap<u64, Resolver>,
    runs: HashMap<u64, Run<W>>,
    spawn: SpawnFn<W>,
    timers: Rc<RefCell<T>>,
}

fn state_issued(state: &MarkdownWorkerMachineState) -> u64 {
    match state {
        MarkdownWorkerMachineState::Idle { issued, .. }
        | MarkdownWorkerMachineState::Failed { issued, .. } => *issued,
        MarkdownWorkerMachineState::Ready(ready) => ready.issued,
    }
}

/// Runs the markdown worker machine: spawns workers, posts requests and settles each caller's future.
pub struct MarkdownWorkerClient<W: MarkdownWorkerPort + 'static, T: WorkerTimerHost + 'static> {
    inner: Rc<RefCell<ClientInner<W, T>>>,
}

impl<W: MarkdownWorkerPort + 'static, T: WorkerTimerHost + 'static> Clone
    for MarkdownWorkerClient<W, T>
{
    fn clone(&self) -> Self {
        Self {
            inner: Rc::clone(&self.inner),
        }
    }
}

pub fn create_markdown_worker_client<W, T, S>(
    spawn: S,
    timers: Rc<RefCell<T>>,
) -> MarkdownWorkerClient<W, T>
where
    W: MarkdownWorkerPort + 'static,
    T: WorkerTimerHost + 'static,
    S: FnMut() -> Result<Rc<RefCell<W>>, String> + 'static,
{
    MarkdownWorkerClient {
        inner: Rc::new(RefCell::new(ClientInner {
            state: INITIAL_MARKDOWN_WORKER_STATE,
            queue: VecDeque::new(),
            draining: false,
            resolvers: HashMap::new(),
            runs: HashMap::new(),
            spawn: Box::new(spawn),
            timers,
        })),
    }
}

impl<W: MarkdownWorkerPort + 'static, T: WorkerTimerHost + 'static> MarkdownWorkerClient<W, T> {
    fn dispatch(&self, event: MarkdownWorkerEvent) {
        {
            let mut inner = self.inner.borrow_mut();
            inner.queue.push_back(event);
            // An effect can dispatch while effects run (a worker that fails to construct); the outer loop drains it next.
            if inner.draining {
                return;
            }
            inner.draining = true;
        }

        loop {
            let next_event = {
                let mut inner = self.inner.borrow_mut();
                match inner.queue.pop_front() {
                    Some(ev) => ev,
                    None => {
                        inner.draining = false;
                        break;
                    }
                }
            };

            let effects = {
                let mut inner = self.inner.borrow_mut();
                let transition = transition_markdown_worker(&inner.state, next_event);
                inner.state = transition.state;
                transition.effects
            };

            for effect in effects {
                self.perform(effect);
            }
        }
    }

    // Every request takes the next id in every state, so its resolver is in place before any effect can settle it.
    fn request(&self, event: MarkdownWorkerEvent, resolver: Resolver) -> u64 {
        let id = {
            let mut inner = self.inner.borrow_mut();
            let id = state_issued(&inner.state) + 1;
            inner.resolvers.insert(id, resolver);
            id
        };
        self.dispatch(event);
        id
    }

    fn perform(&self, effect: MarkdownWorkerEffect) {
        match effect {
            MarkdownWorkerEffect::SpawnWorker { attempt } => self.start(attempt),
            MarkdownWorkerEffect::CloseWorker { attempt } => {
                let (removed, timers) = {
                    let mut inner = self.inner.borrow_mut();
                    (inner.runs.remove(&attempt), Rc::clone(&inner.timers))
                };
                if let Some(current) = removed {
                    if let Some(timer_id) = current.watchdog {
                        timers.borrow_mut().clear_timeout(timer_id);
                    }
                    let mut worker = current.worker.borrow_mut();
                    worker.set_on_message(None);
                    worker.set_on_error(None);
                    worker.set_on_message_error(None);
                    worker.terminate();
                }
            }
            MarkdownWorkerEffect::Post { attempt, message } => {
                let worker = self
                    .inner
                    .borrow()
                    .runs
                    .get(&attempt)
                    .map(|run| Rc::clone(&run.worker));
                if let Some(worker) = worker {
                    // An effect that fails must not stall later requests.
                    let _ = worker.borrow_mut().post_message(message);
                }
            }
            MarkdownWorkerEffect::ArmWatchdog { attempt, delay } => {
                let (prev_watchdog, timers) = {
                    let mut inner = self.inner.borrow_mut();
                    let Some(run) = inner.runs.get_mut(&attempt) else {
                        return;
                    };
                    (run.watchdog.take(), Rc::clone(&inner.timers))
                };
                if let Some(timer_id) = prev_watchdog {
                    timers.borrow_mut().clear_timeout(timer_id);
                }
                let client = self.clone();
                let timer_id = timers.borrow_mut().set_timeout(
                    delay,
                    Box::new(move || {
                        client.dispatch(MarkdownWorkerEvent::WatchdogFired { attempt });
                    }),
                );
                if let Some(run) = self.inner.borrow_mut().runs.get_mut(&attempt) {
                    run.watchdog = Some(timer_id);
                }
            }
            MarkdownWorkerEffect::ScheduleRetry { attempt, delay } => {
                let timers = Rc::clone(&self.inner.borrow().timers);
                let client = self.clone();
                timers.borrow_mut().set_timeout(
                    delay,
                    Box::new(move || {
                        client.dispatch(MarkdownWorkerEvent::RetryReady { attempt });
                    }),
                );
            }
            MarkdownWorkerEffect::Reject { ids, reason } => {
                let error = rejection(reason);
                for id in ids {
                    let resolver = self.inner.borrow_mut().resolvers.remove(&id);
                    if let Some(resolver) = resolver {
                        resolver.reject(error.clone());
                    }
                }
            }
            MarkdownWorkerEffect::ResolveParse { id, html } => {
                let resolver = self.inner.borrow_mut().resolvers.remove(&id);
                if let Some(Resolver::Parse(settle)) = resolver {
                    settle(Ok(html));
                }
            }
            MarkdownWorkerEffect::ResolveProject { id, projection } => {
                let resolver = self.inner.borrow_mut().resolvers.remove(&id);
                if let Some(Resolver::Project(tx)) = resolver {
                    let _ = tx.send(Ok(projection));
                }
            }
            MarkdownWorkerEffect::ResolveHighlight { id, value } => {
                let resolver = self.inner.borrow_mut().resolvers.remove(&id);
                if let Some(Resolver::Highlight(tx)) = resolver {
                    let _ = tx.send(Ok(value));
                }
            }
        }
    }

    fn start(&self, attempt: u64) {
        let spawned = {
            let mut inner = self.inner.borrow_mut();
            (inner.spawn)()
        };
        let worker = match spawned {
            Ok(worker) => worker,
            Err(message) => {
                self.dispatch(MarkdownWorkerEvent::WorkerSpawnFailed { attempt, message });
                return;
            }
        };

        self.inner.borrow_mut().runs.insert(
            attempt,
            Run {
                worker: Rc::clone(&worker),
                watchdog: None,
            },
        );

        let client_msg = self.clone();
        let client_err = self.clone();
        let client_msg_err = self.clone();
        let mut w = worker.borrow_mut();
        w.set_on_message(Some(Box::new(move |response| {
            client_msg.dispatch(MarkdownWorkerEvent::WorkerMessage { attempt, response });
        })));
        w.set_on_error(Some(Box::new(move |message| {
            let msg = message
                .filter(|m| !m.is_empty())
                .unwrap_or_else(|| "Markdown highlighting worker failed".to_owned());
            client_err.dispatch(MarkdownWorkerEvent::WorkerCrashed {
                attempt,
                message: msg,
            });
        })));
        w.set_on_message_error(Some(Box::new(move || {
            client_msg_err.dispatch(MarkdownWorkerEvent::WorkerCrashed {
                attempt,
                message: "Markdown worker response failed".to_owned(),
            });
        })));
    }

    /// Callers that cancel by id need no AbortController, listener or channel per parse.
    pub fn start_parse(&self, text: impl Into<String>, settle: ParseSettle) -> u64 {
        self.request(
            MarkdownWorkerEvent::ParseRequested { text: text.into() },
            Resolver::Parse(settle),
        )
    }

    pub fn abort_parse(&self, id: u64) {
        self.dispatch(MarkdownWorkerEvent::ParseAborted { id });
    }

    pub fn parse_markdown(
        &self,
        text: impl Into<String>,
        signal: Option<&WorkerAbortSignal>,
    ) -> oneshot::Receiver<Result<String, MarkdownWorkerError>> {
        let (tx, rx) = oneshot::channel();
        if let Some(sig) = signal
            && sig.aborted()
        {
            let _ = tx.send(Err(MarkdownWorkerError::Disposed));
            return rx;
        }

        let Some(sig) = signal else {
            self.start_parse(
                text,
                Box::new(move |res| {
                    let _ = tx.send(res);
                }),
            );
            return rx;
        };

        let id_cell: Rc<RefCell<Option<u64>>> = Rc::new(RefCell::new(None));
        let listener_id_cell: Rc<RefCell<Option<u64>>> = Rc::new(RefCell::new(None));

        let client_abort = self.clone();
        let id_for_abort = Rc::clone(&id_cell);
        let listener_id = sig.add_listener(Box::new(move || {
            if let Some(id) = *id_for_abort.borrow() {
                client_abort.abort_parse(id);
            }
        }));
        *listener_id_cell.borrow_mut() = Some(listener_id);

        let sig_cleanup = sig.clone();
        let id = self.start_parse(
            text,
            Box::new(move |res| {
                if let Some(lid) = listener_id_cell.borrow_mut().take() {
                    sig_cleanup.remove_listener(lid);
                }
                let _ = tx.send(res);
            }),
        );
        *id_cell.borrow_mut() = Some(id);
        rx
    }

    pub fn project_markdown(
        &self,
        key: impl Into<String>,
        text: impl Into<String>,
        live: bool,
    ) -> oneshot::Receiver<Result<Projection, MarkdownWorkerError>> {
        let (tx, rx) = oneshot::channel();
        self.request(
            MarkdownWorkerEvent::ProjectRequested {
                key: key.into(),
                text: text.into(),
                live,
            },
            Resolver::Project(tx),
        );
        rx
    }

    pub fn dispose_markdown_projection(&self, key: impl Into<String>) {
        self.dispatch(MarkdownWorkerEvent::ProjectDisposed { key: key.into() });
    }

    pub fn highlight_streaming_code(
        &self,
        key: impl Into<String>,
        text: impl Into<String>,
        language: impl Into<String>,
        complete: bool,
    ) -> oneshot::Receiver<Result<MarkdownWorkerState, MarkdownWorkerError>> {
        let (tx, rx) = oneshot::channel();
        self.request(
            MarkdownWorkerEvent::HighlightRequested {
                key: key.into(),
                text: text.into(),
                language: language.into(),
                complete,
            },
            Resolver::Highlight(tx),
        );
        rx
    }

    pub fn dispose_streaming_code(&self, key: impl Into<String>) {
        self.dispatch(MarkdownWorkerEvent::HighlightDisposed { key: key.into() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_ui::components::markdown_worker_machine::{
        WORKER_BOOT_TIMEOUT_MS, WORKER_HANG_TIMEOUT_MS, WORKER_RETRY_DELAY_MS,
    };
    use crate::session_ui::components::markdown_worker_protocol::HighlightWorkerResponse;

    type PostHook = Box<dyn FnMut(&mut Vec<MarkdownWorkerRequest>, MarkdownWorkerRequest) -> Result<(), String>>;

    struct FakeWorker {
        onmessage: Option<MessageHandler>,
        onerror: Option<ErrorHandler>,
        onmessageerror: Option<MessageErrorHandler>,
        posted: Vec<MarkdownWorkerRequest>,
        terminated: bool,
        post_hook: Option<PostHook>,
    }

    impl FakeWorker {
        fn new() -> Rc<RefCell<Self>> {
            Rc::new(RefCell::new(Self {
                onmessage: None,
                onerror: None,
                onmessageerror: None,
                posted: Vec::new(),
                terminated: false,
                post_hook: None,
            }))
        }

        fn reply(worker: &Rc<RefCell<Self>>, response: MarkdownWorkerResponse) {
            let cb = worker.borrow_mut().onmessage.take();
            if let Some(mut f) = cb {
                f(response);
                // Re-install only if not cleared during dispatch (e.g. close-worker).
                let mut w = worker.borrow_mut();
                if !w.terminated && w.onmessage.is_none() {
                    w.onmessage = Some(f);
                }
            }
        }

        fn crash(worker: &Rc<RefCell<Self>>, message: &str) {
            let cb = worker.borrow_mut().onerror.take();
            if let Some(mut f) = cb {
                f(Some(message.to_owned()));
                let mut w = worker.borrow_mut();
                if !w.terminated && w.onerror.is_none() {
                    w.onerror = Some(f);
                }
            }
        }
    }

    impl MarkdownWorkerPort for FakeWorker {
        fn set_on_message(&mut self, handler: Option<MessageHandler>) {
            self.onmessage = handler;
        }

        fn set_on_error(&mut self, handler: Option<ErrorHandler>) {
            self.onerror = handler;
        }

        fn set_on_message_error(&mut self, handler: Option<MessageErrorHandler>) {
            self.onmessageerror = handler;
        }

        fn post_message(&mut self, message: MarkdownWorkerRequest) -> Result<(), String> {
            if let Some(ref mut hook) = self.post_hook {
                return hook(&mut self.posted, message);
            }
            self.posted.push(message);
            Ok(())
        }

        fn terminate(&mut self) {
            self.terminated = true;
        }
    }

    #[derive(Default)]
    struct FakeTimers {
        now: u64,
        next_id: u64,
        pending: Vec<(u64, u64, TimerCallback)>,
    }

    impl FakeTimers {
        fn new() -> Rc<RefCell<Self>> {
            Rc::new(RefCell::new(Self::default()))
        }

        fn advance(timers: &Rc<RefCell<Self>>, ms: u64) {
            let target = timers.borrow().now + ms;
            loop {
                let next_idx = {
                    let t = timers.borrow();
                    t.pending
                        .iter()
                        .enumerate()
                        .filter(|(_, (_, fire_at, _))| *fire_at <= target)
                        .min_by_key(|(_, (id, fire_at, _))| (*fire_at, *id))
                        .map(|(idx, _)| idx)
                };
                let Some(idx) = next_idx else {
                    timers.borrow_mut().now = target;
                    break;
                };
                let (_, fire_at, cb) = {
                    let mut t = timers.borrow_mut();
                    let entry = t.pending.remove(idx);
                    t.now = entry.1;
                    entry
                };
                let _ = fire_at;
                cb();
            }
        }
    }

    impl WorkerTimerHost for FakeTimers {
        fn set_timeout(&mut self, delay_ms: u64, callback: TimerCallback) -> u64 {
            self.next_id += 1;
            let id = self.next_id;
            let fire_at = self.now + delay_ms;
            self.pending.push((id, fire_at, callback));
            id
        }

        fn clear_timeout(&mut self, id: u64) {
            self.pending.retain(|(tid, _, _)| *tid != id);
        }
    }

    fn highlight(id: u64, key: &str) -> MarkdownWorkerResponse {
        MarkdownWorkerResponse::Highlight(HighlightWorkerResponse {
            id,
            key: key.to_owned(),
            language: "ts".to_owned(),
            reset: true,
            stable: vec![],
            unstable: vec![("const x".to_owned(), String::new())],
        })
    }

    type FakeWorkers = Rc<RefCell<Vec<Rc<RefCell<FakeWorker>>>>>;

    fn start_default() -> (
        MarkdownWorkerClient<FakeWorker, FakeTimers>,
        FakeWorkers,
        Rc<RefCell<FakeTimers>>,
    ) {
        let workers = Rc::new(RefCell::new(Vec::new()));
        let timers = FakeTimers::new();
        let workers_spawn = Rc::clone(&workers);
        let client = create_markdown_worker_client(
            move || {
                let w = FakeWorker::new();
                workers_spawn.borrow_mut().push(Rc::clone(&w));
                Ok(w)
            },
            Rc::clone(&timers),
        );
        (client, workers, timers)
    }

    #[tokio::test]
    async fn crashed_worker_rejects_requests_cools_down_then_new_worker_serves() {
        let (client, workers, timers) = start_default();
        let pending = client.highlight_streaming_code("code", "const x", "ts", false);
        let first = Rc::clone(&workers.borrow()[0]);

        FakeWorker::crash(&first, "boom");
        let err = pending.await.unwrap().unwrap_err();
        assert_eq!(err.to_string(), "boom");
        assert!(first.borrow().terminated);
        assert!(first.borrow().onmessage.is_none());

        let during_cooldown = client
            .highlight_streaming_code("code", "const x", "ts", false)
            .await
            .unwrap()
            .unwrap_err();
        assert!(matches!(
            during_cooldown,
            MarkdownWorkerError::Unavailable(_)
        ));
        assert_eq!(workers.borrow().len(), 1);

        // A reply the dead worker had already queued reaches nothing.
        FakeWorker::reply(&first, highlight(1, "code"));

        FakeTimers::advance(&timers, WORKER_RETRY_DELAY_MS);
        let retried = client.highlight_streaming_code("code", "const x", "ts", false);
        assert_eq!(workers.borrow().len(), 2);
        let second = Rc::clone(&workers.borrow()[1]);
        FakeWorker::reply(&second, highlight(3, "code"));
        let result = retried.await.unwrap().unwrap();
        assert_eq!(
            result.unstable,
            vec![("const x".to_owned(), String::new())]
        );
    }

    #[tokio::test]
    async fn worker_that_cannot_be_constructed_rejects_as_unavailable_and_retries_after_cooldown() {
        let timers = FakeTimers::new();
        let allow_spawn = Rc::new(RefCell::new(false));
        let spawn_calls = Rc::new(RefCell::new(0usize));

        let allow_clone = Rc::clone(&allow_spawn);
        let calls_clone = Rc::clone(&spawn_calls);
        let client = create_markdown_worker_client(
            move || {
                *calls_clone.borrow_mut() += 1;
                if *allow_clone.borrow() {
                    Ok(FakeWorker::new())
                } else {
                    Err("blocked".to_owned())
                }
            },
            Rc::clone(&timers),
        );

        assert!(matches!(
            client.project_markdown("p", "text", true).await.unwrap(),
            Err(MarkdownWorkerError::Unavailable(_))
        ));
        assert!(matches!(
            client.project_markdown("p", "text", true).await.unwrap(),
            Err(MarkdownWorkerError::Unavailable(_))
        ));
        assert_eq!(*spawn_calls.borrow(), 1);

        FakeTimers::advance(&timers, WORKER_RETRY_DELAY_MS);
        *allow_spawn.borrow_mut() = true;
        let _rx = client.project_markdown("p", "text", true);
        assert_eq!(*spawn_calls.borrow(), 2);
    }

    #[tokio::test]
    async fn slow_cold_start_is_not_hang_and_later_stall_fails_after_hang_window() {
        let (client, workers, timers) = start_default();
        let ctrl1 = WorkerAbortController::new();
        let first = client.parse_markdown("# hi", Some(&ctrl1.signal()));

        FakeTimers::advance(&timers, WORKER_HANG_TIMEOUT_MS * 2);
        assert!(!workers.borrow()[0].borrow().terminated);
        let first_worker = Rc::clone(&workers.borrow()[0]);
        FakeWorker::reply(
            &first_worker,
            MarkdownWorkerResponse::Parse {
                id: 1,
                html: "<h1>hi</h1>".to_owned(),
            },
        );
        assert_eq!(first.await.unwrap().unwrap(), "<h1>hi</h1>");

        let ctrl2 = WorkerAbortController::new();
        let stalled = client.parse_markdown("text", Some(&ctrl2.signal()));
        // The boot window's timer is still pending; it re-arms with the hang window, which then runs out.
        FakeTimers::advance(&timers, WORKER_BOOT_TIMEOUT_MS);
        FakeTimers::advance(&timers, WORKER_HANG_TIMEOUT_MS);
        let err = stalled.await.unwrap().unwrap_err();
        assert_eq!(err.to_string(), "Markdown worker timed out");
        assert!(first_worker.borrow().terminated);
    }

    #[tokio::test]
    async fn worker_that_never_replies_fails_when_boot_window_ends() {
        let (client, workers, timers) = start_default();
        let ctrl = WorkerAbortController::new();
        let pending = client.parse_markdown("# hi", Some(&ctrl.signal()));

        FakeTimers::advance(&timers, WORKER_BOOT_TIMEOUT_MS);
        let err = pending.await.unwrap().unwrap_err();
        assert_eq!(err.to_string(), "Markdown worker timed out");
        assert!(workers.borrow()[0].borrow().terminated);
    }

    #[tokio::test]
    async fn aborted_parse_rejects_as_disposed_and_drops_workers_later_reply() {
        let (client, workers, _timers) = start_default();
        let controller = WorkerAbortController::new();
        let pending = client.parse_markdown("# hi", Some(&controller.signal()));

        controller.abort();
        assert_eq!(pending.await.unwrap(), Err(MarkdownWorkerError::Disposed));
        let worker = Rc::clone(&workers.borrow()[0]);
        FakeWorker::reply(
            &worker,
            MarkdownWorkerResponse::Parse {
                id: 1,
                html: "<h1>hi</h1>".to_owned(),
            },
        );

        let ctrl2 = WorkerAbortController::new();
        let next = client.parse_markdown("text", Some(&ctrl2.signal()));
        FakeWorker::reply(
            &worker,
            MarkdownWorkerResponse::Parse {
                id: 2,
                html: "<p>text</p>".to_owned(),
            },
        );
        assert_eq!(next.await.unwrap().unwrap(), "<p>text</p>");
    }

    #[tokio::test]
    async fn effect_that_throws_does_not_stall_later_requests() {
        let workers = Rc::new(RefCell::new(Vec::new()));
        let timers = FakeTimers::new();
        let workers_spawn = Rc::clone(&workers);
        let client = create_markdown_worker_client(
            move || {
                let worker = FakeWorker::new();
                worker.borrow_mut().post_hook = Some(Box::new(|posted, message| {
                    if let MarkdownWorkerRequest::Highlight { ref key, .. } = message
                        && key == "a"
                    {
                        return Err("could not clone".to_owned());
                    }
                    posted.push(message);
                    Ok(())
                }));
                workers_spawn.borrow_mut().push(Rc::clone(&worker));
                Ok(worker)
            },
            Rc::clone(&timers),
        );

        let _first = client.highlight_streaming_code("a", "x", "ts", false);
        let second = client.highlight_streaming_code("b", "y", "ts", false);

        let worker = Rc::clone(&workers.borrow()[0]);
        FakeWorker::reply(&worker, highlight(2, "b"));
        let result = second.await.unwrap().unwrap();
        assert_eq!(
            result.unstable,
            vec![("const x".to_owned(), String::new())]
        );
    }
}
