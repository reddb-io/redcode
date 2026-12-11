//! 1:1 port of `packages/gui-extensions/src/ssh/askpass.ts`.

use super::command::{SshFailure, SshFailureCode};
use serde::Deserialize;
use std::collections::hash_map::RandomState;
use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::{Notify, Semaphore, oneshot, watch};

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

const MAX_REQUEST_BYTES: usize = 16_384;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskpassPrompt {
    pub id: String,
    pub text: String,
    pub confirm: bool,
}

pub type PromptCallback = Arc<dyn Fn(AskpassPrompt) -> BoxFuture<()> + Send + Sync>;
pub type ClearCallback = Arc<dyn Fn(String) -> BoxFuture<()> + Send + Sync>;

pub struct CreateAskpassInput {
    pub binary: String,
    pub prompt: PromptCallback,
    pub clear: ClearCallback,
}

#[derive(Deserialize)]
struct AskpassRequest {
    token: String,
    text: String,
    confirm: bool,
}

struct AskpassInner {
    port: u16,
    pending: Mutex<HashMap<String, oneshot::Sender<String>>>,
    active_streams: Mutex<HashMap<u64, TcpStream>>,
    active_connections: AtomicUsize,
    active_done_notify: Notify,
    shutdown: AtomicBool,
    shutdown_notify: Notify,
    closed_rx: watch::Receiver<bool>,
}

impl AskpassInner {
    fn trigger_shutdown(&self) {
        if self.shutdown.swap(true, Ordering::SeqCst) {
            return;
        }
        self.shutdown_notify.notify_waiters();
        // Wake the blocking accept() call cleanly.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        let streams: Vec<TcpStream> = {
            let mut map = self.active_streams.lock().unwrap();
            map.drain().map(|(_, stream)| stream).collect()
        };
        for stream in streams {
            let _ = stream.shutdown(Shutdown::Both);
        }
        self.pending.lock().unwrap().clear();
    }
}

pub struct AskpassBridge {
    pub env: BTreeMap<String, String>,
    inner: Arc<AskpassInner>,
}

impl AskpassBridge {
    pub async fn respond(&self, id: &str, value: impl Into<String>) {
        let sender = self.inner.pending.lock().unwrap().remove(id);
        if let Some(tx) = sender {
            let _ = tx.send(value.into());
        }
    }

    pub async fn closed(&self) {
        let mut rx = self.inner.closed_rx.clone();
        let _ = rx.wait_for(|&closed| closed).await;
    }

    pub async fn close(&self) {
        self.inner.trigger_shutdown();
        self.closed().await;
        loop {
            let notified = self.inner.active_done_notify.notified();
            if self.inner.active_connections.load(Ordering::SeqCst) == 0 {
                break;
            }
            notified.await;
        }
    }
}

impl Drop for AskpassBridge {
    fn drop(&mut self) {
        self.inner.trigger_shutdown();
    }
}

pub async fn create_askpass(input: CreateAskpassInput) -> Result<AskpassBridge, SshFailure> {
    let token = random_uuid();
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|err| SshFailure::new(SshFailureCode::Connection, err.to_string()))?;
    let port = listener
        .local_addr()
        .map_err(|err| SshFailure::new(SshFailureCode::Connection, err.to_string()))?
        .port();

    let (closed_tx, closed_rx) = watch::channel(false);
    let inner = Arc::new(AskpassInner {
        port,
        pending: Mutex::new(HashMap::new()),
        active_streams: Mutex::new(HashMap::new()),
        active_connections: AtomicUsize::new(0),
        active_done_notify: Notify::new(),
        shutdown: AtomicBool::new(false),
        shutdown_notify: Notify::new(),
        closed_rx,
    });

    let conn_ctx = Arc::new(ConnectionContext {
        inner: Arc::clone(&inner),
        prompts: Arc::new(Semaphore::new(1)),
        expected_token: token.clone(),
        prompt_cb: input.prompt,
        clear_cb: input.clear,
    });
    let rt_handle = tokio::runtime::Handle::current();

    thread::spawn(move || {
        let mut next_conn_id: u64 = 1;
        loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    if conn_ctx.inner.shutdown.load(Ordering::SeqCst) {
                        let _ = stream.shutdown(Shutdown::Both);
                        break;
                    }
                    let conn_id = next_conn_id;
                    next_conn_id = next_conn_id.wrapping_add(1);
                    let ctx = Arc::clone(&conn_ctx);

                    ctx.inner.active_connections.fetch_add(1, Ordering::SeqCst);
                    rt_handle.spawn(async move {
                        handle_connection(conn_id, stream, ctx).await;
                    });
                }
                Err(_) => {
                    if conn_ctx.inner.shutdown.load(Ordering::SeqCst) {
                        break;
                    }
                }
            }
        }
        let _ = closed_tx.send(true);
    });

    let display = std::env::var("DISPLAY")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "opencode".to_owned());

    let mut env = BTreeMap::new();
    env.insert("SSH_ASKPASS".to_owned(), input.binary);
    env.insert("SSH_ASKPASS_REQUIRE".to_owned(), "force".to_owned());
    env.insert("DISPLAY".to_owned(), display);
    env.insert("OPENCODE_SSH_ASKPASS_PORT".to_owned(), port.to_string());
    env.insert("OPENCODE_SSH_ASKPASS_TOKEN".to_owned(), token);

    Ok(AskpassBridge { env, inner })
}

struct ConnectionContext {
    inner: Arc<AskpassInner>,
    prompts: Arc<Semaphore>,
    expected_token: String,
    prompt_cb: PromptCallback,
    clear_cb: ClearCallback,
}

async fn handle_connection(conn_id: u64, stream: TcpStream, ctx: Arc<ConnectionContext>) {
    let inner = &ctx.inner;
    let deadline = Instant::now() + REQUEST_TIMEOUT;

    let result: Result<(), ()> = async {
        let mut read_stream = stream.try_clone().map_err(|_| ())?;
        if let Ok(tracked) = stream.try_clone() {
            inner.active_streams.lock().unwrap().insert(conn_id, tracked);
        }
        let mut write_stream = stream;

        let _ = read_stream.set_read_timeout(Some(Duration::from_millis(50)));
        let done_flag = Arc::new(AtomicBool::new(false));
        let reader_done = Arc::clone(&done_flag);

        let (req_tx, req_rx) = oneshot::channel::<Result<String, ()>>();
        let (disc_tx, mut disc_rx) = oneshot::channel::<()>();

        let reader_thread = thread::spawn(move || {
            let mut req_tx = Some(req_tx);
            let mut buffer = String::new();
            let mut received = false;
            let mut chunk = [0u8; 4096];

            loop {
                if reader_done.load(Ordering::SeqCst) {
                    break;
                }
                match read_stream.read(&mut chunk) {
                    Ok(0) => {
                        if let Some(tx) = req_tx.take() {
                            let _ = tx.send(Err(()));
                        }
                        let _ = disc_tx.send(());
                        break;
                    }
                    Ok(n) => {
                        if received {
                            let _ = disc_tx.send(());
                            break;
                        }
                        let text = String::from_utf8_lossy(&chunk[..n]);
                        buffer.push_str(&text);
                        if buffer.len() > MAX_REQUEST_BYTES {
                            if let Some(tx) = req_tx.take() {
                                let _ = tx.send(Err(()));
                            }
                            let _ = disc_tx.send(());
                            break;
                        }
                        if buffer.contains('\n') {
                            received = true;
                            if let Some(tx) = req_tx.take() {
                                let _ = tx.send(Ok(buffer.trim().to_owned()));
                            }
                        }
                    }
                    Err(err)
                        if matches!(
                            err.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                        ) =>
                    {
                        continue;
                    }
                    Err(_) => {
                        if let Some(tx) = req_tx.take() {
                            let _ = tx.send(Err(()));
                        }
                        let _ = disc_tx.send(());
                        break;
                    }
                }
            }
        });

        let raw = wait_until(req_rx, inner, deadline)
            .await
            .and_then(Result::ok)
            .and_then(Result::ok);
        let Some(raw) = raw else {
            finish_stream(&done_flag, &write_stream, reader_thread);
            return Err(());
        };

        let Ok(message) = serde_json::from_str::<AskpassRequest>(&raw) else {
            finish_stream(&done_flag, &write_stream, reader_thread);
            return Err(());
        };

        if message.token != ctx.expected_token {
            finish_stream(&done_flag, &write_stream, reader_thread);
            return Ok(());
        }

        // One scoped waiter per helper invocation. Disconnecting a helper or closing
        // the connection interrupts that waiter and advances the prompt semaphore.
        let permit = tokio::select! {
            biased;
            _ = wait_shutdown(inner) => None,
            _ = &mut disc_rx => None,
            _ = sleep_until_deadline(deadline) => None,
            res = ctx.prompts.acquire() => res.ok(),
        };

        let Some(_permit) = permit else {
            finish_stream(&done_flag, &write_stream, reader_thread);
            return Ok(());
        };

        let id = random_uuid();
        let (resp_tx, resp_rx) = oneshot::channel::<String>();
        inner.pending.lock().unwrap().insert(id.clone(), resp_tx);

        (ctx.prompt_cb)(AskpassPrompt {
            id: id.clone(),
            text: message.text,
            confirm: message.confirm,
        })
        .await;

        let value = tokio::select! {
            biased;
            _ = wait_shutdown(inner) => None,
            _ = &mut disc_rx => None,
            _ = sleep_until_deadline(deadline) => None,
            res = resp_rx => res.ok(),
        };

        if let Some(value) = value {
            let payload = serde_json::json!({ "value": value }).to_string();
            let _ = write_stream.write_all(payload.as_bytes());
            let _ = write_stream.flush();
        }

        inner.pending.lock().unwrap().remove(&id);
        (ctx.clear_cb)(id).await;
        finish_stream(&done_flag, &write_stream, reader_thread);
        Ok(())
    }
    .await;

    let _ = result;
    inner.active_streams.lock().unwrap().remove(&conn_id);
    if inner.active_connections.fetch_sub(1, Ordering::SeqCst) == 1 {
        inner.active_done_notify.notify_waiters();
    }
}

fn finish_stream(
    done_flag: &AtomicBool,
    stream: &TcpStream,
    reader: thread::JoinHandle<()>,
) {
    done_flag.store(true, Ordering::SeqCst);
    let _ = stream.shutdown(Shutdown::Both);
    let _ = reader.join();
}

async fn wait_shutdown(inner: &AskpassInner) {
    loop {
        let notified = inner.shutdown_notify.notified();
        if inner.shutdown.load(Ordering::SeqCst) {
            return;
        }
        notified.await;
    }
}

async fn sleep_until_deadline(deadline: Instant) {
    let remaining = deadline.saturating_duration_since(Instant::now());
    tokio::time::sleep(remaining).await;
}

async fn wait_until<T>(
    fut: impl Future<Output = T>,
    inner: &AskpassInner,
    deadline: Instant,
) -> Option<T> {
    tokio::select! {
        biased;
        _ = wait_shutdown(inner) => None,
        _ = sleep_until_deadline(deadline) => None,
        val = fut => Some(val),
    }
}

static UUID_COUNTER: AtomicU64 = AtomicU64::new(1);

fn random_uuid() -> String {
    let mut bytes = [0u8; 16];
    let hi = next_random_u64();
    let lo = next_random_u64();
    bytes[..8].copy_from_slice(&hi.to_le_bytes());
    bytes[8..].copy_from_slice(&lo.to_le_bytes());

    // Set RFC 4122 version 4 and variant bits.
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;

    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7],
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15],
    )
}

fn next_random_u64() -> u64 {
    let state = RandomState::new();
    let mut hasher = state.build_hasher();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    hasher.write_u128(nanos);
    hasher.write_u64(UUID_COUNTER.fetch_add(1, Ordering::Relaxed));
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc;

    async fn request(env: &BTreeMap<String, String>, text: &str, confirm: bool) -> String {
        let port: u16 = env["OPENCODE_SSH_ASKPASS_PORT"]
            .parse()
            .expect("valid askpass port");
        let token = env["OPENCODE_SSH_ASKPASS_TOKEN"].clone();
        let text = text.to_owned();

        tokio::task::spawn_blocking(move || {
            let Ok(mut stream) = TcpStream::connect(("127.0.0.1", port)) else {
                return String::new();
            };
            let payload = format!(
                "{}\n",
                serde_json::json!({ "token": token, "text": text, "confirm": confirm })
            );
            if stream.write_all(payload.as_bytes()).is_err() {
                return String::new();
            }
            let _ = stream.flush();

            let mut out = String::new();
            let _ = stream.read_to_string(&mut out);
            out
        })
        .await
        .unwrap_or_default()
    }

    #[tokio::test]
    async fn per_prompt_replies_are_isolated_including_confirmation_and_otp() {
        let (tx, mut prompts) = mpsc::unbounded_channel::<AskpassPrompt>();

        let bridge = create_askpass(CreateAskpassInput {
            binary: "unused".to_owned(),
            prompt: Arc::new(move |prompt| {
                let tx = tx.clone();
                Box::pin(async move {
                    let _ = tx.send(prompt);
                })
            }),
            clear: Arc::new(|_| Box::pin(async {})),
        })
        .await
        .expect("bridge should start");

        let env_pw = bridge.env.clone();
        let password = tokio::spawn(async move { request(&env_pw, "Password:", false).await });

        let first = prompts.recv().await.expect("first prompt");
        assert_eq!(first.text, "Password:");

        let env_otp = bridge.env.clone();
        let otp =
            tokio::spawn(async move { request(&env_otp, "Verification code:", false).await });

        bridge.respond(&first.id, "private response").await;
        assert_eq!(
            password.await.unwrap(),
            "{\"value\":\"private response\"}"
        );

        let second = prompts.recv().await.expect("second prompt");
        assert_eq!(second.text, "Verification code:");
        bridge.respond(&second.id, "123456").await;
        assert_eq!(otp.await.unwrap(), "{\"value\":\"123456\"}");

        bridge.close().await;
    }

    #[tokio::test]
    async fn closing_the_scope_closes_waiting_helpers_invalid_bridge_credentials_cannot_prompt() {
        let (prompted_tx, prompted_rx) = oneshot::channel::<()>();
        let prompted_tx = Arc::new(Mutex::new(Some(prompted_tx)));

        let bridge = create_askpass(CreateAskpassInput {
            binary: "unused".to_owned(),
            prompt: Arc::new(move |_| {
                let prompted_tx = Arc::clone(&prompted_tx);
                Box::pin(async move {
                    if let Some(tx) = prompted_tx.lock().unwrap().take() {
                        let _ = tx.send(());
                    }
                })
            }),
            clear: Arc::new(|_| Box::pin(async {})),
        })
        .await
        .expect("bridge should start");

        let mut bad_env = bridge.env.clone();
        bad_env.insert(
            "OPENCODE_SSH_ASKPASS_TOKEN".to_owned(),
            "incorrect".to_owned(),
        );
        assert_eq!(request(&bad_env, "Password:", false).await, "");

        let env_reply = bridge.env.clone();
        let reply =
            tokio::spawn(async move { request(&env_reply, "Trust fingerprint?", true).await });
        prompted_rx.await.expect("should prompt");
        bridge.close().await;
        assert_eq!(reply.await.unwrap(), "");
    }
}
