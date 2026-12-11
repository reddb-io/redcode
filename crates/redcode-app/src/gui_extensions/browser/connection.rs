//! 1:1 port of `packages/gui-extensions/src/browser/connection.ts`.

use crate::plugin_browser::rpc::{Action, Ref as BrowserRef, State as BrowserState, TabID};
use crate::util::uuid::uuid;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::watch;
use url::Url;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ElementRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InspectElement {
    pub r#ref: BrowserRef,
    pub selector: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub rect: ElementRect,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InspectEvent {
    #[serde(rename = "tabID")]
    pub tab_id: TabID,
    pub active: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element: Option<InspectElement>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PageEvent {
    #[serde(rename = "tabID")]
    pub tab_id: TabID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub zoom: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Zoom {
    In,
    Out,
    Reset,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum PaneEvent {
    Profile {
        persistent: bool,
    },
    Focus {
        #[serde(rename = "tabID")]
        tab_id: TabID,
    },
    Preview {
        path: String,
    },
    State {
        state: Option<BrowserState>,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    Embed {
        #[serde(rename = "tabID")]
        tab_id: TabID,
        embed: String,
    },
    Inspect(InspectEvent),
    Page(PageEvent),
    Address {
        #[serde(rename = "tabID")]
        tab_id: TabID,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionError {
    pub message: String,
    pub code: Option<String>,
}

impl ConnectionError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            code: None,
        }
    }

    pub fn with_code(mut self, code: impl Into<String>) -> Self {
        self.code = Some(code.into());
        self
    }
}

impl fmt::Display for ConnectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ConnectionError {}

/// The bridge rejects with code `"unavailable"` while the pane's main extension is not running.
pub fn unavailable(cause: &ConnectionError) -> bool {
    cause.code.as_deref() == Some("unavailable")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegisterInput {
    pub binding: String,
    pub server: String,
    pub session: String,
    pub restore: Option<BrowserState>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteInfo {
    pub cookies: u64,
}

/// Typed IPC client surface matching `IpcClient<(typeof BrowserPane)["spec"]>`.
pub trait BrowserPaneClient: Send + Sync {
    fn register(&self, input: RegisterInput) -> BoxFuture<Result<(), ConnectionError>>;
    fn load(&self, binding: String, tab_id: TabID) -> BoxFuture<Result<(), ConnectionError>>;
    fn command(&self, binding: String, command: Action) -> BoxFuture<Result<(), ConnectionError>>;
    fn inspect(
        &self,
        binding: String,
        tab_id: TabID,
        enabled: bool,
    ) -> BoxFuture<Result<(), ConnectionError>>;
    fn highlight(
        &self,
        binding: String,
        tab_id: TabID,
        r#ref: Option<BrowserRef>,
    ) -> BoxFuture<Result<(), ConnectionError>>;
    fn zoom(
        &self,
        binding: String,
        tab_id: TabID,
        zoom: Zoom,
    ) -> BoxFuture<Result<(), ConnectionError>>;
    fn site(&self, binding: String, tab_id: TabID) -> BoxFuture<Result<SiteInfo, ConnectionError>>;
    fn clear_site(&self, binding: String, tab_id: TabID) -> BoxFuture<Result<(), ConnectionError>>;
    fn profile(
        &self,
        binding: String,
        persistent: bool,
    ) -> BoxFuture<Result<(), ConnectionError>>;
    fn close(&self, binding: String) -> BoxFuture<Result<(), ConnectionError>>;
}

pub type CancelTimerFn = Box<dyn FnOnce() + Send>;
pub type TimerCallback = Box<dyn FnOnce() + Send>;

/// Timer scheduler abstraction allowing deterministic fake timers in unit tests.
pub trait TimerScheduler: Send + Sync {
    fn schedule(&self, delay_ms: u64, callback: TimerCallback) -> CancelTimerFn;
}

struct TokioTimerScheduler;

impl TimerScheduler for TokioTimerScheduler {
    fn schedule(&self, delay_ms: u64, callback: TimerCallback) -> CancelTimerFn {
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let task = handle.spawn(async move {
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                callback();
            });
            Box::new(move || task.abort())
        } else {
            Box::new(|| {})
        }
    }
}

static NEXT_REGISTRATION_ID: AtomicU64 = AtomicU64::new(1);

type ReadyRx = watch::Receiver<Option<Result<(), ConnectionError>>>;
type UnsubscribeFn = Box<dyn FnOnce() + Send>;

struct RegistrationInner {
    id: u64,
    binding: String,
    client: Arc<dyn BrowserPaneClient>,
    closed: AtomicBool,
    stop: Mutex<Option<UnsubscribeFn>>,
    ready: ReadyRx,
}

#[derive(Clone)]
pub struct Registration {
    inner: Arc<RegistrationInner>,
}

impl fmt::Debug for Registration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Registration")
            .field("id", &self.inner.id)
            .field("binding", &self.inner.binding)
            .finish()
    }
}

impl PartialEq for Registration {
    fn eq(&self, other: &Self) -> bool {
        self.inner.id == other.inner.id
    }
}

impl Eq for Registration {}

async fn await_ready(mut rx: ReadyRx) -> Result<(), ConnectionError> {
    loop {
        if let Some(res) = rx.borrow().clone() {
            return res;
        }
        if rx.changed().await.is_err() {
            return Err(ConnectionError::new("browser.pane.registration.closed"));
        }
    }
}

impl Registration {
    pub fn id(&self) -> u64 {
        self.inner.id
    }

    pub fn binding(&self) -> &str {
        &self.inner.binding
    }

    /// Creates a restored tab's page, which then reports its embed.
    pub fn load(&self, tab_id: TabID) {
        if self.inner.closed.load(Ordering::SeqCst) {
            return;
        }
        let ready = self.inner.ready.clone();
        let client = Arc::clone(&self.inner.client);
        let binding = self.inner.binding.clone();
        spawn_detached(async move {
            if await_ready(ready).await.is_ok() {
                let _ = client.load(binding, tab_id).await;
            }
        });
    }

    pub fn command(&self, command: Action) -> BoxFuture<Result<(), ConnectionError>> {
        let ready = self.inner.ready.clone();
        let client = Arc::clone(&self.inner.client);
        let binding = self.inner.binding.clone();
        Box::pin(async move {
            await_ready(ready).await?;
            client.command(binding, command).await
        })
    }

    pub fn inspect(&self, tab_id: TabID, enabled: bool) {
        if self.inner.closed.load(Ordering::SeqCst) {
            return;
        }
        let ready = self.inner.ready.clone();
        let client = Arc::clone(&self.inner.client);
        let binding = self.inner.binding.clone();
        spawn_detached(async move {
            if await_ready(ready).await.is_ok() {
                let _ = client.inspect(binding, tab_id, enabled).await;
            }
        });
    }

    pub fn highlight(&self, tab_id: TabID, r#ref: Option<BrowserRef>) {
        if self.inner.closed.load(Ordering::SeqCst) {
            return;
        }
        let ready = self.inner.ready.clone();
        let client = Arc::clone(&self.inner.client);
        let binding = self.inner.binding.clone();
        spawn_detached(async move {
            if await_ready(ready).await.is_ok() {
                let _ = client.highlight(binding, tab_id, r#ref).await;
            }
        });
    }

    pub fn zoom(&self, tab_id: TabID, zoom: Zoom) {
        if self.inner.closed.load(Ordering::SeqCst) {
            return;
        }
        let ready = self.inner.ready.clone();
        let client = Arc::clone(&self.inner.client);
        let binding = self.inner.binding.clone();
        spawn_detached(async move {
            if await_ready(ready).await.is_ok() {
                let _ = client.zoom(binding, tab_id, zoom).await;
            }
        });
    }

    pub fn site(&self, tab_id: TabID) -> BoxFuture<Result<SiteInfo, ConnectionError>> {
        let ready = self.inner.ready.clone();
        let client = Arc::clone(&self.inner.client);
        let binding = self.inner.binding.clone();
        Box::pin(async move {
            await_ready(ready).await?;
            client.site(binding, tab_id).await
        })
    }

    pub fn clear_site(&self, tab_id: TabID) -> BoxFuture<Result<(), ConnectionError>> {
        let ready = self.inner.ready.clone();
        let client = Arc::clone(&self.inner.client);
        let binding = self.inner.binding.clone();
        Box::pin(async move {
            await_ready(ready).await?;
            client.clear_site(binding, tab_id).await
        })
    }

    pub fn profile(&self, persistent: bool) -> BoxFuture<Result<(), ConnectionError>> {
        let ready = self.inner.ready.clone();
        let client = Arc::clone(&self.inner.client);
        let binding = self.inner.binding.clone();
        Box::pin(async move {
            await_ready(ready).await?;
            client.profile(binding, persistent).await
        })
    }

    pub fn close(&self) {
        if self.inner.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Some(stop) = self.inner.stop.lock().unwrap().take() {
            stop();
        }
        let ready = self.inner.ready.clone();
        let client = Arc::clone(&self.inner.client);
        let binding = self.inner.binding.clone();
        spawn_detached(async move {
            if await_ready(ready).await.is_ok() {
                let _ = client.close(binding).await;
            }
        });
    }
}

fn spawn_detached(fut: impl Future<Output = ()> + Send + 'static) {
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(fut);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConnectionState {
    pub registration: Option<Registration>,
    pub browser: Option<BrowserState>,
    /// Host embed per tab page of the current registration.
    pub embeds: BTreeMap<String, String>,
    pub suspended: bool,
    pub persistent: Option<bool>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionTarget {
    pub server: String,
    pub session: String,
}

pub type PaneEventListener = Arc<dyn Fn(PaneEvent) + Send + Sync>;
pub type ClientFn = Arc<dyn Fn() -> Option<Arc<dyn BrowserPaneClient>> + Send + Sync>;
pub type ListenFn = Arc<dyn Fn(String, PaneEventListener) -> UnsubscribeFn + Send + Sync>;
pub type TargetFn = Arc<dyn Fn() -> ConnectionTarget + Send + Sync>;
pub type MirrorFn = Arc<dyn Fn() + Send + Sync>;
pub type ChangeFn = Arc<dyn Fn(ConnectionState, MirrorFn, bool) + Send + Sync>;
pub type FocusFn = Arc<dyn Fn(TabID) + Send + Sync>;
pub type PreviewFn = Arc<dyn Fn(String) + Send + Sync>;
pub type InspectFn = Arc<dyn Fn(InspectEvent) + Send + Sync>;
pub type PageFn = Arc<dyn Fn(PageEvent) + Send + Sync>;
pub type AddressFn = Arc<dyn Fn(TabID) + Send + Sync>;

pub struct StripCallbacks {
    pub stored: Arc<dyn Fn() -> Vec<String> + Send + Sync>,
    pub open: Arc<dyn Fn(TabID) + Send + Sync>,
    pub close: Arc<dyn Fn(String) + Send + Sync>,
}

pub struct ConnectionInput {
    pub client: ClientFn,
    pub listen: ListenFn,
    pub target: TargetFn,
    pub change: ChangeFn,
    pub strip: StripCallbacks,
    pub focus: FocusFn,
    pub preview: PreviewFn,
    pub inspect: InspectFn,
    pub page: PageFn,
    pub address: AddressFn,
    pub scheduler: Option<Arc<dyn TimerScheduler>>,
}

type OpeningRx = watch::Receiver<Option<Result<(), ConnectionError>>>;

struct MutableState {
    state: ConnectionState,
    disposed: bool,
    blocked: bool,
    attempts: u32,
    retry: Option<CancelTimerFn>,
    // A registration was wanted while the pane's Ipc was gone; it registers once the Ipc is back.
    lost: bool,
    // Tab IDs of the last inventory the strip received, to tell new tabs from ones the user just closed.
    known: Option<Vec<TabID>>,
    // A native inventory the strip has not received yet; the next mirror that runs prunes with it.
    pruning: bool,
    changing_profile: bool,
    opening_urls: HashMap<String, OpeningRx>,
}

struct ConnectionInner {
    client: ClientFn,
    listen: ListenFn,
    target: TargetFn,
    change: ChangeFn,
    strip: StripCallbacks,
    focus: FocusFn,
    preview: PreviewFn,
    inspect: InspectFn,
    page: PageFn,
    address: AddressFn,
    scheduler: Arc<dyn TimerScheduler>,
    mutable: Mutex<MutableState>,
}

impl ConnectionInner {
    fn mirror(self: &Arc<Self>) {
        let (previous, ids, prune) = {
            let mut m = self.mutable.lock().unwrap();
            let previous: HashSet<String> = m
                .known
                .clone()
                .unwrap_or_default()
                .into_iter()
                .map(|id| id.as_str().to_string())
                .collect();
            let ids: Option<Vec<TabID>> = m
                .state
                .browser
                .as_ref()
                .map(|b| b.tabs.iter().map(|t| t.id.clone()).collect());
            let prune = m.pruning;
            m.known = ids.clone();
            m.pruning = false;
            (previous, ids, prune)
        };

        let Some(ids) = ids else {
            return;
        };

        if prune {
            let listed: HashSet<&str> = ids.iter().map(TabID::as_str).collect();
            let to_close: Vec<String> = (self.strip.stored)()
                .into_iter()
                .filter(|tab_id| !listed.contains(tab_id.as_str()))
                .collect();
            for tab_id in to_close {
                (self.strip.close)(tab_id);
            }
        }

        for tab_id in ids {
            if !previous.contains(tab_id.as_str()) {
                (self.strip.open)(tab_id);
            }
        }
    }

    fn publish(self: &Arc<Self>, native: bool) {
        let snapshot = {
            let mut m = self.mutable.lock().unwrap();
            m.pruning |= native;
            m.state.clone()
        };
        let weak = Arc::clone(self);
        let mirror_fn: MirrorFn = Arc::new(move || weak.mirror());
        (self.change)(snapshot, mirror_fn, native);
    }

    // The pane itself is unreachable while its main extension restarts or is disabled, and main drops every
    // binding without reporting it. Keep the tabs, like an idle eviction, and register again when it returns.
    fn suspend(self: &Arc<Self>, registration: &Registration) {
        let should_run = {
            let mut m = self.mutable.lock().unwrap();
            if m.disposed || m.state.registration.as_ref() != Some(registration) {
                false
            } else {
                m.lost = true;
                m.state.registration = None;
                m.state.embeds.clear();
                m.state.suspended = true;
                m.state.error = None;
                true
            }
        };
        if !should_run {
            return;
        }
        registration.close();
        self.publish(false);
    }

    // Main closed the binding, or never took it (an SSH server's endpoint is missing while it reconnects).
    // Keep the tabs and register again with backoff; commands sent through it already failed and are not replayed.
    fn reopen(self: &Arc<Self>, registration: &Registration) {
        let delay_ms = {
            let mut m = self.mutable.lock().unwrap();
            if m.disposed || m.state.registration.as_ref() != Some(registration) {
                return;
            }
            m.state.registration = None;
            m.state.embeds.clear();
            m.state.suspended = false;
            m.state.error = None;
            let shift = m.attempts;
            m.attempts = m.attempts.saturating_add(1);
            let exp = 1u64.checked_shl(shift).unwrap_or(u64::MAX);
            30_000u64.min(1_000u64.saturating_mul(exp))
        };

        registration.close();
        self.publish(false);

        let inner = Arc::clone(self);
        let cancel = self.scheduler.schedule(
            delay_ms,
            Box::new(move || {
                inner.register();
            }),
        );
        let mut m = self.mutable.lock().unwrap();
        if m.disposed {
            cancel();
        } else if let Some(prev) = m.retry.replace(cancel) {
            prev();
        }
    }

    fn register(self: &Arc<Self>) {
        {
            let m = self.mutable.lock().unwrap();
            if m.disposed || m.blocked || m.state.registration.is_some() || m.changing_profile {
                return;
            }
        }
        let Some(current) = (self.client)() else {
            self.mutable.lock().unwrap().lost = true;
            return;
        };

        let restore = {
            let mut m = self.mutable.lock().unwrap();
            if m.disposed || m.blocked || m.state.registration.is_some() || m.changing_profile {
                return;
            }
            m.lost = false;
            if let Some(prev) = m.retry.take() {
                prev();
            }
            m.state.browser.clone()
        };

        let target = (self.target)();
        let binding = uuid();
        let (ready_tx, ready_rx) = watch::channel(None);
        let reg_id = NEXT_REGISTRATION_ID.fetch_add(1, Ordering::SeqCst);

        let reg = Registration {
            inner: Arc::new(RegistrationInner {
                id: reg_id,
                binding: binding.clone(),
                client: Arc::clone(&current),
                closed: AtomicBool::new(false),
                stop: Mutex::new(None),
                ready: ready_rx,
            }),
        };

        let listener_inner = Arc::clone(self);
        let listener_reg = reg.clone();
        let stop = (self.listen)(
            binding.clone(),
            Arc::new(move |event| {
                if listener_reg.inner.closed.load(Ordering::SeqCst) {
                    return;
                }
                listener_inner.handle_event(&listener_reg, event);
            }),
        );
        *reg.inner.stop.lock().unwrap() = Some(stop);

        // Call client.register synchronously so callers/tests observe the invocation immediately.
        let ready_fut = current.register(RegisterInput {
            binding,
            server: target.server,
            session: target.session,
            restore,
        });

        {
            let mut m = self.mutable.lock().unwrap();
            m.state.registration = Some(reg.clone());
            m.state.embeds.clear();
            m.state.suspended = false;
            m.state.persistent = None;
            m.state.error = None;
        }
        self.publish(false);

        let fail_inner = Arc::clone(self);
        let fail_reg = reg.clone();
        spawn_detached(async move {
            let result = ready_fut.await;
            if let Err(ref error) = result {
                if unavailable(error) {
                    fail_inner.suspend(&fail_reg);
                } else if error.message != "browser.pane.registration.closed" {
                    // Main closed a binding it took; its closed-state event decides, whichever arrives first.
                    fail_inner.reopen(&fail_reg);
                }
            }
            let _ = ready_tx.send(Some(result));
        });
    }

    fn handle_event(self: &Arc<Self>, registration: &Registration, event: PaneEvent) {
        {
            let m = self.mutable.lock().unwrap();
            if m.disposed || m.state.registration.as_ref() != Some(registration) {
                return;
            }
        }

        match event {
            PaneEvent::Focus { tab_id } => (self.focus)(tab_id),
            PaneEvent::Preview { path } => (self.preview)(path),
            PaneEvent::Inspect(ev) => (self.inspect)(ev),
            PaneEvent::Page(ev) => (self.page)(ev),
            PaneEvent::Address { tab_id } => (self.address)(tab_id),
            PaneEvent::Profile { persistent } => {
                self.mutable.lock().unwrap().state.persistent = Some(persistent);
                self.publish(false);
            }
            PaneEvent::Embed { tab_id, embed } => {
                self.mutable
                    .lock()
                    .unwrap()
                    .state
                    .embeds
                    .insert(tab_id.as_str().to_string(), embed);
                self.publish(false);
            }
            PaneEvent::State { state, error } => {
                if matches!(
                    error.as_deref(),
                    Some("browser.pane.unsupported" | "browser.pane.replaced")
                ) {
                    {
                        let mut m = self.mutable.lock().unwrap();
                        m.blocked = true;
                        m.state.registration = None;
                        m.state.embeds.clear();
                        m.state.browser = None;
                        m.state.error = error;
                    }
                    registration.close();
                    self.publish(false);
                    return;
                }

                if error.as_deref() == Some("browser.pane.registration.closed") {
                    self.reopen(registration);
                    return;
                }

                if error.as_deref() == Some("browser.pane.suspended") {
                    {
                        let mut m = self.mutable.lock().unwrap();
                        m.state.registration = None;
                        m.state.embeds.clear();
                        m.state.suspended = true;
                        if let Some(next) = state {
                            m.state.browser = Some(next);
                        }
                        m.state.error = None;
                    }
                    registration.close();
                    self.publish(false);
                    // Idle eviction has no retry timer. A user or Session execution wakes it on demand.
                    return;
                }

                {
                    let mut m = self.mutable.lock().unwrap();
                    if state.is_some() {
                        m.attempts = 0;
                    }
                    m.state.browser = state;
                    m.state.error = error;
                }
                self.publish(true);
            }
        }
    }
}

/// Owns native registration, retry, and suspended tab metadata independently of the mounted session route,
/// and mirrors the desktop's tabs into the session's strip.
#[derive(Clone)]
pub struct Connection {
    inner: Arc<ConnectionInner>,
}

impl Connection {
    pub fn wake(&self) {
        self.inner.register();
    }

    /// Follows the pane's Ipc going away and coming back.
    pub fn refresh(&self) {
        if (self.inner.client)().is_none() {
            let reg = self.inner.mutable.lock().unwrap().state.registration.clone();
            if let Some(registration) = reg {
                self.inner.suspend(&registration);
            }
            return;
        }

        let was_lost = self.inner.mutable.lock().unwrap().lost;
        if was_lost {
            self.inner.register();
        }
    }

    pub fn command(&self, command: Action) -> BoxFuture<Result<(), ConnectionError>> {
        self.inner.register();
        let registration = self.inner.mutable.lock().unwrap().state.registration.clone();
        let Some(registration) = registration else {
            let mut err = ConnectionError::new("browser.pane.unavailable");
            if (self.inner.client)().is_none() {
                err = err.with_code("unavailable");
            }
            return Box::pin(async move { Err(err) });
        };

        // Opening a link to an already loaded page should reveal it, not allocate another native page.
        // A blank tabs.open remains the user's explicit request for a separate tab.
        let (open_url, focus_flag) = match &command {
            Action::TabsOpen {
                url: Some(raw),
                focus,
            } if !raw.is_empty() => {
                let normalized = Url::parse(raw)
                    .map(|u| u.to_string())
                    .unwrap_or_else(|_| raw.clone());
                (Some(normalized), *focus)
            }
            _ => (None, None),
        };

        if let Some(ref url) = open_url {
            let pending = self
                .inner
                .mutable
                .lock()
                .unwrap()
                .opening_urls
                .get(url)
                .cloned();
            if let Some(mut rx) = pending {
                return Box::pin(async move {
                    loop {
                        if let Some(res) = rx.borrow().clone() {
                            return res;
                        }
                        if rx.changed().await.is_err() {
                            return Ok(());
                        }
                    }
                });
            }
        }

        let existing = open_url.as_deref().and_then(|url| {
            self.inner
                .mutable
                .lock()
                .unwrap()
                .state
                .browser
                .as_ref()
                .and_then(|b| b.tabs.iter().find(|t| t.url == url).map(|t| t.id.clone()))
        });

        if existing.is_some() && focus_flag == Some(false) {
            return Box::pin(async { Ok(()) });
        }

        let action = match existing.clone() {
            Some(tab_id) => Action::TabsFocus { tab_id },
            None => command,
        };

        let inner = Arc::clone(&self.inner);
        let track_url = if existing.is_none() { open_url } else { None };

        if let Some(url) = track_url {
            let (tx, rx) = watch::channel(None);
            self.inner
                .mutable
                .lock()
                .unwrap()
                .opening_urls
                .insert(url.clone(), rx);
            let reg_for_req = registration.clone();
            return Box::pin(async move {
                let result = reg_for_req.command(action).await;
                if let Err(ref cause) = result
                    && unavailable(cause)
                {
                    inner.suspend(&reg_for_req);
                }
                inner.mutable.lock().unwrap().opening_urls.remove(&url);
                let _ = tx.send(Some(result.clone()));
                result
            });
        }

        let reg_for_req = registration;
        Box::pin(async move {
            let result = reg_for_req.command(action).await;
            if let Err(ref cause) = result
                && unavailable(cause)
            {
                inner.suspend(&reg_for_req);
            }
            result
        })
    }

    pub fn inspect(&self, tab_id: TabID, enabled: bool) {
        if let Some(reg) = self.inner.mutable.lock().unwrap().state.registration.clone() {
            reg.inspect(tab_id, enabled);
        }
    }

    pub fn highlight(&self, tab_id: TabID, r#ref: Option<BrowserRef>) {
        if let Some(reg) = self.inner.mutable.lock().unwrap().state.registration.clone() {
            reg.highlight(tab_id, r#ref);
        }
    }

    pub fn zoom(&self, tab_id: TabID, zoom: Zoom) {
        if let Some(reg) = self.inner.mutable.lock().unwrap().state.registration.clone() {
            reg.zoom(tab_id, zoom);
        }
    }

    /// The page's site data; `None` while no registration can answer.
    pub fn site(&self, tab_id: TabID) -> Option<BoxFuture<Result<SiteInfo, ConnectionError>>> {
        self.inner
            .mutable
            .lock()
            .unwrap()
            .state
            .registration
            .clone()
            .map(|reg| reg.site(tab_id))
    }

    pub fn clear_site(&self, tab_id: TabID) -> Option<BoxFuture<Result<(), ConnectionError>>> {
        self.inner
            .mutable
            .lock()
            .unwrap()
            .state
            .registration
            .clone()
            .map(|reg| reg.clear_site(tab_id))
    }

    pub async fn profile(&self, persistent: bool) -> Result<(), ConnectionError> {
        let registration = {
            let mut m = self.inner.mutable.lock().unwrap();
            let Some(reg) = m.state.registration.clone() else {
                return Ok(());
            };
            if m.changing_profile
                || m.state.persistent.is_none()
                || m.state.persistent == Some(persistent)
            {
                return Ok(());
            }
            m.changing_profile = true;
            reg
        };

        let result = registration.profile(persistent).await;

        let should_reconnect = {
            let mut m = self.inner.mutable.lock().unwrap();
            m.changing_profile = false;
            if !m.disposed && m.state.registration.as_ref() == Some(&registration) {
                m.state.registration = None;
                m.state.embeds.clear();
                true
            } else {
                false
            }
        };
        if should_reconnect {
            registration.close();
            self.inner.register();
        }
        result
    }

    pub fn dispose(&self) {
        let reg = {
            let mut m = self.inner.mutable.lock().unwrap();
            m.disposed = true;
            m.opening_urls.clear();
            if let Some(cancel) = m.retry.take() {
                cancel();
            }
            m.state.registration.take()
        };
        if let Some(registration) = reg {
            registration.close();
        }
    }
}

pub fn create_connection(input: ConnectionInput) -> Connection {
    Connection {
        inner: Arc::new(ConnectionInner {
            client: input.client,
            listen: input.listen,
            target: input.target,
            change: input.change,
            strip: input.strip,
            focus: input.focus,
            preview: input.preview,
            inspect: input.inspect,
            page: input.page,
            address: input.address,
            scheduler: input
                .scheduler
                .unwrap_or_else(|| Arc::new(TokioTimerScheduler)),
            mutable: Mutex::new(MutableState {
                state: ConnectionState::default(),
                disposed: false,
                blocked: false,
                attempts: 0,
                retry: None,
                lost: false,
                known: None,
                pruning: false,
                changing_profile: false,
                opening_urls: HashMap::new(),
            }),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin_browser::rpc::Tab;

    struct FakeTimerEntry {
        id: u64,
        fire_at: u64,
        callback: Option<TimerCallback>,
    }

    struct ArcFakeTimers {
        now: Mutex<u64>,
        next_id: AtomicU64,
        entries: Arc<Mutex<Vec<FakeTimerEntry>>>,
    }

    impl ArcFakeTimers {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                now: Mutex::new(0),
                next_id: AtomicU64::new(1),
                entries: Arc::new(Mutex::new(Vec::new())),
            })
        }

        fn advance(&self, ms: u64) {
            let target = {
                let mut now = self.now.lock().unwrap();
                *now += ms;
                *now
            };
            loop {
                let next_cb = {
                    let mut entries = self.entries.lock().unwrap();
                    let pos = entries
                        .iter()
                        .enumerate()
                        .filter(|(_, e)| e.fire_at <= target)
                        .min_by_key(|(_, e)| e.fire_at)
                        .map(|(i, _)| i);
                    pos.and_then(|i| entries.remove(i).callback)
                };
                match next_cb {
                    Some(cb) => cb(),
                    None => break,
                }
            }
        }
    }

    impl TimerScheduler for ArcFakeTimers {
        fn schedule(&self, delay_ms: u64, callback: TimerCallback) -> CancelTimerFn {
            let id = self.next_id.fetch_add(1, Ordering::SeqCst);
            let fire_at = *self.now.lock().unwrap() + delay_ms;
            self.entries.lock().unwrap().push(FakeTimerEntry {
                id,
                fire_at,
                callback: Some(callback),
            });
            let entries = Arc::clone(&self.entries);
            Box::new(move || {
                entries.lock().unwrap().retain(|e| e.id != id);
            })
        }
    }

    #[derive(Clone, Debug)]
    struct RegisterCall {
        input: RegisterInput,
        commands: Vec<Action>,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct ProfileCall {
        binding: String,
        persistent: bool,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct HighlightCall {
        binding: String,
        tab_id: TabID,
        r#ref: Option<BrowserRef>,
    }

    struct IpcStub {
        available: bool,
        reject: Option<ConnectionError>,
    }

    struct StripOwner {
        located: bool,
        held: Option<MirrorFn>,
    }

    struct MockClient {
        ipc: Arc<Mutex<IpcStub>>,
        calls: Arc<Mutex<Vec<RegisterCall>>>,
        closed: Arc<Mutex<Vec<String>>>,
        profiles: Arc<Mutex<Vec<ProfileCall>>>,
        highlights: Arc<Mutex<Vec<HighlightCall>>>,
    }

    impl BrowserPaneClient for MockClient {
        fn register(&self, input: RegisterInput) -> BoxFuture<Result<(), ConnectionError>> {
            self.calls.lock().unwrap().push(RegisterCall {
                input,
                commands: Vec::new(),
            });
            let reject = self.ipc.lock().unwrap().reject.clone();
            Box::pin(async move {
                match reject {
                    Some(err) => Err(err),
                    None => Ok(()),
                }
            })
        }

        fn load(&self, _binding: String, _tab_id: TabID) -> BoxFuture<Result<(), ConnectionError>> {
            Box::pin(async { Ok(()) })
        }

        fn command(
            &self,
            binding: String,
            command: Action,
        ) -> BoxFuture<Result<(), ConnectionError>> {
            let calls = Arc::clone(&self.calls);
            Box::pin(async move {
                if let Some(call) = calls
                    .lock()
                    .unwrap()
                    .iter_mut()
                    .find(|c| c.input.binding == binding)
                {
                    call.commands.push(command);
                }
                Ok(())
            })
        }

        fn inspect(
            &self,
            _binding: String,
            _tab_id: TabID,
            _enabled: bool,
        ) -> BoxFuture<Result<(), ConnectionError>> {
            Box::pin(async { Ok(()) })
        }

        fn highlight(
            &self,
            binding: String,
            tab_id: TabID,
            r#ref: Option<BrowserRef>,
        ) -> BoxFuture<Result<(), ConnectionError>> {
            let highlights = Arc::clone(&self.highlights);
            Box::pin(async move {
                highlights.lock().unwrap().push(HighlightCall {
                    binding,
                    tab_id,
                    r#ref,
                });
                Ok(())
            })
        }

        fn zoom(
            &self,
            _binding: String,
            _tab_id: TabID,
            _zoom: Zoom,
        ) -> BoxFuture<Result<(), ConnectionError>> {
            Box::pin(async { Ok(()) })
        }

        fn site(
            &self,
            _binding: String,
            _tab_id: TabID,
        ) -> BoxFuture<Result<SiteInfo, ConnectionError>> {
            Box::pin(async { Ok(SiteInfo { cookies: 0 }) })
        }

        fn clear_site(
            &self,
            _binding: String,
            _tab_id: TabID,
        ) -> BoxFuture<Result<(), ConnectionError>> {
            Box::pin(async { Ok(()) })
        }

        fn profile(
            &self,
            binding: String,
            persistent: bool,
        ) -> BoxFuture<Result<(), ConnectionError>> {
            let profiles = Arc::clone(&self.profiles);
            Box::pin(async move {
                profiles
                    .lock()
                    .unwrap()
                    .push(ProfileCall { binding, persistent });
                Ok(())
            })
        }

        fn close(&self, binding: String) -> BoxFuture<Result<(), ConnectionError>> {
            let closed = Arc::clone(&self.closed);
            Box::pin(async move {
                closed.lock().unwrap().push(binding);
                Ok(())
            })
        }
    }

    struct Fixture {
        tab_id: TabID,
        browser: BrowserState,
        connection: Connection,
        calls: Arc<Mutex<Vec<RegisterCall>>>,
        states: Arc<Mutex<Vec<ConnectionState>>>,
        target: Arc<Mutex<ConnectionTarget>>,
        ipc: Arc<Mutex<IpcStub>>,
        owner: Arc<Mutex<StripOwner>>,
        routed_preview: Arc<Mutex<Vec<String>>>,
        routed_focus: Arc<Mutex<Vec<TabID>>>,
        routed_inspect: Arc<Mutex<Vec<InspectEvent>>>,
        highlights: Arc<Mutex<Vec<HighlightCall>>>,
        closed: Arc<Mutex<Vec<String>>>,
        profiles: Arc<Mutex<Vec<ProfileCall>>>,
        listeners: Arc<Mutex<HashMap<String, PaneEventListener>>>,
        strip: Arc<Mutex<Vec<String>>>,
        timers: Arc<ArcFakeTimers>,
    }

    impl Fixture {
        fn new(initial_strip: Vec<String>, tab_id: TabID) -> Self {
            let browser = BrowserState {
                tabs: vec![Tab {
                    id: tab_id.clone(),
                    url: "http://localhost:4173/".to_string(),
                    title: "Preview".to_string(),
                    loading: false,
                    load_error: None,
                    can_go_back: true,
                    can_go_forward: false,
                    generation: 3,
                }],
                focused_tab_id: Some(tab_id.clone()),
            };

            let states = Arc::new(Mutex::new(Vec::<ConnectionState>::new()));
            let listeners = Arc::new(Mutex::new(HashMap::<String, PaneEventListener>::new()));
            let calls = Arc::new(Mutex::new(Vec::<RegisterCall>::new()));
            let closed = Arc::new(Mutex::new(Vec::<String>::new()));
            let profiles = Arc::new(Mutex::new(Vec::<ProfileCall>::new()));
            let highlights = Arc::new(Mutex::new(Vec::<HighlightCall>::new()));
            let routed_preview = Arc::new(Mutex::new(Vec::<String>::new()));
            let routed_focus = Arc::new(Mutex::new(Vec::<TabID>::new()));
            let routed_inspect = Arc::new(Mutex::new(Vec::<InspectEvent>::new()));
            let strip = Arc::new(Mutex::new(initial_strip));
            let target = Arc::new(Mutex::new(ConnectionTarget {
                server: "browser-test".to_string(),
                session: "ses_browser".to_string(),
            }));
            let ipc = Arc::new(Mutex::new(IpcStub {
                available: true,
                reject: None,
            }));
            let owner = Arc::new(Mutex::new(StripOwner {
                located: true,
                held: None,
            }));
            let timers = ArcFakeTimers::new();

            let client: Arc<dyn BrowserPaneClient> = Arc::new(MockClient {
                ipc: Arc::clone(&ipc),
                calls: Arc::clone(&calls),
                closed: Arc::clone(&closed),
                profiles: Arc::clone(&profiles),
                highlights: Arc::clone(&highlights),
            });

            let ipc_for_client = Arc::clone(&ipc);
            let client_ref = Arc::clone(&client);
            let listeners_ref = Arc::clone(&listeners);
            let target_ref = Arc::clone(&target);
            let states_ref = Arc::clone(&states);
            let owner_ref = Arc::clone(&owner);
            let strip_stored = Arc::clone(&strip);
            let strip_open = Arc::clone(&strip);
            let strip_close = Arc::clone(&strip);
            let focus_ref = Arc::clone(&routed_focus);
            let preview_ref = Arc::clone(&routed_preview);
            let inspect_ref = Arc::clone(&routed_inspect);

            let connection = create_connection(ConnectionInput {
                client: Arc::new(move || {
                    if ipc_for_client.lock().unwrap().available {
                        Some(Arc::clone(&client_ref))
                    } else {
                        None
                    }
                }),
                listen: Arc::new(move |binding, listener| {
                    listeners_ref
                        .lock()
                        .unwrap()
                        .insert(binding.clone(), listener);
                    let map = Arc::clone(&listeners_ref);
                    Box::new(move || {
                        map.lock().unwrap().remove(&binding);
                    })
                }),
                target: Arc::new(move || target_ref.lock().unwrap().clone()),
                change: Arc::new(move |state, mirror, _native| {
                    states_ref.lock().unwrap().push(state);
                    let located = owner_ref.lock().unwrap().located;
                    if located {
                        mirror();
                    } else {
                        owner_ref.lock().unwrap().held = Some(mirror);
                    }
                }),
                strip: StripCallbacks {
                    stored: Arc::new(move || strip_stored.lock().unwrap().clone()),
                    open: Arc::new(move |id| {
                        let mut s = strip_open.lock().unwrap();
                        let id_str = id.as_str().to_string();
                        if !s.contains(&id_str) {
                            s.push(id_str);
                        }
                    }),
                    close: Arc::new(move |id| {
                        let mut s = strip_close.lock().unwrap();
                        if let Some(pos) = s.iter().position(|x| x == &id) {
                            s.remove(pos);
                        }
                    }),
                },
                focus: Arc::new(move |id| focus_ref.lock().unwrap().push(id)),
                preview: Arc::new(move |path| preview_ref.lock().unwrap().push(path)),
                inspect: Arc::new(move |ev| inspect_ref.lock().unwrap().push(ev)),
                page: Arc::new(|_| {}),
                address: Arc::new(|_| {}),
                scheduler: Some(Arc::clone(&timers) as Arc<dyn TimerScheduler>),
            });

            let app = Self {
                tab_id,
                browser: browser.clone(),
                connection,
                calls,
                states,
                target,
                ipc,
                owner,
                routed_preview,
                routed_focus,
                routed_inspect,
                highlights,
                closed,
                profiles,
                listeners,
                strip,
                timers,
            };

            app.connection.wake();
            app.emit(
                0,
                PaneEvent::State {
                    state: Some(browser),
                    error: None,
                },
            );
            app
        }

        fn emit(&self, index: usize, event: PaneEvent) {
            let binding = self.calls.lock().unwrap()[index].input.binding.clone();
            let listener = self.listeners.lock().unwrap().get(&binding).cloned();
            if let Some(listener) = listener {
                listener(event);
            }
        }

        fn last_state(&self) -> ConnectionState {
            self.states.lock().unwrap().last().unwrap().clone()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            self.connection.dispose();
        }
    }

    fn sample_tab_id() -> TabID {
        TabID::make(format!("tab_{}", uuid()))
    }

    fn sample_element() -> InspectElement {
        InspectElement {
            r#ref: BrowserRef::make("e4"),
            selector: "#save".to_string(),
            label: "button#save".to_string(),
            role: None,
            name: None,
            text: None,
            rect: ElementRect {
                x: 1.0,
                y: 2.0,
                width: 3.0,
                height: 4.0,
            },
        }
    }

    async fn flush_tasks() {
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test]
    async fn changing_the_browser_profile_reconnects_with_the_same_tabs_and_ignores_the_old_binding()
     {
        let app = Fixture::new(vec![], sample_tab_id());

        app.emit(0, PaneEvent::Profile { persistent: false });
        assert_eq!(app.last_state().persistent, Some(false));

        app.connection.profile(true).await.unwrap();
        let binding0 = app.calls.lock().unwrap()[0].input.binding.clone();
        assert_eq!(
            *app.profiles.lock().unwrap(),
            vec![ProfileCall {
                binding: binding0,
                persistent: true,
            }]
        );
        assert_eq!(app.calls.lock().unwrap().len(), 2);
        assert_eq!(app.calls.lock().unwrap()[1].input.restore, Some(app.browser.clone()));
        assert_eq!(*app.strip.lock().unwrap(), vec![app.tab_id.as_str().to_string()]);

        app.emit(0, PaneEvent::Profile { persistent: false });
        assert_eq!(app.last_state().persistent, None);

        app.emit(1, PaneEvent::Profile { persistent: true });
        assert_eq!(app.last_state().persistent, Some(true));
        assert!(app.calls.lock().unwrap()[1].commands.is_empty());
    }

    #[tokio::test]
    async fn routed_events_reach_the_session_without_touching_connection_state() {
        let tab_id = sample_tab_id();
        let element = sample_element();

        // preview
        {
            let app = Fixture::new(vec![], tab_id.clone());
            let before = app.states.lock().unwrap().len();
            app.emit(
                0,
                PaneEvent::Preview {
                    path: "docs/report.pdf".to_string(),
                },
            );
            assert_eq!(
                *app.routed_preview.lock().unwrap(),
                vec!["docs/report.pdf".to_string()]
            );
            assert_eq!(app.states.lock().unwrap().len(), before);
        }

        // focus
        {
            let app = Fixture::new(vec![], tab_id.clone());
            let before = app.states.lock().unwrap().len();
            app.emit(
                0,
                PaneEvent::Focus {
                    tab_id: tab_id.clone(),
                },
            );
            assert_eq!(*app.routed_focus.lock().unwrap(), vec![tab_id.clone()]);
            assert_eq!(app.states.lock().unwrap().len(), before);
        }

        // inspect
        {
            let app = Fixture::new(vec![], tab_id.clone());
            let before = app.states.lock().unwrap().len();
            let ev = InspectEvent {
                tab_id: tab_id.clone(),
                active: false,
                element: Some(element),
            };
            app.emit(0, PaneEvent::Inspect(ev.clone()));
            assert_eq!(*app.routed_inspect.lock().unwrap(), vec![ev]);
            assert_eq!(app.states.lock().unwrap().len(), before);
        }
    }

    #[tokio::test]
    async fn highlights_of_picked_elements_reach_the_page() {
        let tab_id = sample_tab_id();
        let element = sample_element();
        let app = Fixture::new(vec![], tab_id.clone());

        app.connection
            .highlight(tab_id.clone(), Some(element.r#ref.clone()));
        app.connection.highlight(tab_id.clone(), None);
        flush_tasks().await;

        let binding = app.calls.lock().unwrap()[0].input.binding.clone();
        assert_eq!(
            *app.highlights.lock().unwrap(),
            vec![
                HighlightCall {
                    binding: binding.clone(),
                    tab_id: tab_id.clone(),
                    r#ref: Some(element.r#ref),
                },
                HighlightCall {
                    binding,
                    tab_id,
                    r#ref: None,
                },
            ]
        );
    }

    #[tokio::test]
    async fn opening_an_already_loaded_url_reuses_that_sessions_tab_and_explicit_blank_tabs_stay_separate()
     {
        let tab_id = sample_tab_id();
        let app = Fixture::new(vec![], tab_id.clone());

        app.connection
            .command(Action::TabsOpen {
                url: Some("http://localhost:4173/".to_string()),
                focus: None,
            })
            .await
            .unwrap();
        app.connection
            .command(Action::TabsOpen {
                url: Some("http://localhost:4173".to_string()),
                focus: None,
            })
            .await
            .unwrap();
        app.connection
            .command(Action::TabsOpen {
                url: Some("http://localhost:4173/".to_string()),
                focus: Some(false),
            })
            .await
            .unwrap();
        tokio::try_join!(
            app.connection.command(Action::TabsOpen {
                url: Some("https://docs.example/".to_string()),
                focus: None,
            }),
            app.connection.command(Action::TabsOpen {
                url: Some("https://docs.example/".to_string()),
                focus: None,
            }),
        )
        .unwrap();
        app.connection
            .command(Action::TabsOpen {
                url: None,
                focus: None,
            })
            .await
            .unwrap();

        assert_eq!(
            app.calls.lock().unwrap()[0].commands,
            vec![
                Action::TabsFocus {
                    tab_id: tab_id.clone(),
                },
                Action::TabsFocus { tab_id },
                Action::TabsOpen {
                    url: Some("https://docs.example/".to_string()),
                    focus: None,
                },
                Action::TabsOpen {
                    url: None,
                    focus: None,
                },
            ]
        );
    }

    #[tokio::test]
    async fn suspension_retains_tabs_and_reconnects_once_on_demand_using_the_current_target() {
        let app = Fixture::new(vec![], sample_tab_id());

        let binding0 = app.calls.lock().unwrap()[0].input.binding.clone();
        let stale = app.listeners.lock().unwrap().get(&binding0).unwrap().clone();
        app.emit(
            0,
            PaneEvent::State {
                state: Some(app.browser.clone()),
                error: Some("browser.pane.suspended".to_string()),
            },
        );
        assert!(!app.listeners.lock().unwrap().contains_key(&binding0));
        let last = app.last_state();
        assert!(last.registration.is_none());
        assert_eq!(last.browser, Some(app.browser.clone()));
        assert!(last.suspended);

        // A suspended attachment must not schedule the transport retry.
        app.timers.advance(30_000);
        assert_eq!(app.calls.lock().unwrap().len(), 1);

        app.target.lock().unwrap().server = "browser-moved".to_string();
        app.connection.wake();
        app.connection.wake();
        assert_eq!(app.calls.lock().unwrap().len(), 2);
        {
            let calls = app.calls.lock().unwrap();
            assert!(!calls[1].input.binding.is_empty());
            assert_eq!(calls[1].input.server, "browser-moved");
            assert_eq!(calls[1].input.session, "ses_browser");
            assert_eq!(calls[1].input.restore, Some(app.browser.clone()));
        }
        assert!(!app.last_state().suspended);

        // A late event from the suspended binding must not close the new one.
        stale(PaneEvent::State {
            state: None,
            error: Some("browser.pane.registration.closed".to_string()),
        });
        assert!(app.last_state().registration.is_some());
    }

    #[tokio::test]
    async fn a_registration_lost_with_the_panes_ipc_registers_again_with_its_tabs_once_the_ipc_is_back()
     {
        let tab_id = sample_tab_id();
        let app = Fixture::new(vec![], tab_id.clone());

        app.emit(
            0,
            PaneEvent::Embed {
                tab_id: tab_id.clone(),
                embed: "embed-1".to_string(),
            },
        );
        assert_eq!(
            app.last_state().embeds,
            BTreeMap::from([(tab_id.as_str().to_string(), "embed-1".to_string())])
        );

        app.ipc.lock().unwrap().available = false;
        app.connection.refresh();
        let binding0 = app.calls.lock().unwrap()[0].input.binding.clone();
        assert!(!app.listeners.lock().unwrap().contains_key(&binding0));
        let last = app.last_state();
        assert!(last.registration.is_none());
        assert!(last.embeds.is_empty());
        assert_eq!(last.browser, Some(app.browser.clone()));
        assert!(last.suspended);

        app.ipc.lock().unwrap().available = true;
        app.connection.refresh();
        app.connection.refresh();
        assert_eq!(app.calls.lock().unwrap().len(), 2);
        {
            let calls = app.calls.lock().unwrap();
            assert!(!calls[1].input.binding.is_empty());
            assert_eq!(calls[1].input.server, "browser-test");
            assert_eq!(calls[1].input.session, "ses_browser");
            assert_eq!(calls[1].input.restore, Some(app.browser.clone()));
        }
    }

    #[tokio::test]
    async fn only_a_native_inventory_the_first_one_included_closes_stored_tabs_the_desktop_lacks() {
        let tab_id = sample_tab_id();
        let stale = format!("tab_{}", uuid());
        let app = Fixture::new(vec![tab_id.as_str().to_string(), stale.clone()], tab_id.clone());

        assert_eq!(*app.strip.lock().unwrap(), vec![tab_id.as_str().to_string()]);
        // Suspended, restoring, and unavailable states keep a stored tab until the desktop answers.
        app.strip.lock().unwrap().push(stale.clone());
        app.emit(
            0,
            PaneEvent::State {
                state: Some(app.browser.clone()),
                error: Some("browser.pane.suspended".to_string()),
            },
        );
        app.connection.wake();
        app.ipc.lock().unwrap().available = false;
        app.connection.refresh();
        assert_eq!(
            *app.strip.lock().unwrap(),
            vec![tab_id.as_str().to_string(), stale]
        );

        app.ipc.lock().unwrap().available = true;
        app.connection.refresh();
        app.emit(
            2,
            PaneEvent::State {
                state: Some(app.browser.clone()),
                error: None,
            },
        );
        assert_eq!(*app.strip.lock().unwrap(), vec![tab_id.as_str().to_string()]);
    }

    #[tokio::test]
    async fn a_mirror_held_while_the_strip_cannot_be_written_still_adds_new_tabs_and_prunes_once_it_lands()
     {
        let tab_id = sample_tab_id();
        let added = sample_tab_id();
        let stale = format!("tab_{}", uuid());
        let app = Fixture::new(vec![], tab_id.clone());

        app.owner.lock().unwrap().located = false;
        app.strip.lock().unwrap().push(stale.clone());
        let mut expanded = app.browser.clone();
        let mut second = expanded.tabs[0].clone();
        second.id = added.clone();
        expanded.tabs.push(second);
        app.emit(
            0,
            PaneEvent::State {
                state: Some(expanded),
                error: None,
            },
        );
        // A later report replaces the held mirror before the strip can be written.
        app.emit(
            0,
            PaneEvent::Embed {
                tab_id: added.clone(),
                embed: "embed-2".to_string(),
            },
        );
        assert_eq!(
            *app.strip.lock().unwrap(),
            vec![tab_id.as_str().to_string(), stale]
        );

        app.owner.lock().unwrap().located = true;
        let held = app.owner.lock().unwrap().held.take();
        if let Some(mirror) = held {
            mirror();
        }
        assert_eq!(
            *app.strip.lock().unwrap(),
            vec![tab_id.as_str().to_string(), added.as_str().to_string()]
        );
    }

    #[tokio::test]
    async fn a_rejected_registration_clears_itself_and_retries_with_its_tabs_after_the_backoff() {
        let tab_id = sample_tab_id();
        let app = Fixture::new(vec![], tab_id.clone());

        app.emit(
            0,
            PaneEvent::State {
                state: Some(app.browser.clone()),
                error: Some("browser.pane.suspended".to_string()),
            },
        );
        app.ipc.lock().unwrap().reject = Some(ConnectionError::new("browser.pane.registration.invalid"));

        let err = app
            .connection
            .command(Action::Reload { tab_id })
            .await
            .unwrap_err();
        assert!(err.message.contains("browser.pane.registration.invalid"));

        let binding1 = app.calls.lock().unwrap()[1].input.binding.clone();
        assert!(!app.listeners.lock().unwrap().contains_key(&binding1));
        let last = app.last_state();
        assert!(last.registration.is_none());
        assert!(last.embeds.is_empty());
        assert_eq!(last.browser, Some(app.browser.clone()));
        assert!(!last.suspended);

        app.ipc.lock().unwrap().reject = None;
        app.timers.advance(999);
        assert_eq!(app.calls.lock().unwrap().len(), 2);
        app.timers.advance(1);
        assert_eq!(app.calls.lock().unwrap().len(), 3);
        {
            let calls = app.calls.lock().unwrap();
            assert!(!calls[2].input.binding.is_empty());
            assert_eq!(calls[2].input.server, "browser-test");
            assert_eq!(calls[2].input.session, "ses_browser");
            assert_eq!(calls[2].input.restore, Some(app.browser.clone()));
        }

        // Let the new registration settle: a replayed command would reach it now.
        flush_tasks().await;
        let all_cmds: Vec<Vec<Action>> = app
            .calls
            .lock()
            .unwrap()
            .iter()
            .map(|c| c.commands.clone())
            .collect();
        assert_eq!(all_cmds, vec![vec![], vec![], vec![]]);
    }

    #[tokio::test]
    async fn a_command_wakes_its_attachment_once_and_is_not_replayed() {
        let tab_id = sample_tab_id();
        let app = Fixture::new(vec![], tab_id.clone());

        app.emit(
            0,
            PaneEvent::State {
                state: Some(app.browser.clone()),
                error: Some("browser.pane.suspended".to_string()),
            },
        );
        app.connection
            .command(Action::Reload {
                tab_id: tab_id.clone(),
            })
            .await
            .unwrap();
        assert_eq!(app.calls.lock().unwrap().len(), 2);
        assert_eq!(
            app.calls.lock().unwrap()[1].commands,
            vec![Action::Reload { tab_id }]
        );

        app.connection.dispose();
        app.connection.wake();
        flush_tasks().await;

        let expected_closed = {
            let calls = app.calls.lock().unwrap();
            vec![
                calls[0].input.binding.clone(),
                calls[1].input.binding.clone(),
            ]
        };
        assert_eq!(*app.closed.lock().unwrap(), expected_closed);
        assert_eq!(app.calls.lock().unwrap().len(), 2);
    }

    // Main rejects the register of a binding it closes, and that reply can overtake the closed-state event.
    #[tokio::test]
    async fn terminal_errors_block_automatic_ownership_recovery() {
        for (error, rejected) in [
            ("browser.pane.replaced", false),
            ("browser.pane.unsupported", false),
            ("browser.pane.replaced", true),
            ("browser.pane.unsupported", true),
        ] {
            let app = Fixture::new(vec![], sample_tab_id());

            if rejected {
                app.emit(
                    0,
                    PaneEvent::State {
                        state: Some(app.browser.clone()),
                        error: Some("browser.pane.suspended".to_string()),
                    },
                );
                app.ipc.lock().unwrap().reject =
                    Some(ConnectionError::new("browser.pane.registration.closed"));
                app.connection.wake();
                flush_tasks().await;
            }

            let last_idx = app.calls.lock().unwrap().len() - 1;
            app.emit(
                last_idx,
                PaneEvent::State {
                    state: None,
                    error: Some(error.to_string()),
                },
            );
            app.timers.advance(30_000);
            app.connection.wake();
            assert_eq!(
                app.calls.lock().unwrap().len(),
                if rejected { 2 } else { 1 },
                "error={error}, rejected={rejected}"
            );
            assert_eq!(app.last_state().error.as_deref(), Some(error));
        }
    }
}
