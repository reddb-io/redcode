//! 1:1 port of `packages/gui-extensions/src/microsoft-office/worker-rpc.ts`.

use crate::session::requests::websearch::AbortSignal;
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, oneshot};

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// A transferable resource (e.g. a bitmap) whose memory must be closed if a reply is dropped.
pub trait TransferableResource: Send + Sync {
    fn close(&self);
}

/// A value a method returns with resources to move to the caller rather than copy.
pub struct Transfer<T> {
    pub value: T,
    pub transfer: Vec<Arc<dyn TransferableResource>>,
}

impl<T> Transfer<T> {
    pub fn new(value: T, transfer: Vec<Arc<dyn TransferableResource>>) -> Self {
        Self { value, transfer }
    }
}

/// Moves the bytes without extra copying when possible (in Rust, `Vec<u8>` owns its buffer directly).
pub fn movable_buffer(bytes: Vec<u8>) -> Vec<u8> {
    bytes
}

/// A call that a newer call with the same key replaced before it ran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupersededError(pub String);

impl fmt::Display for SupersededError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for SupersededError {}

/// A call made after the worker failed or was closed, or pending when that happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerClosedError(pub String);

impl fmt::Display for WorkerClosedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for WorkerClosedError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkerRpcError {
    Superseded(SupersededError),
    Closed(WorkerClosedError),
    Method(String),
}

impl fmt::Display for WorkerRpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Superseded(e) => write!(f, "{e}"),
            Self::Closed(e) => write!(f, "{e}"),
            Self::Method(msg) => f.write_str(msg),
        }
    }
}
impl std::error::Error for WorkerRpcError {}

pub type Method = ();
pub type Methods = ();

#[derive(Default)]
pub struct CallOptions {
    pub key: Option<String>,
    pub signal: Option<AbortSignal>,
}

enum ClientToWorker {
    Request {
        id: u64,
        method: String,
        key: Option<String>,
        input: Value,
    },
    Cancel {
        id: u64,
    },
}

enum WorkerToClient {
    Ok {
        id: u64,
        value: Value,
        transferred: Vec<Arc<dyn TransferableResource>>,
    },
    Err {
        id: u64,
        superseded: bool,
        message: String,
    },
}

pub type WorkerHandler =
    Arc<dyn Fn(Value, AbortSignal) -> BoxFuture<Result<Transfer<Value>, String>> + Send + Sync>;

type QueuedRequest = (u64, String, Option<String>, Value);

pub struct WorkerChannel {
    to_worker: mpsc::UnboundedSender<ClientToWorker>,
    from_worker: Mutex<Option<mpsc::UnboundedReceiver<WorkerToClient>>>,
    task: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl WorkerChannel {
    fn terminate(&self) {
        if let Some(handle) = self.task.lock().unwrap().take() {
            handle.abort();
        }
    }
}

/// Frees the bitmaps among objects that were moved for a reply nobody takes.
fn close_bitmaps(transfer: &[Arc<dyn TransferableResource>]) {
    for item in transfer {
        item.close();
    }
}

fn handle_client_message(
    msg: ClientToWorker,
    queue: &mut VecDeque<QueuedRequest>,
    current: &Option<(u64, AbortSignal)>,
    to_client_tx: &mpsc::UnboundedSender<WorkerToClient>,
) {
    match msg {
        ClientToWorker::Cancel { id } => {
            if let Some(pos) = queue.iter().position(|(req_id, _, _, _)| *req_id == id) {
                queue.remove(pos);
            }
            if let Some((curr_id, signal)) = current
                && *curr_id == id
            {
                signal.abort();
            }
        }
        ClientToWorker::Request {
            id,
            method,
            key,
            input,
        } => {
            if let Some(k) = key.as_deref()
                && let Some(pos) = queue
                    .iter()
                    .position(|(_, _, rk, _)| rk.as_deref() == Some(k))
                && let Some((old_id, _, _, _)) = queue.remove(pos)
            {
                let _ = to_client_tx.send(WorkerToClient::Err {
                    id: old_id,
                    superseded: true,
                    message: "Replaced by a newer call".into(),
                });
            }
            queue.push_back((id, method, key, input));
        }
    }
}

/// Starts a worker task that runs calls one at a time, in order, letting messages through between them.
pub fn serve_worker(handlers: HashMap<String, WorkerHandler>) -> WorkerChannel {
    let (to_worker_tx, mut to_worker_rx) = mpsc::unbounded_channel::<ClientToWorker>();
    let (to_client_tx, to_client_rx) = mpsc::unbounded_channel::<WorkerToClient>();

    let task = tokio::spawn(async move {
        let mut queue: VecDeque<QueuedRequest> = VecDeque::new();
        let mut current: Option<(u64, AbortSignal)> = None;
        let mut running_rx: Option<oneshot::Receiver<()>> = None;

        loop {
            tokio::select! {
                biased;

                msg = to_worker_rx.recv() => {
                    let Some(msg) = msg else {
                        break;
                    };
                    handle_client_message(msg, &mut queue, &current, &to_client_tx);
                }

                _ = async {
                    if let Some(rx) = running_rx.as_mut() {
                        let _ = rx.await;
                    } else {
                        std::future::pending::<()>().await;
                    }
                }, if running_rx.is_some() => {
                    running_rx = None;
                    current = None;
                }
            }

            // Drain any additional immediately queued messages before dispatching the next call
            // so a newer keyed call or cancel arriving in the same tick can supersede it.
            while let Ok(msg) = to_worker_rx.try_recv() {
                handle_client_message(msg, &mut queue, &current, &to_client_tx);
            }

            while running_rx.is_none() {
                let Some((id, method, _key, input)) = queue.pop_front() else {
                    break;
                };
                let Some(handler) = handlers.get(&method).cloned() else {
                    let _ = to_client_tx.send(WorkerToClient::Err {
                        id,
                        superseded: false,
                        message: format!("Unknown method {method}"),
                    });
                    continue;
                };
                let signal = AbortSignal::new();
                current = Some((id, signal.clone()));
                let tx = to_client_tx.clone();
                let (done_tx, done_rx) = oneshot::channel();
                running_rx = Some(done_rx);
                tokio::spawn(async move {
                    let res = handler(input, signal.clone()).await;
                    match res {
                        Ok(transfer) => {
                            if signal.is_aborted() {
                                close_bitmaps(&transfer.transfer);
                            } else {
                                let _ = tx.send(WorkerToClient::Ok {
                                    id,
                                    value: transfer.value,
                                    transferred: transfer.transfer,
                                });
                            }
                        }
                        Err(message) => {
                            if !signal.is_aborted() {
                                let _ = tx.send(WorkerToClient::Err {
                                    id,
                                    superseded: false,
                                    message,
                                });
                            }
                        }
                    }
                    let _ = done_tx.send(());
                });
            }
        }
    });

    WorkerChannel {
        to_worker: to_worker_tx,
        from_worker: Mutex::new(Some(to_client_rx)),
        task: Mutex::new(Some(task)),
    }
}

struct PendingCall {
    tx: oneshot::Sender<Result<Value, WorkerRpcError>>,
    _cancel_watcher: Option<oneshot::Sender<()>>,
}

struct ClientInner {
    next: u64,
    failure: Option<WorkerClosedError>,
    pending: HashMap<u64, PendingCall>,
}

#[derive(Clone)]
pub struct WorkerClient {
    channel: Arc<WorkerChannel>,
    inner: Arc<Mutex<ClientInner>>,
}

impl WorkerClient {
    fn fail(&self, error: WorkerClosedError) {
        let mut inner = self.inner.lock().unwrap();
        if inner.failure.is_none() {
            inner.failure = Some(error);
        }
        let err = inner.failure.clone().unwrap();
        let drained: Vec<_> = inner.pending.drain().collect();
        drop(inner);
        for (_, pending) in drained {
            let _ = pending.tx.send(Err(WorkerRpcError::Closed(err.clone())));
        }
        self.channel.terminate();
    }

    fn abort_pending(&self, id: u64) {
        let entry = self.inner.lock().unwrap().pending.remove(&id);
        if let Some(pending) = entry {
            let _ = pending.tx.send(Err(WorkerRpcError::Closed(WorkerClosedError(
                "The call was aborted".into(),
            ))));
            let _ = self.channel.to_worker.send(ClientToWorker::Cancel { id });
        }
    }

    pub fn call(
        &self,
        method: impl Into<String>,
        input: Value,
        options: CallOptions,
    ) -> BoxFuture<Result<Value, WorkerRpcError>> {
        let method = method.into();
        {
            let inner = self.inner.lock().unwrap();
            if let Some(failure) = &inner.failure {
                let err = WorkerRpcError::Closed(failure.clone());
                return Box::pin(async move { Err(err) });
            }
        }
        if options.signal.as_ref().is_some_and(AbortSignal::is_aborted) {
            return Box::pin(async {
                Err(WorkerRpcError::Closed(WorkerClosedError(
                    "The call was aborted".into(),
                )))
            });
        }

        let (tx, rx) = oneshot::channel();
        let (stop_tx, stop_rx) = if options.signal.is_some() {
            let (stop_tx, stop_rx) = oneshot::channel::<()>();
            (Some(stop_tx), Some(stop_rx))
        } else {
            (None, None)
        };

        let id = {
            let mut inner = self.inner.lock().unwrap();
            inner.next += 1;
            let id = inner.next;
            inner.pending.insert(
                id,
                PendingCall {
                    tx,
                    _cancel_watcher: stop_tx,
                },
            );
            id
        };

        let _ = self.channel.to_worker.send(ClientToWorker::Request {
            id,
            method,
            key: options.key,
            input,
        });

        if let (Some(signal), Some(stop_rx)) = (options.signal.clone(), stop_rx) {
            let client = self.clone();
            tokio::spawn(async move {
                tokio::select! {
                    biased;
                    _ = stop_rx => {}
                    () = signal.cancelled() => {
                        client.abort_pending(id);
                    }
                }
            });
        }

        let client = self.clone();
        let signal = options.signal;
        Box::pin(async move {
            let mut rx = rx;
            if let Some(signal) = signal {
                tokio::select! {
                    biased;
                    res = &mut rx => match res {
                        Ok(val) => val,
                        Err(_) => Err(WorkerRpcError::Closed(WorkerClosedError(
                            "The Office engine stopped".into(),
                        ))),
                    },
                    () = signal.cancelled() => {
                        client.abort_pending(id);
                        match rx.await {
                            Ok(val) => val,
                            Err(_) => Err(WorkerRpcError::Closed(WorkerClosedError(
                                "The call was aborted".into(),
                            ))),
                        }
                    }
                }
            } else {
                match rx.await {
                    Ok(val) => val,
                    Err(_) => Err(WorkerRpcError::Closed(WorkerClosedError(
                        "The Office engine stopped".into(),
                    ))),
                }
            }
        })
    }

    /// Stops the worker, which frees its engine's memory, and fails every pending call.
    pub fn close(&self) {
        self.fail(WorkerClosedError("The Office engine was closed".into()));
    }
}

pub fn create_worker_client(channel: WorkerChannel) -> WorkerClient {
    let mut from_worker = channel.from_worker.lock().unwrap().take().unwrap();
    let client = WorkerClient {
        channel: Arc::new(channel),
        inner: Arc::new(Mutex::new(ClientInner {
            next: 0,
            failure: None,
            pending: HashMap::new(),
        })),
    };

    let reader_client = client.clone();
    tokio::spawn(async move {
        while let Some(msg) = from_worker.recv().await {
            match msg {
                WorkerToClient::Ok {
                    id,
                    value,
                    transferred,
                } => {
                    let pending = reader_client.inner.lock().unwrap().pending.remove(&id);
                    if let Some(pending) = pending {
                        let _ = pending.tx.send(Ok(value));
                    } else {
                        close_bitmaps(&transferred);
                    }
                }
                WorkerToClient::Err {
                    id,
                    superseded,
                    message,
                } => {
                    let pending = reader_client.inner.lock().unwrap().pending.remove(&id);
                    if let Some(pending) = pending {
                        let err = if superseded {
                            WorkerRpcError::Superseded(SupersededError(message))
                        } else {
                            WorkerRpcError::Method(message)
                        };
                        let _ = pending.tx.send(Err(err));
                    }
                }
            }
        }
        reader_client.fail(WorkerClosedError("The Office engine stopped".into()));
    });

    client
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    struct MockBitmap {
        closed: Arc<AtomicUsize>,
    }

    impl TransferableResource for MockBitmap {
        fn close(&self) {
            self.closed.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn start_fixture() -> WorkerClient {
        let ran = Arc::new(Mutex::new(Vec::<String>::new()));
        let aborted = Arc::new(Mutex::new(Vec::<String>::new()));
        let closed = Arc::new(AtomicUsize::new(0));

        let mut handlers: HashMap<String, WorkerHandler> = HashMap::new();

        {
            let ran = ran.clone();
            handlers.insert(
                "sleep".into(),
                Arc::new(move |input, _signal| {
                    let ran = ran.clone();
                    Box::pin(async move {
                        ran.lock().unwrap().push("sleep".into());
                        let ms = input.as_u64().unwrap_or(0);
                        tokio::time::sleep(Duration::from_millis(ms)).await;
                        Ok(Transfer::new(Value::Null, Vec::new()))
                    })
                }),
            );
        }
        {
            let ran = ran.clone();
            handlers.insert(
                "echo".into(),
                Arc::new(move |input, _signal| {
                    let ran = ran.clone();
                    Box::pin(async move {
                        let s = input.as_str().unwrap_or("").to_string();
                        ran.lock().unwrap().push(format!("echo:{s}"));
                        Ok(Transfer::new(json!(s), Vec::new()))
                    })
                }),
            );
        }
        {
            let ran = ran.clone();
            let aborted = aborted.clone();
            handlers.insert(
                "hold".into(),
                Arc::new(move |_input, signal| {
                    let ran = ran.clone();
                    let aborted = aborted.clone();
                    Box::pin(async move {
                        ran.lock().unwrap().push("hold".into());
                        signal.cancelled().await;
                        aborted.lock().unwrap().push("hold".into());
                        Ok(Transfer::new(Value::Null, Vec::new()))
                    })
                }),
            );
        }
        {
            let ran = ran.clone();
            let closed = closed.clone();
            handlers.insert(
                "paint".into(),
                Arc::new(move |input, _signal| {
                    let ran = ran.clone();
                    let closed = closed.clone();
                    Box::pin(async move {
                        ran.lock().unwrap().push("paint".into());
                        let ms = input.as_u64().unwrap_or(0);
                        tokio::time::sleep(Duration::from_millis(ms)).await;
                        let bmp: Arc<dyn TransferableResource> = Arc::new(MockBitmap { closed });
                        Ok(Transfer::new(Value::Null, vec![bmp]))
                    })
                }),
            );
        }
        {
            let ran = ran.clone();
            handlers.insert(
                "spin".into(),
                Arc::new(move |input, _signal| {
                    let ran = ran.clone();
                    Box::pin(async move {
                        ran.lock().unwrap().push("spin".into());
                        let ms = input.as_u64().unwrap_or(0);
                        tokio::time::sleep(Duration::from_millis(ms)).await;
                        Ok(Transfer::new(json!("done"), Vec::new()))
                    })
                }),
            );
        }
        {
            let ran = ran.clone();
            let aborted = aborted.clone();
            let closed = closed.clone();
            handlers.insert(
                "log".into(),
                Arc::new(move |_input, _signal| {
                    let ran = ran.clone();
                    let aborted = aborted.clone();
                    let closed = closed.clone();
                    Box::pin(async move {
                        Ok(Transfer::new(
                            json!({
                                "ran": ran.lock().unwrap().clone(),
                                "aborted": aborted.lock().unwrap().clone(),
                                "closed": closed.load(Ordering::SeqCst),
                            }),
                            Vec::new(),
                        ))
                    })
                }),
            );
        }

        create_worker_client(serve_worker(handlers))
    }

    #[tokio::test]
    async fn a_newer_call_with_the_same_key_replaces_one_still_waiting_to_run() {
        let client = start_fixture();
        let busy = client.call("sleep", json!(50), CallOptions::default());
        let first = client.call(
            "echo",
            json!("first"),
            CallOptions {
                key: Some("echo".into()),
                signal: None,
            },
        );
        let second = client.call(
            "echo",
            json!("second"),
            CallOptions {
                key: Some("echo".into()),
                signal: None,
            },
        );

        assert!(matches!(first.await, Err(WorkerRpcError::Superseded(_))));
        assert_eq!(second.await.unwrap(), json!("second"));
        busy.await.unwrap();
        let log = client
            .call("log", Value::Null, CallOptions::default())
            .await
            .unwrap();
        assert_eq!(log["ran"], json!(["sleep", "echo:second"]));
        client.close();
    }

    #[tokio::test]
    async fn an_aborted_call_rejects_at_once_and_never_runs_while_it_waits() {
        let client = start_fixture();
        let signal = AbortSignal::new();
        let busy = client.call("sleep", json!(50), CallOptions::default());
        let call = client.call(
            "echo",
            json!("aborted"),
            CallOptions {
                key: None,
                signal: Some(signal.clone()),
            },
        );

        signal.abort();
        assert!(matches!(call.await, Err(WorkerRpcError::Closed(_))));
        busy.await.unwrap();
        assert_eq!(
            client
                .call("echo", json!("next"), CallOptions::default())
                .await
                .unwrap(),
            json!("next")
        );
        let log = client
            .call("log", Value::Null, CallOptions::default())
            .await
            .unwrap();
        assert_eq!(log["ran"], json!(["sleep", "echo:next"]));
        client.close();
    }

    #[tokio::test]
    async fn an_aborted_running_call_aborts_its_handlers_signal() {
        let client = start_fixture();
        let signal = AbortSignal::new();
        let call = client.call(
            "hold",
            Value::Null,
            CallOptions {
                key: None,
                signal: Some(signal.clone()),
            },
        );

        tokio::time::sleep(Duration::from_millis(25)).await;
        signal.abort();
        assert!(matches!(call.await, Err(WorkerRpcError::Closed(_))));
        let log = client
            .call("log", Value::Null, CallOptions::default())
            .await
            .unwrap();
        assert_eq!(
            log,
            json!({ "ran": ["hold"], "aborted": ["hold"], "closed": 0 })
        );
        client.close();
    }

    #[tokio::test]
    async fn a_handler_that_finishes_after_its_call_was_aborted_closes_its_bitmaps() {
        let client = start_fixture();
        let signal = AbortSignal::new();
        let call = client.call(
            "paint",
            json!(50),
            CallOptions {
                key: None,
                signal: Some(signal.clone()),
            },
        );

        tokio::time::sleep(Duration::from_millis(20)).await;
        signal.abort();
        assert!(matches!(call.await, Err(WorkerRpcError::Closed(_))));
        let log = client
            .call("log", Value::Null, CallOptions::default())
            .await
            .unwrap();
        assert_eq!(
            log,
            json!({ "ran": ["paint"], "aborted": [], "closed": 1 })
        );
        client.close();
    }

    #[tokio::test]
    async fn a_reply_that_crosses_its_calls_cancel_is_dropped() {
        let client = start_fixture();
        let signal = AbortSignal::new();
        let call = client.call(
            "spin",
            json!(60),
            CallOptions {
                key: None,
                signal: Some(signal.clone()),
            },
        );

        tokio::time::sleep(Duration::from_millis(20)).await;
        signal.abort();
        assert!(matches!(call.await, Err(WorkerRpcError::Closed(_))));
        assert_eq!(
            client
                .call("echo", json!("after"), CallOptions::default())
                .await
                .unwrap(),
            json!("after")
        );
        let log = client
            .call("log", Value::Null, CallOptions::default())
            .await
            .unwrap();
        assert_eq!(log["ran"], json!(["spin", "echo:after"]));
        client.close();
    }

    #[tokio::test]
    async fn close_rejects_the_pending_calls_and_every_later_one() {
        let client = start_fixture();
        let pending = client.call("sleep", json!(1000), CallOptions::default());

        client.close();
        assert!(matches!(pending.await, Err(WorkerRpcError::Closed(_))));
        assert!(matches!(
            client
                .call("echo", json!("late"), CallOptions::default())
                .await,
            Err(WorkerRpcError::Closed(_))
        ));
    }

    #[tokio::test]
    async fn client_closes_transferred_bitmaps_when_reply_crosses_cancel() {
        let (to_worker_tx, mut to_worker_rx) = mpsc::unbounded_channel::<ClientToWorker>();
        let (to_client_tx, to_client_rx) = mpsc::unbounded_channel::<WorkerToClient>();
        let closed = Arc::new(AtomicUsize::new(0));
        let closed_for_worker = closed.clone();

        let task = tokio::spawn(async move {
            while let Some(msg) = to_worker_rx.recv().await {
                match msg {
                    ClientToWorker::Request {
                        id,
                        method,
                        input,
                        ..
                    } => {
                        if method == "slow" {
                            // Wait for cancel to arrive on client side, then send a crossed Ok reply with a bitmap.
                            tokio::time::sleep(Duration::from_millis(20)).await;
                            let bmp: Arc<dyn TransferableResource> = Arc::new(MockBitmap {
                                closed: closed_for_worker.clone(),
                            });
                            let _ = to_client_tx.send(WorkerToClient::Ok {
                                id,
                                value: json!("stale"),
                                transferred: vec![bmp],
                            });
                        } else {
                            let _ = to_client_tx.send(WorkerToClient::Ok {
                                id,
                                value: input,
                                transferred: Vec::new(),
                            });
                        }
                    }
                    ClientToWorker::Cancel { .. } => {}
                }
            }
        });

        let client = create_worker_client(WorkerChannel {
            to_worker: to_worker_tx,
            from_worker: Mutex::new(Some(to_client_rx)),
            task: Mutex::new(Some(task)),
        });

        let signal = AbortSignal::new();
        let call = client.call(
            "slow",
            Value::Null,
            CallOptions {
                key: None,
                signal: Some(signal.clone()),
            },
        );
        signal.abort();
        assert!(matches!(call.await, Err(WorkerRpcError::Closed(_))));

        assert_eq!(
            client
                .call("echo", json!("fresh"), CallOptions::default())
                .await
                .unwrap(),
            json!("fresh")
        );
        assert_eq!(closed.load(Ordering::SeqCst), 1);
        client.close();
    }

    #[tokio::test]
    async fn unknown_method_rejects_without_stalling_following_calls() {
        let client = start_fixture();
        let busy = client.call("sleep", json!(20), CallOptions::default());
        let bad = client.call("missing", Value::Null, CallOptions::default());
        let good = client.call("echo", json!("ok"), CallOptions::default());

        busy.await.unwrap();
        assert_eq!(
            bad.await,
            Err(WorkerRpcError::Method("Unknown method missing".into()))
        );
        assert_eq!(good.await.unwrap(), json!("ok"));
        client.close();
    }

    #[tokio::test]
    async fn already_aborted_signal_rejects_immediately() {
        let client = start_fixture();
        let signal = AbortSignal::new();
        signal.abort();
        let res = client
            .call(
                "echo",
                json!("never"),
                CallOptions {
                    key: None,
                    signal: Some(signal),
                },
            )
            .await;
        assert!(matches!(res, Err(WorkerRpcError::Closed(_))));
        let log = client
            .call("log", Value::Null, CallOptions::default())
            .await
            .unwrap();
        assert_eq!(log["ran"], json!([]));
        client.close();
    }

    #[test]
    fn movable_buffer_returns_bytes() {
        assert_eq!(movable_buffer(vec![1, 2, 3]), vec![1, 2, 3]);
    }
}
