//! 1:1 port of `packages/app/src/runtime/server/request-queue.ts`.

use crate::runtime::server::request_queue_machine::{
    REQUEST_QUEUE_LIMIT, REQUEST_QUEUE_SLOW_LIMIT, REQUEST_STALL_MS, RequestClassification,
    RequestQueueConfig, RequestQueueEffect, RequestQueueEvent, RequestQueueState,
    RequestStallSnapshot, classify_request, create_request_queue_state, is_request_inflight,
    select_inflight_count, select_queue_disposed, select_queued_count, transition_request_queue,
};
use crate::session::requests::websearch::AbortSignal;
use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use url::Url;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

const REQUEST_HEADERS_TIMEOUT_MS: u64 = 60_000;
const SETUP_REQUEST_HEADERS_TIMEOUT_MS: u64 = 10 * 60_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RequestQueueError {
    Abort(String),
    Timeout(String),
    Other(String),
}

impl RequestQueueError {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Abort(_) => "AbortError",
            Self::Timeout(_) => "TimeoutError",
            Self::Other(_) => "Error",
        }
    }
}

impl fmt::Display for RequestQueueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Abort(m) | Self::Timeout(m) | Self::Other(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for RequestQueueError {}

#[derive(Clone, Debug)]
pub struct QueuedHttpRequest {
    pub method: String,
    pub url: String,
    pub signal: Option<AbortSignal>,
}

pub type FetchFn<R> =
    Arc<dyn Fn(String, String, AbortSignal) -> BoxFuture<Result<R, RequestQueueError>> + Send + Sync>;
pub type StallLogFn = Arc<dyn Fn(&str, RequestStallSnapshot) + Send + Sync>;
pub type NowMsFn = Arc<dyn Fn() -> f64 + Send + Sync>;

pub struct RequestQueueInput<R: Send + 'static> {
    pub fetch: FetchFn<R>,
    pub limit: Option<usize>,
    pub slow_limit: Option<usize>,
    pub stall_ms: Option<f64>,
    pub headers_timeout_ms: Option<u64>,
    pub setup_headers_timeout_ms: Option<u64>,
    pub log: Option<StallLogFn>,
    pub now: Option<NowMsFn>,
}

fn system_now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

struct Waiter {
    tx: Option<oneshot::Sender<Result<(), RequestQueueError>>>,
}

struct Inner {
    queue: RequestQueueState,
    watcher: Option<JoinHandle<()>>,
    waiters: HashMap<u64, Waiter>,
    controllers: HashMap<u64, AbortSignal>,
}

pub struct RequestQueue<R: Send + 'static> {
    base: FetchFn<R>,
    config: RequestQueueConfig,
    headers_timeout_ms: u64,
    setup_headers_timeout_ms: u64,
    log: StallLogFn,
    now: NowMsFn,
    inner: Arc<Mutex<Inner>>,
}

impl<R: Send + 'static> Clone for RequestQueue<R> {
    fn clone(&self) -> Self {
        Self {
            base: self.base.clone(),
            config: self.config,
            headers_timeout_ms: self.headers_timeout_ms,
            setup_headers_timeout_ms: self.setup_headers_timeout_ms,
            log: self.log.clone(),
            now: self.now.clone(),
            inner: self.inner.clone(),
        }
    }
}

impl<R: Send + 'static> RequestQueue<R> {
    fn dispatch(&self, event: RequestQueueEvent) {
        let effects = {
            let mut inner = self.inner.lock().unwrap();
            let prev = std::mem::replace(&mut inner.queue, RequestQueueState::Disposed);
            let result = transition_request_queue(prev, event, self.config);
            inner.queue = result.state;
            result.effects
        };
        for effect in effects {
            self.run_effect(effect);
        }
    }

    fn run_effect(&self, effect: RequestQueueEffect) {
        match effect {
            RequestQueueEffect::RequestStart { id } => {
                if let Some(mut waiter) = self.inner.lock().unwrap().waiters.remove(&id)
                    && let Some(tx) = waiter.tx.take()
                {
                    let _ = tx.send(Ok(()));
                }
            }
            RequestQueueEffect::RequestCancel { ids } => {
                let mut cancel_waiters = Vec::new();
                let mut cancel_signals = Vec::new();
                {
                    let mut inner = self.inner.lock().unwrap();
                    for id in ids {
                        if let Some(waiter) = inner.waiters.remove(&id) {
                            cancel_waiters.push(waiter);
                        }
                        if let Some(sig) = inner.controllers.get(&id).cloned() {
                            cancel_signals.push(sig);
                        }
                    }
                }
                for mut waiter in cancel_waiters {
                    if let Some(tx) = waiter.tx.take() {
                        let _ = tx.send(Err(RequestQueueError::Abort(
                            "The operation was aborted.".into(),
                        )));
                    }
                }
                for sig in cancel_signals {
                    sig.abort();
                }
            }
            RequestQueueEffect::LogStall { data } => {
                (self.log)("server thrashing detected", data);
            }
            RequestQueueEffect::WatcherStart { delay_ms } => {
                let mut inner = self.inner.lock().unwrap();
                if let Some(old) = inner.watcher.take() {
                    old.abort();
                }
                let this = self.clone();
                let ms = delay_ms.max(0.0).round() as u64;
                if let Ok(handle) = tokio::runtime::Handle::try_current() {
                    inner.watcher = Some(handle.spawn(async move {
                        tokio::time::sleep(Duration::from_millis(ms)).await;
                        let now = (this.now)();
                        this.dispatch(RequestQueueEvent::WatchDue { now });
                    }));
                }
            }
            RequestQueueEffect::WatcherStop => {
                if let Some(old) = self.inner.lock().unwrap().watcher.take() {
                    old.abort();
                }
            }
        }
    }

    pub fn inflight(&self) -> usize {
        select_inflight_count(&self.inner.lock().unwrap().queue)
    }

    pub fn queued(&self) -> usize {
        select_queued_count(&self.inner.lock().unwrap().queue)
    }

    pub fn dispose(&self) {
        self.dispatch(RequestQueueEvent::Disposed);
    }

    /// Initiates a managed request synchronously (occupying a free slot or enqueueing before
    /// returning the future, matching JS `queue.fetch(...)`).
    pub fn fetch(&self, req: QueuedHttpRequest) -> BoxFuture<Result<R, RequestQueueError>> {
        let parsed = match Url::parse(&req.url) {
            Ok(url) => url,
            Err(e) => return Box::pin(async move { Err(RequestQueueError::Other(e.to_string())) }),
        };
        let classification = classify_request(&req.method, &parsed);
        let caller_signal = req.signal.unwrap_or_default();

        let (slow, setup, priority) = match classification {
            RequestClassification::Bypass => {
                return (self.base)(req.method, req.url, caller_signal);
            }
            RequestClassification::Managed {
                slow,
                setup,
                priority,
            } => (slow, setup, priority),
        };

        if caller_signal.is_aborted() || select_queue_disposed(&self.inner.lock().unwrap().queue) {
            return Box::pin(async {
                Err(RequestQueueError::Abort("The operation was aborted.".into()))
            });
        }

        let id = match self.inner.lock().unwrap().queue {
            RequestQueueState::Running { next_id, .. }
            | RequestQueueState::Queued { next_id, .. } => next_id,
            RequestQueueState::Disposed => {
                return Box::pin(async {
                    Err(RequestQueueError::Abort("The operation was aborted.".into()))
                });
            }
        };

        let now = (self.now)();
        self.dispatch(RequestQueueEvent::RequestArrived {
            method: req.method.clone(),
            url: req.url.clone(),
            slow,
            priority,
            now,
        });

        let already_inflight = is_request_inflight(&self.inner.lock().unwrap().queue, id);

        if already_inflight {
            return self.start_inflight(id, req.method, req.url, setup, caller_signal);
        }

        // Enqueue waiter synchronously before returning the future.
        let (tx, rx) = oneshot::channel();
        self.inner
            .lock()
            .unwrap()
            .waiters
            .insert(id, Waiter { tx: Some(tx) });

        let this = self.clone();
        let method = req.method;
        let url = req.url;
        Box::pin(async move {
            let slot_res = tokio::select! {
                biased;
                () = caller_signal.cancelled() => {
                    this.inner.lock().unwrap().waiters.remove(&id);
                    let now = (this.now)();
                    this.dispatch(RequestQueueEvent::RequestAborted { id, now });
                    return Err(RequestQueueError::Abort("The operation was aborted.".into()));
                }
                res = rx => res,
            };

            match slot_res {
                Ok(Ok(())) => {}
                Ok(Err(e)) => return Err(e),
                Err(_) => {
                    return Err(RequestQueueError::Abort(
                        "The operation was aborted.".into(),
                    ));
                }
            }

            if caller_signal.is_aborted()
                || select_queue_disposed(&this.inner.lock().unwrap().queue)
            {
                let now = (this.now)();
                this.dispatch(RequestQueueEvent::RequestAborted { id, now });
                return Err(RequestQueueError::Abort(
                    "The operation was aborted.".into(),
                ));
            }

            this.start_inflight(id, method, url, setup, caller_signal)
                .await
        })
    }

    fn start_inflight(
        &self,
        id: u64,
        method: String,
        url: String,
        setup: bool,
        caller_signal: AbortSignal,
    ) -> BoxFuture<Result<R, RequestQueueError>> {
        let controller = AbortSignal::new();
        self.inner
            .lock()
            .unwrap()
            .controllers
            .insert(id, controller.clone());

        let deadline_ms = if setup {
            self.setup_headers_timeout_ms
        } else {
            self.headers_timeout_ms
        };

        // Call `base` synchronously so the underlying request starts before returning.
        let base_fut = (self.base)(method, url, controller.clone());
        let this = self.clone();
        Box::pin(async move {
            let timed_out = Arc::new(Mutex::new(false));
            let timed_out_ref = timed_out.clone();
            let ctrl_for_timeout = controller.clone();
            let timeout_handle = tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(deadline_ms)).await;
                *timed_out_ref.lock().unwrap() = true;
                ctrl_for_timeout.abort();
            });

            let ctrl_for_caller = controller.clone();
            let caller_abort_handle = tokio::spawn(async move {
                caller_signal.cancelled().await;
                ctrl_for_caller.abort();
            });

            let res = base_fut.await;
            timeout_handle.abort();
            caller_abort_handle.abort();

            this.inner.lock().unwrap().controllers.remove(&id);
            let now = (this.now)();
            this.dispatch(RequestQueueEvent::RequestSettled { id, now });

            match res {
                Ok(ok) => Ok(ok),
                Err(_) if *timed_out.lock().unwrap() => Err(RequestQueueError::Timeout(
                    "Timed out waiting for the server to respond".into(),
                )),
                Err(e) => Err(e),
            }
        })
    }
}

pub fn create_request_queue<R: Send + 'static>(input: RequestQueueInput<R>) -> RequestQueue<R> {
    RequestQueue {
        base: input.fetch,
        config: RequestQueueConfig {
            limit: input.limit.unwrap_or(REQUEST_QUEUE_LIMIT),
            slow_limit: input.slow_limit.unwrap_or(REQUEST_QUEUE_SLOW_LIMIT),
            stall_ms: input.stall_ms.unwrap_or(REQUEST_STALL_MS),
        },
        headers_timeout_ms: input.headers_timeout_ms.unwrap_or(REQUEST_HEADERS_TIMEOUT_MS),
        setup_headers_timeout_ms: input
            .setup_headers_timeout_ms
            .unwrap_or(SETUP_REQUEST_HEADERS_TIMEOUT_MS),
        log: input.log.unwrap_or_else(|| Arc::new(|_, _| {})),
        now: input.now.unwrap_or_else(|| Arc::new(system_now_ms)),
        inner: Arc::new(Mutex::new(Inner {
            queue: create_request_queue_state(),
            watcher: None,
            waiters: HashMap::new(),
            controllers: HashMap::new(),
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::request_queue_machine::RequestStallItem;

    struct PendingReq {
        url: String,
        signal: AbortSignal,
        tx: Option<oneshot::Sender<Result<String, RequestQueueError>>>,
    }

    impl PendingReq {
        fn resolve(&mut self) {
            if let Some(tx) = self.tx.take() {
                let _ = tx.send(Ok("ok".into()));
            }
        }
    }

    struct Harness {
        queue: RequestQueue<String>,
        pending: Arc<Mutex<Vec<PendingReq>>>,
        logs: Arc<Mutex<Vec<(String, RequestStallSnapshot)>>>,
        clock: Arc<Mutex<f64>>,
    }

    impl Harness {
        fn started_paths(&self) -> Vec<String> {
            self.pending
                .lock()
                .unwrap()
                .iter()
                .map(|p| Url::parse(&p.url).unwrap().path().to_string())
                .collect()
        }

        fn resolve_at(&self, index: usize) {
            self.pending.lock().unwrap()[index].resolve();
        }

        fn resolve_all(&self) {
            for item in self.pending.lock().unwrap().iter_mut() {
                item.resolve();
            }
        }

        fn tick(&self, ms: f64) {
            *self.clock.lock().unwrap() += ms;
        }
    }

    fn setup(
        limit: Option<usize>,
        slow_limit: Option<usize>,
        stall_ms: Option<f64>,
        headers_timeout_ms: Option<u64>,
        setup_headers_timeout_ms: Option<u64>,
    ) -> Harness {
        let pending = Arc::new(Mutex::new(Vec::<PendingReq>::new()));
        let logs = Arc::new(Mutex::new(Vec::<(String, RequestStallSnapshot)>::new()));
        let clock = Arc::new(Mutex::new(0.0f64));

        let pending_ref = pending.clone();
        let logs_ref = logs.clone();
        let clock_ref = clock.clone();

        let queue = create_request_queue(RequestQueueInput {
            limit: Some(limit.unwrap_or(2)),
            slow_limit,
            stall_ms,
            headers_timeout_ms,
            setup_headers_timeout_ms,
            now: Some(Arc::new(move || *clock_ref.lock().unwrap())),
            log: Some(Arc::new(move |msg, data| {
                logs_ref.lock().unwrap().push((msg.to_string(), data));
            })),
            fetch: Arc::new(move |_method, url, signal| {
                let (tx, rx) = oneshot::channel();
                pending_ref.lock().unwrap().push(PendingReq {
                    url,
                    signal: signal.clone(),
                    tx: Some(tx),
                });
                Box::pin(async move {
                    tokio::select! {
                        biased;
                        () = signal.cancelled() => Err(RequestQueueError::Abort("aborted".into())),
                        res = rx => res.unwrap_or_else(|_| Err(RequestQueueError::Abort("dropped".into()))),
                    }
                })
            }),
        });

        Harness {
            queue,
            pending,
            logs,
            clock,
        }
    }

    async fn settle() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }

    fn get(url: &str) -> QueuedHttpRequest {
        QueuedHttpRequest {
            method: "GET".into(),
            url: url.into(),
            signal: None,
        }
    }

    #[tokio::test]
    async fn starts_a_free_slot_before_the_caller_continues_its_synchronous_work() {
        let h = setup(None, None, None, None, None);
        let resp = h.queue.fetch(get("http://server/api/session"));
        assert_eq!(h.started_paths(), vec!["/api/session"]);
        assert_eq!(h.queue.inflight(), 1);
        h.resolve_at(0);
        assert_eq!(resp.await.unwrap(), "ok");
        assert_eq!(h.queue.inflight(), 0);
    }

    #[tokio::test]
    async fn releases_a_free_slot_without_sending_an_already_aborted_request() {
        let h = setup(None, None, None, None, None);
        let signal = AbortSignal::new();
        signal.abort();
        let err = h
            .queue
            .fetch(QueuedHttpRequest {
                method: "GET".into(),
                url: "http://server/api/session".into(),
                signal: Some(signal),
            })
            .await
            .unwrap_err();
        assert_eq!(err.name(), "AbortError");
        assert!(h.pending.lock().unwrap().is_empty());
        assert_eq!(h.queue.inflight(), 0);
    }

    #[tokio::test]
    async fn caps_concurrent_requests_and_starts_queued_ones_as_slots_free_up() {
        let h = setup(None, None, None, None, None);
        let a = tokio::spawn(h.queue.fetch(get("http://server/api/a")));
        let b = tokio::spawn(h.queue.fetch(get("http://server/api/b")));
        let c = tokio::spawn(h.queue.fetch(get("http://server/api/c")));
        settle().await;
        assert_eq!(h.started_paths(), vec!["/api/a", "/api/b"]);
        assert_eq!(h.queue.queued(), 1);
        h.resolve_at(0);
        settle().await;
        assert_eq!(h.started_paths(), vec!["/api/a", "/api/b", "/api/c"]);
        h.resolve_all();
        a.await.unwrap().unwrap();
        b.await.unwrap().unwrap();
        c.await.unwrap().unwrap();
        assert_eq!(h.queue.inflight(), 0);
    }

    #[tokio::test]
    async fn slow_endpoints_hold_at_most_their_share_of_slots_so_small_reads_go_first() {
        let h = setup(Some(4), Some(2), None, None, None);
        let paths = [
            "/api/vcs?location[directory]=%2Fa",
            "/api/vcs/diff?location[directory]=%2Fa",
            "/api/worktree",
            "/api/session/ses_1",
            "/api/vcsx",
        ];
        let handles: Vec<_> = paths
            .into_iter()
            .map(|p| tokio::spawn(h.queue.fetch(get(&format!("http://server{p}")))))
            .collect();
        settle().await;
        assert_eq!(
            h.started_paths(),
            vec!["/api/vcs", "/api/vcs/diff", "/api/session/ses_1", "/api/vcsx"]
        );
        assert_eq!(h.queue.inflight(), 4);
        assert_eq!(h.queue.queued(), 1);
        h.resolve_at(2);
        settle().await;
        assert_eq!(
            h.started_paths(),
            vec!["/api/vcs", "/api/vcs/diff", "/api/session/ses_1", "/api/vcsx"]
        );
        h.resolve_at(0);
        settle().await;
        assert_eq!(
            h.started_paths(),
            vec![
                "/api/vcs",
                "/api/vcs/diff",
                "/api/session/ses_1",
                "/api/vcsx",
                "/api/worktree"
            ]
        );
        h.resolve_all();
        for handle in handles {
            handle.await.unwrap().unwrap();
        }
        assert_eq!(h.queue.inflight(), 0);
    }

    #[tokio::test]
    async fn never_counts_the_event_stream_against_the_budget() {
        let h = setup(Some(1), None, None, None, None);
        let _a = tokio::spawn(h.queue.fetch(get("http://server/api/session")));
        let _b = tokio::spawn(h.queue.fetch(get("http://server/api/event")));
        settle().await;
        let mut paths = h.started_paths();
        paths.sort();
        assert_eq!(paths, vec!["/api/event", "/api/session"]);
        assert_eq!(h.queue.inflight(), 1);
    }

    #[tokio::test]
    async fn aborted_requests_leave_the_queue_while_the_server_is_still_blocked() {
        let h = setup(Some(1), None, None, None, None);
        let signal = AbortSignal::new();
        let first = tokio::spawn(h.queue.fetch(get("http://server/api/first")));
        let second = tokio::spawn(h.queue.fetch(QueuedHttpRequest {
            method: "GET".into(),
            url: "http://server/api/second".into(),
            signal: Some(signal.clone()),
        }));
        assert_eq!(h.queue.queued(), 1);
        signal.abort();
        settle().await;
        assert_eq!(h.queue.queued(), 0);
        assert_eq!(second.await.unwrap().unwrap_err().name(), "AbortError");
        assert_eq!(h.queue.inflight(), 1);
        h.resolve_at(0);
        first.await.unwrap().unwrap();
        assert_eq!(h.started_paths(), vec!["/api/first"]);
        assert_eq!(h.queue.inflight(), 0);
    }

    #[tokio::test]
    async fn disposing_cancels_queued_and_in_flight_requests_and_rejects_later_ones() {
        let h = setup(Some(1), None, None, None, None);
        let a = tokio::spawn(h.queue.fetch(get("http://server/api/a")));
        let b = tokio::spawn(h.queue.fetch(get("http://server/api/b")));
        h.queue.dispose();
        assert_eq!(a.await.unwrap().unwrap_err().name(), "AbortError");
        assert_eq!(b.await.unwrap().unwrap_err().name(), "AbortError");
        assert_eq!(h.queue.inflight(), 0);
        assert_eq!(
            h.queue
                .fetch(get("http://server/api/c"))
                .await
                .unwrap_err()
                .name(),
            "AbortError"
        );
    }

    #[tokio::test]
    async fn a_request_the_server_never_answers_times_out_and_frees_its_slot() {
        let h = setup(Some(1), None, None, Some(50), None);
        let dead = tokio::spawn(h.queue.fetch(get("http://server/api/dead")));
        let next = tokio::spawn(h.queue.fetch(get("http://server/api/next")));
        assert_eq!(h.queue.queued(), 1);
        assert_eq!(dead.await.unwrap().unwrap_err().name(), "TimeoutError");
        while h.pending.lock().unwrap().len() < 2 {
            tokio::task::yield_now().await;
        }
        assert_eq!(h.started_paths(), vec!["/api/dead", "/api/next"]);
        h.resolve_at(1);
        assert_eq!(next.await.unwrap().unwrap(), "ok");
        assert_eq!(h.queue.inflight(), 0);
    }

    #[tokio::test]
    async fn worktree_creation_gets_the_setup_deadline_while_other_worktree_requests_keep_normal() {
        let h = setup(Some(4), Some(4), None, Some(15), Some(250));
        let create = tokio::spawn(h.queue.fetch(QueuedHttpRequest {
            method: "POST".into(),
            url: "http://server/api/worktree?location[directory]=%2Fa".into(),
            signal: None,
        }));
        let o1 = tokio::spawn(h.queue.fetch(get(
            "http://server/api/worktree?location[directory]=%2Fa",
        )));
        let o2 = tokio::spawn(h.queue.fetch(QueuedHttpRequest {
            method: "POST".into(),
            url: "http://server/api/worktree/refresh?location[directory]=%2Fa".into(),
            signal: None,
        }));
        let o3 = tokio::spawn(h.queue.fetch(QueuedHttpRequest {
            method: "DELETE".into(),
            url: "http://server/api/worktree?location[directory]=%2Fa".into(),
            signal: None,
        }));

        assert_eq!(o1.await.unwrap().unwrap_err().name(), "TimeoutError");
        assert_eq!(o2.await.unwrap().unwrap_err().name(), "TimeoutError");
        assert_eq!(o3.await.unwrap().unwrap_err().name(), "TimeoutError");
        assert!(!h.pending.lock().unwrap()[0].signal.is_aborted());
        h.resolve_at(0);
        assert_eq!(create.await.unwrap().unwrap(), "ok");
        assert_eq!(h.queue.inflight(), 0);
    }

    #[tokio::test]
    async fn caller_aborts_still_reach_the_underlying_request() {
        let h = setup(Some(1), None, None, None, None);
        let signal = AbortSignal::new();
        let req = tokio::spawn(h.queue.fetch(QueuedHttpRequest {
            method: "GET".into(),
            url: "http://server/api/slow".into(),
            signal: Some(signal.clone()),
        }));
        settle().await;
        assert!(!h.pending.lock().unwrap()[0].signal.is_aborted());
        signal.abort();
        settle().await;
        assert!(h.pending.lock().unwrap()[0].signal.is_aborted());
        assert_eq!(req.await.unwrap().unwrap_err().name(), "AbortError");
        assert_eq!(h.queue.inflight(), 0);
    }

    #[tokio::test]
    async fn a_burst_that_drains_promptly_is_not_thrashing() {
        let h = setup(None, None, Some(5.0), None, None);
        let handles: Vec<_> = (0..12)
            .map(|i| tokio::spawn(h.queue.fetch(get(&format!("http://server/api/{i}")))))
            .collect();
        settle().await;
        assert_eq!(h.queue.queued(), 10);
        for _ in 0..6 {
            h.resolve_all();
            settle().await;
        }
        for handle in handles {
            handle.await.unwrap().unwrap();
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(h.logs.lock().unwrap().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn logs_what_is_in_flight_and_queued_once_per_burst_after_requests_stall() {
        let h = setup(None, None, Some(5.0), None, None);
        let _r1 = tokio::spawn(
            h.queue
                .fetch(get("http://server/api/worktree?location[directory]=%2Fa")),
        );
        h.tick(50.0);
        let _r2 = tokio::spawn(
            h.queue
                .fetch(get("http://server/api/worktree?location[directory]=%2Fb")),
        );
        h.tick(50.0);
        let _r3 = tokio::spawn(
            h.queue
                .fetch(get("http://server/api/worktree?location[directory]=%2Fc")),
        );
        h.tick(100.0);
        let _r4 = tokio::spawn(h.queue.fetch(get("http://server/api/info")));
        assert!(h.logs.lock().unwrap().is_empty());

        h.tick(2_000.0);
        tokio::time::sleep(Duration::from_millis(25)).await;
        assert_eq!(
            *h.logs.lock().unwrap(),
            vec![(
                "server thrashing detected".to_string(),
                RequestStallSnapshot {
                    limit: 2,
                    inflight: vec![
                        RequestStallItem {
                            method: "GET".into(),
                            url: "http://server/api/worktree?location[directory]=%2Fa".into(),
                            ms: 2_200.0,
                        },
                        RequestStallItem {
                            method: "GET".into(),
                            url: "http://server/api/worktree?location[directory]=%2Fb".into(),
                            ms: 2_150.0,
                        },
                    ],
                    queued: vec![
                        RequestStallItem {
                            method: "GET".into(),
                            url: "http://server/api/worktree?location[directory]=%2Fc".into(),
                            ms: 2_100.0,
                        },
                        RequestStallItem {
                            method: "GET".into(),
                            url: "http://server/api/info".into(),
                            ms: 2_000.0,
                        },
                    ],
                },
            )]
        );

        h.tick(2_000.0);
        tokio::time::sleep(Duration::from_millis(25)).await;
        assert_eq!(h.logs.lock().unwrap().len(), 1);

        h.tick(10_000.0);
        tokio::time::sleep(Duration::from_millis(25)).await;
        assert_eq!(h.logs.lock().unwrap().len(), 2);
        h.queue.dispose();
    }
}
