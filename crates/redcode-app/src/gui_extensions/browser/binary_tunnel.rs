//! 1:1 port of `packages/gui-extensions/src/browser/binary-tunnel.ts`.

use crate::gui_extensions::sdk::AbortSignal;
use crate::plugin_browser::rpc::TunnelTarget;
use crate::schema::session_id::SessionID;
use regex::Regex;
use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::{mpsc, watch};
use url::Url;

pub const RETRY_DELAY_MS: u64 = 10_000;
pub const STREAM_CAPABILITY: &str = "tunnel.ws.v1";
pub const BROWSER_TUNNEL_PATH: &str = "/api/experimental/browser/tunnel";
pub const TICKET_HEADER: &str = "x-opencode-browser-ticket";
pub const SESSION_HEADER: &str = "x-opencode-browser-session";
pub const CONNECTION_HEADER: &str = "x-opencode-browser-connection";
pub const DEFAULT_CLIENT_STREAM_WINDOW_BYTES: usize = 512 * 1024;

static FORBIDDEN_HEADER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(cookie|host|connection|upgrade|origin|proxy-authorization)$|^sec-websocket-")
        .unwrap()
});

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BinaryTunnelError {
    Aborted,
    InvalidUrl(String),
    RpcMethodNotFound,
    Upgrade { message: String, fallback: bool },
    Transport(String),
}

impl fmt::Display for BinaryTunnelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Aborted => f.write_str("The operation was aborted."),
            Self::InvalidUrl(msg) => f.write_str(msg),
            Self::RpcMethodNotFound => f.write_str("rpc.method_not_found"),
            Self::Upgrade { message, .. } => f.write_str(message),
            Self::Transport(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for BinaryTunnelError {}

/// Matches `BrowserTunnelSocket.open` HTTP upgrade status fallback classification.
pub fn upgrade_status_fallback(status: u16) -> bool {
    matches!(
        status,
        200 | 204 | 400 | 404 | 405 | 426 | 501 | 502 | 503 | 504
    )
}

/// Request handed to a WebSocket/stream-mux transport connector.
#[derive(Clone, Debug)]
pub struct TunnelOpenRequest {
    pub url: Url,
    pub headers: BTreeMap<String, String>,
    pub signal: AbortSignal,
    pub stream_window_bytes: usize,
}

/// Full-duplex binary stream opened over a multiplexed tunnel.
pub struct TunnelStream {
    outbound: Mutex<Option<mpsc::UnboundedSender<Vec<u8>>>>,
    inbound: mpsc::UnboundedReceiver<Result<Vec<u8>, BinaryTunnelError>>,
    destroyed: Arc<AtomicBool>,
    on_destroy: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl fmt::Debug for TunnelStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TunnelStream")
            .field("destroyed", &self.destroyed.load(Ordering::SeqCst))
            .finish()
    }
}

impl TunnelStream {
    pub fn new(
        outbound: mpsc::UnboundedSender<Vec<u8>>,
        inbound: mpsc::UnboundedReceiver<Result<Vec<u8>, BinaryTunnelError>>,
        on_destroy: impl FnOnce() + Send + 'static,
    ) -> Self {
        Self {
            outbound: Mutex::new(Some(outbound)),
            inbound,
            destroyed: Arc::new(AtomicBool::new(false)),
            on_destroy: Mutex::new(Some(Box::new(on_destroy))),
        }
    }

    pub fn write(&self, data: &[u8]) -> Result<(), BinaryTunnelError> {
        if self.destroyed.load(Ordering::SeqCst) {
            return Err(BinaryTunnelError::Transport("Stream is destroyed.".into()));
        }
        let guard = self.outbound.lock().unwrap();
        let Some(tx) = guard.as_ref() else {
            return Err(BinaryTunnelError::Transport("Stream is half-closed.".into()));
        };
        tx.send(data.to_vec())
            .map_err(|_| BinaryTunnelError::Transport("Tunnel stream closed.".into()))
    }

    /// Sends optional final bytes and closes the outbound half of the stream (FIN).
    pub fn end(&self, data: Option<&[u8]>) -> Result<(), BinaryTunnelError> {
        if let Some(chunk) = data
            && !chunk.is_empty()
        {
            self.write(chunk)?;
        }
        self.outbound.lock().unwrap().take();
        Ok(())
    }

    pub async fn read(&mut self) -> Result<Option<Vec<u8>>, BinaryTunnelError> {
        match self.inbound.recv().await {
            Some(Ok(chunk)) => Ok(Some(chunk)),
            Some(Err(err)) => Err(err),
            None => Ok(None),
        }
    }

    pub fn destroy(&self) {
        if self.destroyed.swap(true, Ordering::SeqCst) {
            return;
        }
        self.outbound.lock().unwrap().take();
        if let Some(cleanup) = self.on_destroy.lock().unwrap().take() {
            cleanup();
        }
    }
}

/// Abstract client-side multiplexed binary tunnel (`StreamMux.ClientMux`).
pub trait TunnelMux: Send + Sync {
    fn is_closed(&self) -> bool;
    fn open_stream(
        &self,
        target: TunnelTarget,
        signal: AbortSignal,
    ) -> BoxFuture<Result<TunnelStream, BinaryTunnelError>>;
    fn close(&self);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TunnelServer {
    pub url: String,
    pub headers: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TunnelAttachment {
    pub session_id: SessionID,
    pub connection_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TunnelLocation {
    pub directory: String,
    pub workspace: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TunnelTicket {
    pub ticket: String,
}

pub type TicketIssuer =
    Arc<dyn Fn(AbortSignal) -> BoxFuture<Result<TunnelTicket, BinaryTunnelError>> + Send + Sync>;
pub type TunnelConnector = Arc<
    dyn Fn(TunnelOpenRequest) -> BoxFuture<Result<Arc<dyn TunnelMux>, BinaryTunnelError>>
        + Send
        + Sync,
>;
pub type ClockFn = Arc<dyn Fn() -> u64 + Send + Sync>;

pub struct BinaryTunnelInput {
    pub server: TunnelServer,
    pub attachment: TunnelAttachment,
    pub location: TunnelLocation,
    pub issue: TicketIssuer,
    pub connect: TunnelConnector,
    pub now: Option<ClockFn>,
}

type ConnectResult = Result<Option<Arc<dyn TunnelMux>>, BinaryTunnelError>;
type ConnectingRx = watch::Receiver<Option<ConnectResult>>;

struct TunnelState {
    enabled: bool,
    retry_after: u64,
    active: Option<Arc<dyn TunnelMux>>,
    connecting: Option<ConnectingRx>,
}

struct TunnelInner {
    server: TunnelServer,
    attachment: TunnelAttachment,
    location: TunnelLocation,
    issue: TicketIssuer,
    connect: TunnelConnector,
    now: ClockFn,
    lifetime: AbortSignal,
    state: Mutex<TunnelState>,
}

fn system_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Builds the WebSocket upgrade URL and sanitized headers for the binary tunnel handshake.
pub fn build_handshake(
    server: &TunnelServer,
    attachment: &TunnelAttachment,
    location: &TunnelLocation,
    ticket: &str,
) -> Result<(Url, BTreeMap<String, String>), BinaryTunnelError> {
    let mut url = Url::parse(&server.url)
        .map_err(|_| BinaryTunnelError::InvalidUrl("Invalid browser tunnel server URL.".into()))?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(BinaryTunnelError::InvalidUrl(
            "Invalid browser tunnel server URL.".into(),
        ));
    }
    let next_scheme = if url.scheme() == "https" { "wss" } else { "ws" };
    url.set_scheme(next_scheme)
        .map_err(|()| BinaryTunnelError::InvalidUrl("Invalid browser tunnel server URL.".into()))?;

    let trimmed = url.path().trim_end_matches('/').to_string();
    url.set_path(&format!("{trimmed}{BROWSER_TUNNEL_PATH}"));
    url.set_query(None);
    url.set_fragment(None);
    {
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair("location[directory]", &location.directory);
        if let Some(workspace) = location.workspace.as_deref()
            && !workspace.is_empty()
        {
            pairs.append_pair("location[workspace]", workspace);
        }
    }

    let mut headers: BTreeMap<String, String> = server
        .headers
        .iter()
        .filter(|(name, _)| !FORBIDDEN_HEADER.is_match(name))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    headers.insert(TICKET_HEADER.to_string(), ticket.to_string());
    headers.insert(
        SESSION_HEADER.to_string(),
        attachment.session_id.as_str().to_string(),
    );
    headers.insert(
        CONNECTION_HEADER.to_string(),
        attachment.connection_id.clone(),
    );

    Ok((url, headers))
}

#[derive(Clone)]
pub struct BinaryTunnel {
    inner: Arc<TunnelInner>,
}

impl BinaryTunnel {
    pub fn negotiate(&self, capabilities: Option<&[String]>) {
        let enabled = capabilities.is_some_and(|list| list.iter().any(|c| c == STREAM_CAPABILITY));
        self.inner.state.lock().unwrap().enabled = enabled;
    }

    pub async fn open(
        &self,
        target: TunnelTarget,
        signal: AbortSignal,
    ) -> Result<Option<TunnelStream>, BinaryTunnelError> {
        if self.inner.lifetime.is_aborted() || signal.is_aborted() {
            return Err(BinaryTunnelError::Aborted);
        }

        let existing_or_wait = {
            let mut state = self.inner.state.lock().unwrap();
            if !state.enabled || (self.inner.now)() < state.retry_after {
                return Ok(None);
            }
            if let Some(active) = state.active.as_ref()
                && !active.is_closed()
            {
                Ok(Arc::clone(active))
            } else if let Some(rx) = state.connecting.as_ref() {
                Err(rx.clone())
            } else {
                let (tx, rx) = watch::channel(None);
                state.connecting = Some(rx.clone());
                let inner = Arc::clone(&self.inner);
                tokio::spawn(async move {
                    let result = run_connect(&inner).await;
                    {
                        let mut st = inner.state.lock().unwrap();
                        st.connecting = None;
                        if let Ok(Some(ref mux)) = result {
                            st.active = Some(Arc::clone(mux));
                        }
                    }
                    let _ = tx.send(Some(result));
                });
                Err(rx)
            }
        };

        let mux = match existing_or_wait {
            Ok(active) => Some(active),
            Err(mut rx) => tokio::select! {
                () = self.inner.lifetime.cancelled() => return Err(BinaryTunnelError::Aborted),
                () = signal.cancelled() => return Err(BinaryTunnelError::Aborted),
                res = wait_for_connect(&mut rx) => res?,
            },
        };

        if signal.is_aborted() || self.inner.lifetime.is_aborted() {
            return Err(BinaryTunnelError::Aborted);
        }

        // Only a failure negotiating the WebSocket permits fallback. Never retry an open or replay an active stream.
        let Some(mux) = mux else {
            return Ok(None);
        };
        let stream = mux.open_stream(target, signal).await?;
        Ok(Some(stream))
    }

    pub fn close(&self) {
        self.inner.lifetime.abort();
        let active = self.inner.state.lock().unwrap().active.take();
        if let Some(mux) = active {
            mux.close();
        }
    }
}

async fn wait_for_connect(rx: &mut ConnectingRx) -> ConnectResult {
    loop {
        if let Some(result) = rx.borrow().clone() {
            return result;
        }
        if rx.changed().await.is_err() {
            return Err(BinaryTunnelError::Aborted);
        }
    }
}

async fn run_connect(inner: &TunnelInner) -> ConnectResult {
    let attempt = async {
        // Validate URL before issuing a ticket, matching TS ordering.
        let _ = build_handshake(&inner.server, &inner.attachment, &inner.location, "")?;
        let issued = (inner.issue)(inner.lifetime.clone()).await?;
        let (url, headers) = build_handshake(
            &inner.server,
            &inner.attachment,
            &inner.location,
            &issued.ticket,
        )?;
        let mux = (inner.connect)(TunnelOpenRequest {
            url,
            headers,
            signal: inner.lifetime.clone(),
            stream_window_bytes: DEFAULT_CLIENT_STREAM_WINDOW_BYTES,
        })
        .await?;
        if inner.lifetime.is_aborted() {
            mux.close();
            return Err(BinaryTunnelError::Aborted);
        }
        Ok(mux)
    }
    .await;

    match attempt {
        Ok(mux) => Ok(Some(mux)),
        Err(error) => {
            if inner.lifetime.is_aborted() {
                return Err(BinaryTunnelError::Aborted);
            }
            let permits_fallback = matches!(
                error,
                BinaryTunnelError::RpcMethodNotFound
                    | BinaryTunnelError::Upgrade { fallback: true, .. }
            );
            if !permits_fallback {
                return Err(error);
            }
            let retry_at = (inner.now)().saturating_add(RETRY_DELAY_MS);
            inner.state.lock().unwrap().retry_after = retry_at;
            Ok(None)
        }
    }
}

pub fn create_binary_tunnel(input: BinaryTunnelInput) -> BinaryTunnel {
    BinaryTunnel {
        inner: Arc::new(TunnelInner {
            server: input.server,
            attachment: input.attachment,
            location: input.location,
            issue: input.issue,
            connect: input.connect,
            now: input.now.unwrap_or_else(|| Arc::new(system_now_ms)),
            lifetime: AbortSignal::new(),
            state: Mutex::new(TunnelState {
                enabled: false,
                retry_after: 0,
                active: None,
                connecting: None,
            }),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::atomic::AtomicU64;

    #[derive(Clone, Debug)]
    struct RecordedHandshake {
        url: String,
        ticket: Option<String>,
        cookie: Option<String>,
    }

    type ActiveStreamMap = HashMap<u64, mpsc::UnboundedSender<Result<Vec<u8>, BinaryTunnelError>>>;

    struct EchoMux {
        closed: AtomicBool,
        next_stream_id: AtomicU64,
        expected_target: TunnelTarget,
        chunks: Arc<Mutex<Vec<String>>>,
        active_streams: Arc<Mutex<ActiveStreamMap>>,
    }

    impl EchoMux {
        fn new(expected_target: TunnelTarget, chunks: Arc<Mutex<Vec<String>>>) -> Self {
            Self {
                closed: AtomicBool::new(false),
                next_stream_id: AtomicU64::new(1),
                expected_target,
                chunks,
                active_streams: Arc::new(Mutex::new(HashMap::new())),
            }
        }

        fn terminate(&self) {
            self.closed.store(true, Ordering::SeqCst);
            let streams = std::mem::take(&mut *self.active_streams.lock().unwrap());
            for tx in streams.into_values() {
                let _ = tx.send(Err(BinaryTunnelError::Transport(
                    "Browser tunnel disconnected.".into(),
                )));
            }
        }
    }

    impl TunnelMux for EchoMux {
        fn is_closed(&self) -> bool {
            self.closed.load(Ordering::SeqCst)
        }

        fn open_stream(
            &self,
            target: TunnelTarget,
            signal: AbortSignal,
        ) -> BoxFuture<Result<TunnelStream, BinaryTunnelError>> {
            let expected = self.expected_target.clone();
            let chunks = Arc::clone(&self.chunks);
            let closed = self.is_closed();
            let stream_id = self.next_stream_id.fetch_add(1, Ordering::SeqCst);
            let active_streams = Arc::clone(&self.active_streams);
            let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Vec<u8>>();
            let (in_tx, in_rx) = mpsc::unbounded_channel::<Result<Vec<u8>, BinaryTunnelError>>();
            if !closed {
                active_streams
                    .lock()
                    .unwrap()
                    .insert(stream_id, in_tx.clone());
            }

            Box::pin(async move {
                if signal.is_aborted() {
                    active_streams.lock().unwrap().remove(&stream_id);
                    return Err(BinaryTunnelError::Aborted);
                }
                if closed {
                    active_streams.lock().unwrap().remove(&stream_id);
                    return Err(BinaryTunnelError::Transport("Mux closed.".into()));
                }
                assert_eq!(target, expected);

                let echo_streams = Arc::clone(&active_streams);
                let echo_in = in_tx;
                tokio::spawn(async move {
                    while let Some(data) = out_rx.recv().await {
                        chunks
                            .lock()
                            .unwrap()
                            .push(String::from_utf8_lossy(&data).into_owned());
                        if echo_in.send(Ok(data)).is_err() {
                            break;
                        }
                    }
                    // Half-close: remove registry handle and drop echo_in to signal EOF.
                    echo_streams.lock().unwrap().remove(&stream_id);
                });

                let cleanup_streams = Arc::clone(&active_streams);
                Ok(TunnelStream::new(out_tx, in_rx, move || {
                    cleanup_streams.lock().unwrap().remove(&stream_id);
                }))
            })
        }

        fn close(&self) {
            self.terminate();
        }
    }

    struct Fixture {
        tunnel: BinaryTunnel,
        destination: TunnelTarget,
        chunks: Arc<Mutex<Vec<String>>>,
        handshakes: Arc<Mutex<Vec<RecordedHandshake>>>,
        status: Arc<Mutex<u16>>,
        now: Arc<AtomicU64>,
        muxes: Arc<Mutex<Vec<Arc<EchoMux>>>>,
    }

    impl Fixture {
        fn new() -> Self {
            let destination = TunnelTarget {
                host: "127.0.0.1".to_string(),
                port: 43210,
            };
            let chunks = Arc::new(Mutex::new(Vec::<String>::new()));
            let handshakes = Arc::new(Mutex::new(Vec::<RecordedHandshake>::new()));
            let status = Arc::new(Mutex::new(101u16));
            let now = Arc::new(AtomicU64::new(1));
            let issued = Arc::new(AtomicU64::new(0));
            let muxes = Arc::new(Mutex::new(Vec::<Arc<EchoMux>>::new()));

            let issue_counter = Arc::clone(&issued);
            let issue: TicketIssuer = Arc::new(move |_signal| {
                let n = issue_counter.fetch_add(1, Ordering::SeqCst) + 1;
                Box::pin(async move {
                    Ok(TunnelTicket {
                        ticket: format!("ticket-{n}"),
                    })
                })
            });

            let hs_ref = Arc::clone(&handshakes);
            let status_ref = Arc::clone(&status);
            let chunks_ref = Arc::clone(&chunks);
            let muxes_ref = Arc::clone(&muxes);
            let dest_ref = destination.clone();
            let connect: TunnelConnector = Arc::new(move |req| {
                let hs_ref = Arc::clone(&hs_ref);
                let status_ref = Arc::clone(&status_ref);
                let chunks_ref = Arc::clone(&chunks_ref);
                let muxes_ref = Arc::clone(&muxes_ref);
                let dest_ref = dest_ref.clone();
                Box::pin(async move {
                    let path_and_query = match req.url.query() {
                        Some(q) => format!("{}?{q}", req.url.path()),
                        None => req.url.path().to_string(),
                    };
                    hs_ref.lock().unwrap().push(RecordedHandshake {
                        url: path_and_query,
                        ticket: req.headers.get(TICKET_HEADER).cloned(),
                        cookie: req.headers.get("cookie").cloned(),
                    });
                    let code = *status_ref.lock().unwrap();
                    if code != 101 {
                        return Err(BinaryTunnelError::Upgrade {
                            message: format!("Browser WebSocket upgrade returned HTTP {code}."),
                            fallback: upgrade_status_fallback(code),
                        });
                    }
                    let mux = Arc::new(EchoMux::new(dest_ref, chunks_ref));
                    muxes_ref.lock().unwrap().push(Arc::clone(&mux));
                    Ok(mux as Arc<dyn TunnelMux>)
                })
            });

            let now_ref = Arc::clone(&now);
            let mut headers = BTreeMap::new();
            headers.insert("cookie".to_string(), "not-forwarded".to_string());

            let tunnel = create_binary_tunnel(BinaryTunnelInput {
                server: TunnelServer {
                    url: "http://127.0.0.1:4096/prefix/".to_string(),
                    headers,
                },
                attachment: TunnelAttachment {
                    session_id: SessionID::parse("ses_fixture").unwrap(),
                    connection_id: "attachment".to_string(),
                },
                location: TunnelLocation {
                    directory: "C:/work/test".to_string(),
                    workspace: Some("wrk_test".to_string()),
                },
                issue,
                connect,
                now: Some(Arc::new(move || now_ref.load(Ordering::SeqCst))),
            });

            Self {
                tunnel,
                destination,
                chunks,
                handshakes,
                status,
                now,
                muxes,
            }
        }

        fn set_status(&self, code: u16) {
            *self.status.lock().unwrap() = code;
        }

        fn advance(&self) {
            self.now.fetch_add(10_001, Ordering::SeqCst);
        }

        fn drop_clients(&self) {
            let list = self.muxes.lock().unwrap().clone();
            for mux in list {
                mux.terminate();
            }
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            self.tunnel.close();
            self.drop_clients();
        }
    }

    #[tokio::test]
    async fn old_servers_use_rpc_without_a_ticket_or_a_websocket_attempt() {
        let f = Fixture::new();
        f.tunnel.negotiate(None);
        let opened = f
            .tunnel
            .open(f.destination.clone(), AbortSignal::new())
            .await
            .unwrap();
        assert!(opened.is_none());
        assert!(f.handshakes.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn blocked_upgrades_fall_back_and_negotiate_again_after_a_cooldown_while_auth_denial_fails_closed()
     {
        let f = Fixture::new();
        f.tunnel
            .negotiate(Some(&[STREAM_CAPABILITY.to_string()]));

        f.set_status(404);
        assert!(
            f.tunnel
                .open(f.destination.clone(), AbortSignal::new())
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            f.tunnel
                .open(f.destination.clone(), AbortSignal::new())
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(f.handshakes.lock().unwrap().len(), 1);

        f.advance();
        f.set_status(403);
        let err = f
            .tunnel
            .open(f.destination.clone(), AbortSignal::new())
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            BinaryTunnelError::Upgrade {
                fallback: false,
                ..
            }
        ));

        f.set_status(101);
        let stream = f
            .tunnel
            .open(f.destination.clone(), AbortSignal::new())
            .await
            .unwrap();
        assert!(stream.is_some());
        stream.unwrap().destroy();

        let handshakes = f.handshakes.lock().unwrap();
        let tickets: Vec<Option<String>> = handshakes.iter().map(|h| h.ticket.clone()).collect();
        assert_eq!(
            tickets,
            vec![
                Some("ticket-1".to_string()),
                Some("ticket-2".to_string()),
                Some("ticket-3".to_string()),
            ]
        );
        assert!(handshakes.iter().all(|call| {
            call.cookie.is_none()
                && call
                    .url
                    .starts_with("/prefix/api/experimental/browser/tunnel?")
        }));
        assert!(handshakes.iter().all(|call| !call.url.contains("ticket-")));
    }

    #[tokio::test]
    async fn disconnect_fails_an_active_stream_and_reconnects_new_streams_with_one_fresh_ticket() {
        let f = Fixture::new();
        f.tunnel
            .negotiate(Some(&[STREAM_CAPABILITY.to_string()]));

        let mut interrupted = f
            .tunnel
            .open(f.destination.clone(), AbortSignal::new())
            .await
            .unwrap()
            .expect("expected a binary stream");
        interrupted.write(b"before-drop").unwrap();
        let echoed = interrupted.read().await.unwrap().unwrap();
        assert_eq!(String::from_utf8(echoed).unwrap(), "before-drop");

        f.drop_clients();
        assert!(interrupted.read().await.is_err());

        let (next_opt, concurrent_opt) = tokio::try_join!(
            f.tunnel.open(f.destination.clone(), AbortSignal::new()),
            f.tunnel.open(f.destination.clone(), AbortSignal::new()),
        )
        .unwrap();
        let mut next = next_opt.expect("expected a binary stream");
        let concurrent = concurrent_opt.expect("expected a binary stream");
        concurrent.destroy();

        let payload = vec![0x61u8; 768 * 1024 + 17];
        next.end(Some(&payload)).unwrap();
        let mut received = Vec::new();
        while let Some(chunk) = next.read().await.unwrap() {
            received.extend_from_slice(&chunk);
        }
        assert_eq!(received, payload);

        let expected_combined = format!("before-drop{}", String::from_utf8(payload).unwrap());
        assert_eq!(f.chunks.lock().unwrap().join(""), expected_combined);

        let tickets: Vec<Option<String>> = f
            .handshakes
            .lock()
            .unwrap()
            .iter()
            .map(|h| h.ticket.clone())
            .collect();
        assert_eq!(
            tickets,
            vec![Some("ticket-1".to_string()), Some("ticket-2".to_string())]
        );
    }
}
