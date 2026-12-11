//! 1:1 port of `packages/gui-extensions/src/browser/cdp.ts`.

use super::errors::{ErrorLike, protocol_error};
use crate::gui_extensions::sdk::AbortSignal;
use anyhow::{Result, anyhow, bail};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Raw CDP message listener registered on a [`CdpDebugger`].
pub type CdpMessageHandler = Arc<dyn Fn(&str, &Value, Option<&str>) + Send + Sync>;

/// Typed event callback registered through [`Cdp::on`].
pub type CdpEventCallback = Arc<dyn Fn(&Value, Option<&str>) + Send + Sync>;

/// Removes a previously registered listener.
pub type CdpUnsubscribe = Box<dyn FnOnce() + Send>;

/// Headless abstraction over Electron's `WebContents.debugger`.
pub trait CdpDebugger: Send + Sync {
    fn is_attached(&self) -> bool;
    fn attach(&self, protocol_version: &str) -> std::result::Result<(), ErrorLike>;
    fn send_command(
        &self,
        method: &str,
        params: Value,
        session_id: Option<&str>,
    ) -> BoxFuture<std::result::Result<Value, ErrorLike>>;
    fn on_message(&self, handler: CdpMessageHandler) -> CdpUnsubscribe;
}

/// Headless abstraction over Electron's `WebContents`.
pub trait CdpWebContents: Send + Sync {
    fn is_destroyed(&self) -> bool;
    fn debugger(&self) -> &dyn CdpDebugger;
}

type ListenerEntry = (u64, CdpEventCallback);

struct CdpState {
    listeners: HashMap<String, Vec<ListenerEntry>>,
    sessions: HashSet<String>,
    detach_message: Option<CdpUnsubscribe>,
}

struct CdpInner {
    contents: Arc<dyn CdpWebContents>,
    next_listener_id: AtomicU64,
    state: Mutex<CdpState>,
}

/// Chrome DevTools Protocol client bound to a single browser tab's [`CdpWebContents`].
#[derive(Clone)]
pub struct Cdp {
    inner: Arc<CdpInner>,
}

impl Cdp {
    /// Sends a CDP command to the main target or an attached iframe session.
    pub async fn send(
        &self,
        method: &str,
        params: Value,
        session_id: Option<&str>,
    ) -> Result<Value> {
        if self.inner.contents.is_destroyed() {
            bail!(
                "Browser tab was closed. Call browser.tabs.list({{}}) and choose an existing tabID, or browser.tabs.open({{}}) if no tabs remain."
            );
        }

        let debugger = self.inner.contents.debugger();
        // attach can fail synchronously; send_command can fail asynchronously.
        if !debugger.is_attached()
            && let Err(error) = debugger.attach("1.3")
        {
            return Err(anyhow::Error::new(protocol_error(method, error)));
        }

        debugger
            .send_command(method, params, session_id)
            .await
            .map_err(|error| anyhow::Error::new(protocol_error(method, error)))
    }

    /// Registers an event listener for a CDP event name and returns an unsubscribe handle.
    pub fn on<F>(&self, method: impl Into<String>, callback: F) -> CdpUnsubscribe
    where
        F: Fn(&Value, Option<&str>) + Send + Sync + 'static,
    {
        let method = method.into();
        let id = self.inner.next_listener_id.fetch_add(1, Ordering::SeqCst);
        let handler: CdpEventCallback = Arc::new(callback);

        {
            let mut state = self.inner.state.lock().unwrap();
            state
                .listeners
                .entry(method.clone())
                .or_default()
                .push((id, handler));
        }

        let inner = Arc::clone(&self.inner);
        Box::new(move || {
            let mut state = inner.state.lock().unwrap();
            if let Some(entries) = state.listeners.get_mut(&method) {
                entries.retain(|(entry_id, _)| *entry_id != id);
                if entries.is_empty() {
                    state.listeners.remove(&method);
                }
            }
        })
    }

    /// Detaches the message listener from the underlying debugger and clears all listeners.
    pub fn dispose(&self) {
        let detach = {
            let mut state = self.inner.state.lock().unwrap();
            state.listeners.clear();
            state.detach_message.take()
        };
        if let Some(unsubscribe) = detach {
            unsubscribe();
        }
    }
}

/// Creates a [`Cdp`] client listening for main-target and iframe-session events on `contents`.
pub fn create_cdp(contents: Arc<dyn CdpWebContents>) -> Cdp {
    let mut sessions = HashSet::new();
    sessions.insert(String::new());

    let inner = Arc::new(CdpInner {
        contents: Arc::clone(&contents),
        next_listener_id: AtomicU64::new(1),
        state: Mutex::new(CdpState {
            listeners: HashMap::new(),
            sessions,
            detach_message: None,
        }),
    });

    let receive_inner = Arc::clone(&inner);
    let receive: CdpMessageHandler = Arc::new(move |name, params, session_id| {
        let session_key = session_id.unwrap_or("");
        let callbacks: Vec<CdpEventCallback> = {
            let mut state = receive_inner.state.lock().unwrap();
            if !state.sessions.contains(session_key) {
                return;
            }

            if name == "Target.attachedToTarget"
                && params
                    .get("targetInfo")
                    .and_then(|info| info.get("type"))
                    .and_then(Value::as_str)
                    == Some("iframe")
                && let Some(attached_id) = params.get("sessionId").and_then(Value::as_str)
            {
                state.sessions.insert(attached_id.to_owned());
            }

            if name == "Target.detachedFromTarget"
                && let Some(detached_id) = params.get("sessionId").and_then(Value::as_str)
            {
                state.sessions.remove(detached_id);
            }

            state
                .listeners
                .get(name)
                .map(|entries| entries.iter().map(|(_, cb)| Arc::clone(cb)).collect())
                .unwrap_or_default()
        };

        let delivered_session = session_id.filter(|s| !s.is_empty());
        for callback in callbacks {
            callback(params, delivered_session);
        }
    });

    let detach = contents.debugger().on_message(receive);
    inner.state.lock().unwrap().detach_message = Some(detach);

    Cdp { inner }
}

/// Returns an error when `signal` has been aborted.
pub fn abort_error(signal: &AbortSignal) -> Result<()> {
    if signal.is_aborted() {
        return Err(anyhow!(
            "Browser operation was cancelled. Inspect the tab before deciding to repeat an action; cancellation does not undo changes already made."
        ));
    }
    Ok(())
}

/// Polls `check` every 50 ms until it returns `Ok(true)`, `signal` is aborted, or `timeout_ms` elapses.
pub async fn wait_for<F, Fut>(
    mut check: F,
    signal: &AbortSignal,
    timeout_ms: Option<u64>,
) -> Result<()>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<bool>>,
{
    let timeout_ms = timeout_ms.unwrap_or(10_000);
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let timeout_err = || anyhow!("Condition was not met within {timeout_ms} ms.");

    // A busy renderer can hold one check past the deadline, so each check races the remaining time.
    loop {
        abort_error(signal)?;
        let now = Instant::now();
        if now >= deadline {
            return Err(timeout_err());
        }
        let remaining = deadline.saturating_duration_since(now);

        match tokio::time::timeout(remaining, check()).await {
            Err(_) => return Err(timeout_err()),
            Ok(Err(err)) => return Err(err),
            Ok(Ok(true)) => return Ok(()),
            Ok(Ok(false)) => {}
        }

        tokio::select! {
            () = tokio::time::sleep(Duration::from_millis(50)) => {}
            () = signal.cancelled() => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicBool, AtomicUsize};

    struct MockDebugger {
        attached: AtomicBool,
        attach_calls: AtomicUsize,
        attach_error: Mutex<Option<String>>,
        send_error: Mutex<Option<String>>,
        sent: Mutex<Vec<(String, Value, Option<String>)>>,
        handlers: Mutex<Vec<(u64, CdpMessageHandler)>>,
        next_id: AtomicU64,
    }

    impl MockDebugger {
        fn new() -> Self {
            Self {
                attached: AtomicBool::new(false),
                attach_calls: AtomicUsize::new(0),
                attach_error: Mutex::new(None),
                send_error: Mutex::new(None),
                sent: Mutex::new(Vec::new()),
                handlers: Mutex::new(Vec::new()),
                next_id: AtomicU64::new(1),
            }
        }

        fn emit(&self, name: &str, params: Value, session_id: Option<&str>) {
            let callbacks: Vec<CdpMessageHandler> = self
                .handlers
                .lock()
                .unwrap()
                .iter()
                .map(|(_, h)| Arc::clone(h))
                .collect();
            for cb in callbacks {
                cb(name, &params, session_id);
            }
        }
    }

    impl CdpDebugger for MockDebugger {
        fn is_attached(&self) -> bool {
            self.attached.load(Ordering::SeqCst)
        }

        fn attach(&self, version: &str) -> std::result::Result<(), ErrorLike> {
            assert_eq!(version, "1.3");
            self.attach_calls.fetch_add(1, Ordering::SeqCst);
            if let Some(msg) = self.attach_error.lock().unwrap().clone() {
                return Err(ErrorLike::from(msg));
            }
            self.attached.store(true, Ordering::SeqCst);
            Ok(())
        }

        fn send_command(
            &self,
            method: &str,
            params: Value,
            session_id: Option<&str>,
        ) -> BoxFuture<std::result::Result<Value, ErrorLike>> {
            self.sent.lock().unwrap().push((
                method.to_owned(),
                params.clone(),
                session_id.map(str::to_owned),
            ));
            let err = self.send_error.lock().unwrap().clone();
            Box::pin(async move {
                if let Some(msg) = err {
                    return Err(ErrorLike::from(msg));
                }
                Ok(json!({ "ok": true, "params": params }))
            })
        }

        fn on_message(&self, handler: CdpMessageHandler) -> CdpUnsubscribe {
            let id = self.next_id.fetch_add(1, Ordering::SeqCst);
            self.handlers.lock().unwrap().push((id, handler));
            Box::new(|| {})
        }
    }

    struct MockWebContents {
        destroyed: AtomicBool,
        debugger: MockDebugger,
    }

    impl MockWebContents {
        fn new() -> Self {
            Self {
                destroyed: AtomicBool::new(false),
                debugger: MockDebugger::new(),
            }
        }
    }

    impl CdpWebContents for MockWebContents {
        fn is_destroyed(&self) -> bool {
            self.destroyed.load(Ordering::SeqCst)
        }

        fn debugger(&self) -> &dyn CdpDebugger {
            &self.debugger
        }
    }

    #[tokio::test]
    async fn send_attaches_lazily_and_maps_closed_tab_and_protocol_errors() {
        let contents = Arc::new(MockWebContents::new());
        let cdp = create_cdp(Arc::clone(&contents) as Arc<dyn CdpWebContents>);

        let res = cdp
            .send("Runtime.enable", json!({}), None)
            .await
            .expect("send succeeds");
        assert_eq!(res["ok"], json!(true));
        assert_eq!(contents.debugger.attach_calls.load(Ordering::SeqCst), 1);

        // Second command reuses attached debugger without attaching again.
        cdp.send("Log.enable", json!({}), Some("iframe-1"))
            .await
            .expect("second send succeeds");
        assert_eq!(contents.debugger.attach_calls.load(Ordering::SeqCst), 1);
        assert_eq!(contents.debugger.sent.lock().unwrap().len(), 2);

        // Protocol failure wraps via protocol_error recovery guidance.
        *contents.debugger.send_error.lock().unwrap() =
            Some("Could not find node with given id".to_owned());
        let err = cdp
            .send("DOM.resolveNode", json!({}), None)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("browser.snapshot({tabID})"));
        *contents.debugger.send_error.lock().unwrap() = None;

        // Destroyed tab rejects before touching debugger.
        contents.destroyed.store(true, Ordering::SeqCst);
        let closed = cdp.send("Runtime.enable", json!({}), None).await.unwrap_err();
        assert!(closed.to_string().contains("Browser tab was closed."));
    }

    #[tokio::test]
    async fn send_wraps_synchronous_attach_error_with_protocol_error() {
        let contents = Arc::new(MockWebContents::new());
        *contents.debugger.attach_error.lock().unwrap() = Some("Not allowed".to_owned());
        let cdp = create_cdp(Arc::clone(&contents) as Arc<dyn CdpWebContents>);

        let err = cdp
            .send("Target.getBrowserContexts", json!({}), None)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("does not support or allow"));
    }

    #[test]
    fn filters_sessions_to_main_and_attached_iframes_and_supports_unsubscribe_and_dispose() {
        let contents = Arc::new(MockWebContents::new());
        let cdp = create_cdp(Arc::clone(&contents) as Arc<dyn CdpWebContents>);

        type ReceivedEvents = Arc<Mutex<Vec<(Value, Option<String>)>>>;
        let received: ReceivedEvents = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&received);
        let unsub = cdp.on("Runtime.consoleAPICalled", move |params, sid| {
            seen.lock()
                .unwrap()
                .push((params.clone(), sid.map(str::to_owned)));
        });

        // Main session (empty string becomes None).
        contents
            .debugger
            .emit("Runtime.consoleAPICalled", json!({ "n": 1 }), Some(""));
        // Unknown session is ignored.
        contents
            .debugger
            .emit("Runtime.consoleAPICalled", json!({ "n": 2 }), Some("worker-1"));
        // Non-iframe target is not added.
        contents.debugger.emit(
            "Target.attachedToTarget",
            json!({ "sessionId": "worker-1", "targetInfo": { "type": "worker" } }),
            None,
        );
        contents
            .debugger
            .emit("Runtime.consoleAPICalled", json!({ "n": 3 }), Some("worker-1"));
        // Iframe target IS added.
        contents.debugger.emit(
            "Target.attachedToTarget",
            json!({ "sessionId": "iframe-1", "targetInfo": { "type": "iframe" } }),
            None,
        );
        contents
            .debugger
            .emit("Runtime.consoleAPICalled", json!({ "n": 4 }), Some("iframe-1"));
        // Detached iframe is removed again.
        contents.debugger.emit(
            "Target.detachedFromTarget",
            json!({ "sessionId": "iframe-1" }),
            None,
        );
        contents
            .debugger
            .emit("Runtime.consoleAPICalled", json!({ "n": 5 }), Some("iframe-1"));

        assert_eq!(
            *received.lock().unwrap(),
            vec![
                (json!({ "n": 1 }), None),
                (json!({ "n": 4 }), Some("iframe-1".to_owned())),
            ]
        );

        // Unsubscribe stops further delivery.
        unsub();
        contents
            .debugger
            .emit("Runtime.consoleAPICalled", json!({ "n": 6 }), None);
        assert_eq!(received.lock().unwrap().len(), 2);

        // Dispose clears remaining listeners.
        let count = Arc::new(AtomicUsize::new(0));
        let c = Arc::clone(&count);
        let _keep = cdp.on("Log.entryAdded", move |_, _| {
            c.fetch_add(1, Ordering::SeqCst);
        });
        cdp.dispose();
        contents.debugger.emit("Log.entryAdded", json!({}), None);
        assert_eq!(count.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn wait_for_resolves_times_out_and_respects_abort() {
        let signal = AbortSignal::new();
        let attempts = Arc::new(AtomicUsize::new(0));
        let attempts_ref = Arc::clone(&attempts);
        wait_for(
            move || {
                let n = attempts_ref.fetch_add(1, Ordering::SeqCst);
                async move { Ok(n >= 1) }
            },
            &signal,
            Some(1_000),
        )
        .await
        .expect("condition met on second poll");
        assert!(attempts.load(Ordering::SeqCst) >= 2);

        // Pre-aborted signal fails immediately with cancellation message.
        let aborted = AbortSignal::new();
        aborted.abort();
        let err = wait_for(|| async { Ok(false) }, &aborted, Some(500))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("Browser operation was cancelled."));

        // Slow check races remaining deadline and times out.
        let slow_signal = AbortSignal::new();
        let err = wait_for(
            || async {
                tokio::time::sleep(Duration::from_millis(500)).await;
                Ok(true)
            },
            &slow_signal,
            Some(40),
        )
        .await
        .unwrap_err();
        assert_eq!(err.to_string(), "Condition was not met within 40 ms.");
    }
}
