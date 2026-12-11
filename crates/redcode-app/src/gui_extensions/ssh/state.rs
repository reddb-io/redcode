//! 1:1 port of `packages/gui-extensions/src/ssh/state.ts`.

use super::contract::{
    SshConfig, SshHttp, SshIdInput, SshItem, SshRespondInput, SshStage, SshStart,
};
use super::name::is_ssh_connecting;
use crate::gui_extensions::sdk::reactive::{KeyedHandle, KeyedOptions, KeyedSource, create_keyed};
use crate::gui_extensions::sdk::{AbortSignal, IpcCallOptions, IpcClient};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::task::AbortHandle;

/// Default retry delay used by [`SshController::resolve`], matching `Schedule.spaced(3000)`.
pub const SSH_RESOLVE_RETRY_DELAY_MS: u64 = 3000;

pub type SshFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type SshItemsAccessor = Arc<dyn Fn() -> Vec<SshItem> + Send + Sync>;
pub type SshApiAccessor = Arc<dyn Fn() -> Option<Arc<dyn SshApi>> + Send + Sync>;
pub type SshRefreshFn = Arc<dyn Fn(u64) -> SshFuture<Result<(), String>> + Send + Sync>;
pub type SshErrorFn = Arc<dyn Fn() + Send + Sync>;
pub type SshOnConnectedFn = Arc<dyn Fn(bool) + Send + Sync>;

/// Typed IPC surface required by [`create_ssh_controller`] (`IpcClient<(typeof Ssh)["spec"]>`).
pub trait SshApi: Send + Sync {
    fn start(&self, input: SshStart) -> SshFuture<Result<u64, String>>;
    fn respond(&self, input: SshRespondInput) -> SshFuture<Result<(), String>>;
    fn cancel(&self, input: SshIdInput) -> SshFuture<Result<(), String>>;
    fn forget(&self, input: SshIdInput) -> SshFuture<Result<(), String>>;
    fn resolve(
        &self,
        input: SshIdInput,
        signal: Option<AbortSignal>,
    ) -> SshFuture<Result<Option<SshHttp>, String>>;
}

impl SshApi for IpcClient {
    fn start(&self, input: SshStart) -> SshFuture<Result<u64, String>> {
        let client = self.clone();
        Box::pin(async move {
            let payload = serde_json::to_value(input).map_err(|e| e.to_string())?;
            let reply = client
                .call("start", Some(payload), None)
                .await?
                .ok_or_else(|| "missing revision from ssh.start".to_owned())?;
            serde_json::from_value::<u64>(reply).map_err(|e| e.to_string())
        })
    }

    fn respond(&self, input: SshRespondInput) -> SshFuture<Result<(), String>> {
        let client = self.clone();
        Box::pin(async move {
            let payload = serde_json::to_value(input).map_err(|e| e.to_string())?;
            client.call("respond", Some(payload), None).await?;
            Ok(())
        })
    }

    fn cancel(&self, input: SshIdInput) -> SshFuture<Result<(), String>> {
        let client = self.clone();
        Box::pin(async move {
            let payload = serde_json::to_value(input).map_err(|e| e.to_string())?;
            client.call("cancel", Some(payload), None).await?;
            Ok(())
        })
    }

    fn forget(&self, input: SshIdInput) -> SshFuture<Result<(), String>> {
        let client = self.clone();
        Box::pin(async move {
            let payload = serde_json::to_value(input).map_err(|e| e.to_string())?;
            client.call("forget", Some(payload), None).await?;
            Ok(())
        })
    }

    fn resolve(
        &self,
        input: SshIdInput,
        signal: Option<AbortSignal>,
    ) -> SshFuture<Result<Option<SshHttp>, String>> {
        let client = self.clone();
        Box::pin(async move {
            let payload = serde_json::to_value(input).map_err(|e| e.to_string())?;
            let reply = client
                .call("resolve", Some(payload), Some(IpcCallOptions { signal }))
                .await?;
            match reply {
                None | Some(serde_json::Value::Null) => Ok(None),
                Some(val) => serde_json::from_value::<SshHttp>(val)
                    .map(Some)
                    .map_err(|e| e.to_string()),
            }
        })
    }
}

/// Options accepted by [`SshController::connect`].
#[derive(Clone, Default)]
pub struct SshConnectOptions {
    pub dialog: Option<bool>,
    pub replace: Option<bool>,
    pub on_connected: Option<SshOnConnectedFn>,
}

/// Dependencies for [`create_ssh_controller`].
pub struct SshControllerInput {
    pub items: SshItemsAccessor,
    /// `None` while the main side is loading or gone.
    pub api: SshApiAccessor,
    /// Resolves once this window's state includes `revision`.
    pub refresh: SshRefreshFn,
    pub error: SshErrorFn,
    /// Optional retry interval for [`SshController::resolve`] (defaults to [`SSH_RESOLVE_RETRY_DELAY_MS`]).
    pub resolve_retry_delay: Option<Duration>,
}

#[derive(Clone, Default)]
struct AttemptState {
    active: bool,
    submitting: bool,
    prompted: bool,
    answered: Option<String>,
    error: bool,
    on_connected: Option<SshOnConnectedFn>,
}

struct RunningTask {
    task_id: u64,
    cancelled: Arc<AtomicBool>,
    abort: Option<AbortHandle>,
}

struct ControllerInner {
    items: SshItemsAccessor,
    api: SshApiAccessor,
    refresh: SshRefreshFn,
    error: SshErrorFn,
    resolve_retry_delay: Duration,
    attempts: Mutex<HashMap<String, AttemptState>>,
    tasks: Mutex<HashMap<String, RunningTask>>,
    next_task_id: AtomicU64,
    keyed: Mutex<Option<KeyedHandle>>,
}

impl ControllerInner {
    fn item(&self, id: &str) -> Option<SshItem> {
        (self.items)()
            .into_iter()
            .find(|item| item.config.id == id)
    }

    fn settle(&self, id: &str) {
        let on_connected = {
            let mut attempts = self.attempts.lock().unwrap();
            let Some(attempt) = attempts.get_mut(id) else {
                return;
            };
            if !attempt.active {
                return;
            }
            attempt.active = false;
            attempt.on_connected.take()
        };

        let ready = self
            .item(id)
            .is_some_and(|item| item.stage == SshStage::Ready);
        if let Some(cb) = on_connected {
            cb(ready);
        }
    }

    fn sync_keyed(&self) {
        if let Some(handle) = self.keyed.lock().unwrap().clone() {
            handle.sync();
        }
    }

    fn run(self: &Arc<Self>, id: String, effect: SshFuture<Result<(), String>>) {
        let task_id = self.next_task_id.fetch_add(1, Ordering::SeqCst) + 1;
        let cancelled = Arc::new(AtomicBool::new(false));
        {
            let mut attempts = self.attempts.lock().unwrap();
            let entry = attempts.entry(id.clone()).or_default();
            entry.submitting = true;
            entry.error = false;
        }

        let inner = Arc::clone(self);
        let id_task = id.clone();
        let cancelled_task = Arc::clone(&cancelled);

        let abort = if let Ok(rt) = tokio::runtime::Handle::try_current() {
            let join = rt.spawn(async move {
                let result = effect.await;
                if cancelled_task.load(Ordering::SeqCst) {
                    return;
                }
                if result.is_err() {
                    let should_notify = {
                        let mut attempts = inner.attempts.lock().unwrap();
                        let entry = attempts.entry(id_task.clone()).or_default();
                        entry.error = true;
                        !entry.prompted
                    };
                    if should_notify {
                        (inner.error)();
                    }
                }
                {
                    let mut tasks = inner.tasks.lock().unwrap();
                    if tasks.get(&id_task).is_some_and(|t| t.task_id == task_id) {
                        tasks.remove(&id_task);
                    }
                }
                if !cancelled_task.load(Ordering::SeqCst) {
                    let mut attempts = inner.attempts.lock().unwrap();
                    if let Some(entry) = attempts.get_mut(&id_task) {
                        entry.submitting = false;
                    }
                }
                inner.sync_keyed();
            });
            Some(join.abort_handle())
        } else {
            None
        };

        self.tasks.lock().unwrap().insert(
            id,
            RunningTask {
                task_id,
                cancelled,
                abort,
            },
        );
    }

    // Without the main side nothing can connect or answer: the attempt fails at once, as one main rejects.
    fn unavailable(&self, id: &str, on_connected: Option<SshOnConnectedFn>) {
        {
            let mut attempts = self.attempts.lock().unwrap();
            let entry = attempts.entry(id.to_owned()).or_default();
            entry.active = false;
            entry.submitting = false;
            entry.error = true;
            entry.on_connected = None;
        }
        (self.error)();
        if let Some(cb) = on_connected {
            cb(false);
        }
    }
}

/// Dialog sub-API exposed by [`SshController::dialog`].
#[derive(Clone)]
pub struct SshDialogController {
    inner: Arc<ControllerInner>,
}

impl SshDialogController {
    /// Returns the first active, non-submitting, unprompted, error-free item needing a prompt or
    /// showing an incompatible stage (`dialog.next()`).
    pub fn next(&self) -> Option<SshItem> {
        let items = (self.inner.items)();
        let attempts = self.inner.attempts.lock().unwrap();
        items.into_iter().find(|item| {
            let Some(attempt) = attempts.get(&item.config.id) else {
                return false;
            };
            attempt.active
                && !attempt.submitting
                && !attempt.prompted
                && !attempt.error
                && (item.prompt.is_some() || item.stage == SshStage::Incompatible)
        })
    }

    /// Marks the attempt for `id` as having opened its interactive dialog (`dialog.opened(id)`).
    pub fn opened(&self, id: &str) {
        if let Some(attempt) = self.inner.attempts.lock().unwrap().get_mut(id) {
            attempt.prompted = true;
        }
    }
}

/// Headless SSH connection state controller (`SshController` / `createSshController`).
#[derive(Clone)]
pub struct SshController {
    inner: Arc<ControllerInner>,
    keyed: KeyedHandle,
}

impl SshController {
    pub fn item(&self, id: &str) -> Option<SshItem> {
        self.inner.item(id)
    }

    pub fn submitting(&self, id: &str) -> bool {
        self.inner
            .attempts
            .lock()
            .unwrap()
            .get(id)
            .is_some_and(|a| a.submitting)
    }

    pub fn error(&self, id: &str) -> bool {
        self.inner
            .attempts
            .lock()
            .unwrap()
            .get(id)
            .is_some_and(|a| a.error)
    }

    pub fn answered(&self, id: &str) -> bool {
        let Some(prompt) = self.item(id).and_then(|item| item.prompt) else {
            return false;
        };
        let attempts = self.inner.attempts.lock().unwrap();
        attempts
            .get(id)
            .is_some_and(|a| !a.error && a.answered.as_deref() == Some(prompt.id.as_str()))
    }

    pub fn pending(&self, id: &str) -> bool {
        if self.submitting(id) {
            return true;
        }
        let item = self.item(id);
        if item
            .as_ref()
            .and_then(|i| i.authenticating_elsewhere)
            .unwrap_or(false)
        {
            return true;
        }
        let stage = item.map_or(SshStage::Disconnected, |i| i.stage);
        is_ssh_connecting(stage)
    }

    pub fn dialog(&self) -> SshDialogController {
        SshDialogController {
            inner: Arc::clone(&self.inner),
        }
    }

    /// Re-evaluates settled attempts after external `items` updates.
    pub fn sync(&self) {
        self.keyed.sync();
    }

    /// `on_connected` runs once the attempt settles, with whether the server is ready.
    pub fn connect(&self, config: SshConfig, options: Option<SshConnectOptions>) {
        let options = options.unwrap_or_default();
        let Some(api) = (self.inner.api)() else {
            self.inner.unavailable(&config.id, options.on_connected);
            return;
        };

        if self
            .item(&config.id)
            .and_then(|i| i.authenticating_elsewhere)
            .unwrap_or(false)
        {
            return;
        }

        let replace = options.replace.unwrap_or(false);
        {
            let mut attempts = self.inner.attempts.lock().unwrap();
            if let Some(existing) = attempts.get(&config.id)
                && (existing.submitting || (existing.active && !existing.error && !replace))
            {
                return;
            }
            let prev_on_connected = attempts
                .get(&config.id)
                .and_then(|a| a.on_connected.clone());
            let on_connected = options
                .on_connected
                .or_else(|| if replace { prev_on_connected } else { None });
            attempts.insert(
                config.id.clone(),
                AttemptState {
                    active: true,
                    submitting: true,
                    prompted: options.dialog.unwrap_or(false),
                    answered: None,
                    error: false,
                    on_connected,
                },
            );
        }

        let start = SshStart {
            id: config.id.clone(),
            target: config.target,
            name: config.name,
            replace: options.replace,
            background: None,
        };
        let refresh = Arc::clone(&self.inner.refresh);
        self.inner.run(
            config.id,
            Box::pin(async move {
                let revision = api.start(start).await?;
                // Observe admission before treating an older disconnected snapshot as cancellation.
                refresh(revision).await
            }),
        );
    }

    pub fn respond(&self, id: &str, prompt: &str, value: &str) {
        let Some(api) = (self.inner.api)() else {
            self.inner.unavailable(id, None);
            return;
        };

        let current_prompt_id = self.item(id).and_then(|i| i.prompt.map(|p| p.id));
        if current_prompt_id.as_deref() != Some(prompt) {
            return;
        }

        {
            let mut attempts = self.inner.attempts.lock().unwrap();
            if let Some(existing) = attempts.get(id) {
                if existing.submitting {
                    return;
                }
                if existing.answered.as_deref() == Some(prompt) && !existing.error {
                    return;
                }
            }
            attempts.entry(id.to_owned()).or_default().answered = Some(prompt.to_owned());
        }

        let input = SshRespondInput {
            id: id.to_owned(),
            prompt: prompt.to_owned(),
            value: value.to_owned(),
        };
        self.inner.run(
            id.to_owned(),
            Box::pin(async move { api.respond(input).await }),
        );
    }

    pub fn cancel(&self, id: &str) {
        let task = self.inner.tasks.lock().unwrap().remove(id);
        let api = (self.inner.api)();
        if let Some(running) = task {
            running.cancelled.store(true, Ordering::SeqCst);
            if let Some(abort) = running.abort {
                abort.abort();
            }
        }
        self.inner.attempts.lock().unwrap().remove(id);

        let Some(api) = api else {
            return;
        };
        let inner = Arc::clone(&self.inner);
        let id_owned = id.to_owned();
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            rt.spawn(async move {
                if api
                    .cancel(SshIdInput {
                        id: id_owned.clone(),
                    })
                    .await
                    .is_ok()
                    && !inner.item(&id_owned).is_some_and(|item| item.saved)
                {
                    let _ = api.forget(SshIdInput { id: id_owned }).await;
                }
            });
        }
    }

    pub fn restore(&self, config: SshConfig) -> Option<SshFuture<Result<u64, String>>> {
        let api = (self.inner.api)()?;
        let start = SshStart {
            id: config.id,
            target: config.target,
            name: config.name,
            replace: None,
            background: Some(true),
        };
        Some(api.start(start))
    }

    /// Waits for a healthy tunnel, starting one in the background when the last one dropped.
    pub async fn resolve(&self, id: &str, signal: AbortSignal) -> Result<SshHttp, String> {
        loop {
            if signal.is_aborted() {
                return Err("Interrupted".to_owned());
            }

            let api = (self.inner.api)();
            let result = match api {
                None => Ok(None),
                Some(api) => {
                    let call = api.resolve(SshIdInput { id: id.to_owned() }, Some(signal.clone()));
                    tokio::select! {
                        biased;
                        () = signal.cancelled() => return Err("Interrupted".to_owned()),
                        res = call => res,
                    }
                }
            };

            match result {
                Ok(Some(http)) => return Ok(http),
                Ok(None) => {
                    tokio::select! {
                        biased;
                        () = signal.cancelled() => return Err("Interrupted".to_owned()),
                        () = tokio::time::sleep(self.inner.resolve_retry_delay) => {}
                    }
                }
                Err(err) => return Err(err),
            }
        }
    }

    /// Interrupts all running attempt tasks and disposes the internal keyed observer (`onCleanup`).
    pub fn dispose(&self) {
        self.keyed.dispose();
        let running: Vec<RunningTask> = self
            .inner
            .tasks
            .lock()
            .unwrap()
            .drain()
            .map(|(_, task)| task)
            .collect();
        for task in running {
            task.cancelled.store(true, Ordering::SeqCst);
            if let Some(abort) = task.abort {
                abort.abort();
            }
        }
    }
}

pub fn create_ssh_controller(input: SshControllerInput) -> SshController {
    let inner = Arc::new(ControllerInner {
        items: input.items,
        api: input.api,
        refresh: input.refresh,
        error: input.error,
        resolve_retry_delay: input
            .resolve_retry_delay
            .unwrap_or(Duration::from_millis(SSH_RESOLVE_RETRY_DELAY_MS)),
        attempts: Mutex::new(HashMap::new()),
        tasks: Mutex::new(HashMap::new()),
        next_task_id: AtomicU64::new(0),
        keyed: Mutex::new(None),
    });

    // Attempts whose server reached an outcome in main's state: they settle and tell whoever waits on them.
    let inner_source = Arc::clone(&inner);
    let inner_run = Arc::clone(&inner);
    let keyed = create_keyed(
        KeyedSource::plain_uncompared(move || {
            let items = (inner_source.items)();
            let attempts = inner_source.attempts.lock().unwrap();
            let done: Vec<String> = items
                .into_iter()
                .filter_map(|item| {
                    let attempt = attempts.get(&item.config.id)?;
                    if !attempt.active || attempt.submitting {
                        return None;
                    }
                    let settled = matches!(
                        item.stage,
                        SshStage::Ready | SshStage::Failed | SshStage::Disconnected
                    ) || item.authenticating_elsewhere == Some(true)
                        || (attempt.prompted
                            && item.stage == SshStage::Authentication
                            && item.prompt.is_none());
                    settled.then_some(item.config.id)
                })
                .collect();
            (!done.is_empty()).then_some(done)
        }),
        move |done| {
            for id in done {
                inner_run.settle(&id);
            }
        },
        KeyedOptions::default(),
    );

    *inner.keyed.lock().unwrap() = Some(keyed.clone());

    SshController { inner, keyed }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::ssh::contract::SshPrompt;
    use std::sync::atomic::AtomicUsize;
    use tokio::sync::Notify;

    fn cfg(id: &str) -> SshConfig {
        SshConfig {
            id: id.to_owned(),
            target: format!("dev@{id}.internal"),
            name: id.to_owned(),
        }
    }

    fn make_item(id: &str, stage: SshStage) -> SshItem {
        SshItem {
            config: cfg(id),
            saved: true,
            destination: None,
            stage,
            http: None,
            prompt: None,
            authenticating_elsewhere: None,
            detail: String::new(),
            error: None,
        }
    }

    #[derive(Default)]
    struct MockSshApi {
        starts: Mutex<Vec<SshStart>>,
        responds: Mutex<Vec<SshRespondInput>>,
        cancels: Mutex<Vec<String>>,
        forgets: Mutex<Vec<String>>,
        resolve_queue: Mutex<Vec<Result<Option<SshHttp>, String>>>,
        fail_start: AtomicBool,
        fail_respond: AtomicBool,
        start_gate: Mutex<Option<Arc<Notify>>>,
        next_revision: AtomicU64,
    }

    impl SshApi for MockSshApi {
        fn start(&self, input: SshStart) -> SshFuture<Result<u64, String>> {
            self.starts.lock().unwrap().push(input);
            let fail = self.fail_start.load(Ordering::SeqCst);
            let gate = self.start_gate.lock().unwrap().clone();
            let rev = self.next_revision.fetch_add(1, Ordering::SeqCst) + 1;
            Box::pin(async move {
                if let Some(notify) = gate {
                    notify.notified().await;
                }
                if fail {
                    Err("start failed".to_owned())
                } else {
                    Ok(rev)
                }
            })
        }

        fn respond(&self, input: SshRespondInput) -> SshFuture<Result<(), String>> {
            self.responds.lock().unwrap().push(input);
            let fail = self.fail_respond.load(Ordering::SeqCst);
            Box::pin(async move {
                if fail {
                    Err("respond failed".to_owned())
                } else {
                    Ok(())
                }
            })
        }

        fn cancel(&self, input: SshIdInput) -> SshFuture<Result<(), String>> {
            self.cancels.lock().unwrap().push(input.id);
            Box::pin(async { Ok(()) })
        }

        fn forget(&self, input: SshIdInput) -> SshFuture<Result<(), String>> {
            self.forgets.lock().unwrap().push(input.id);
            Box::pin(async { Ok(()) })
        }

        fn resolve(
            &self,
            _input: SshIdInput,
            _signal: Option<AbortSignal>,
        ) -> SshFuture<Result<Option<SshHttp>, String>> {
            let mut queue = self.resolve_queue.lock().unwrap();
            let next = if queue.is_empty() {
                Ok(None)
            } else {
                queue.remove(0)
            };
            Box::pin(async move { next })
        }
    }

    async fn flush() {
        for _ in 0..16 {
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test]
    async fn unavailable_api_fails_attempt_immediately_and_notifies_on_connected_false() {
        let errors = Arc::new(AtomicUsize::new(0));
        let errors_cb = Arc::clone(&errors);
        let controller = create_ssh_controller(SshControllerInput {
            items: Arc::new(Vec::new),
            api: Arc::new(|| None),
            refresh: Arc::new(|_| Box::pin(async { Ok(()) })),
            error: Arc::new(move || {
                errors_cb.fetch_add(1, Ordering::SeqCst);
            }),
            resolve_retry_delay: Some(Duration::from_millis(5)),
        });

        let connected = Arc::new(Mutex::new(Vec::new()));
        let connected_cb = Arc::clone(&connected);
        controller.connect(
            cfg("srv-1"),
            Some(SshConnectOptions {
                on_connected: Some(Arc::new(move |ready| {
                    connected_cb.lock().unwrap().push(ready);
                })),
                ..Default::default()
            }),
        );

        assert!(controller.error("srv-1"));
        assert!(!controller.submitting("srv-1"));
        assert_eq!(errors.load(Ordering::SeqCst), 1);
        assert_eq!(*connected.lock().unwrap(), vec![false]);

        // Respond without API also fails immediately.
        controller.respond("srv-1", "p1", "pw");
        assert_eq!(errors.load(Ordering::SeqCst), 2);
        assert!(controller.restore(cfg("srv-1")).is_none());

        controller.dispose();
    }

    #[tokio::test]
    async fn connect_waits_for_refresh_prompts_via_dialog_and_settles_on_ready() {
        let items = Arc::new(Mutex::new(vec![make_item("srv-1", SshStage::Disconnected)]));
        let api = Arc::new(MockSshApi::default());
        let refreshed = Arc::new(Mutex::new(Vec::new()));
        let errors = Arc::new(AtomicUsize::new(0));

        let items_r = Arc::clone(&items);
        let items_refresh = Arc::clone(&items);
        let api_r = Arc::clone(&api);
        let refreshed_w = Arc::clone(&refreshed);
        let errors_w = Arc::clone(&errors);

        let controller = create_ssh_controller(SshControllerInput {
            items: Arc::new(move || items_r.lock().unwrap().clone()),
            api: Arc::new(move || Some(Arc::clone(&api_r) as Arc<dyn SshApi>)),
            refresh: Arc::new(move |rev| {
                refreshed_w.lock().unwrap().push(rev);
                // Simulate main transitioning the item into authentication with a prompt.
                let mut guard = items_refresh.lock().unwrap();
                guard[0].stage = SshStage::Authentication;
                guard[0].prompt = Some(SshPrompt {
                    id: "p1".to_owned(),
                    text: "Password:".to_owned(),
                    confirm: false,
                });
                Box::pin(async { Ok(()) })
            }),
            error: Arc::new(move || {
                errors_w.fetch_add(1, Ordering::SeqCst);
            }),
            resolve_retry_delay: Some(Duration::from_millis(5)),
        });

        let connected = Arc::new(Mutex::new(Vec::new()));
        let connected_cb = Arc::clone(&connected);

        controller.connect(
            cfg("srv-1"),
            Some(SshConnectOptions {
                on_connected: Some(Arc::new(move |ready| {
                    connected_cb.lock().unwrap().push(ready);
                })),
                ..Default::default()
            }),
        );
        assert!(controller.submitting("srv-1"));
        assert!(controller.pending("srv-1"));

        flush().await;
        assert!(!controller.submitting("srv-1"));
        assert_eq!(*refreshed.lock().unwrap(), vec![1]);
        assert!(connected.lock().unwrap().is_empty());

        // Dialog sees the unprompted authentication prompt, then clears once opened.
        assert_eq!(
            controller.dialog().next().map(|i| i.config.id),
            Some("srv-1".to_owned())
        );
        controller.dialog().opened("srv-1");
        assert!(controller.dialog().next().is_none());

        // Responding records answered prompt and ignores duplicate answer for the same prompt.
        controller.respond("srv-1", "p1", "hunter2");
        flush().await;
        assert!(controller.answered("srv-1"));
        controller.respond("srv-1", "p1", "hunter2");
        flush().await;
        assert_eq!(api.responds.lock().unwrap().len(), 1);

        // Transitioning to Ready settles the attempt and fires onConnected(true).
        {
            let mut guard = items.lock().unwrap();
            guard[0].stage = SshStage::Ready;
            guard[0].prompt = None;
        }
        controller.sync();
        assert_eq!(*connected.lock().unwrap(), vec![true]);
        assert_eq!(errors.load(Ordering::SeqCst), 0);

        controller.dispose();
    }

    #[tokio::test]
    async fn replace_preserves_previous_on_connected_and_failed_prompted_suppresses_global_error() {
        let items = Arc::new(Mutex::new(vec![make_item("srv-1", SshStage::Authentication)]));
        items.lock().unwrap()[0].prompt = Some(SshPrompt {
            id: "p1".to_owned(),
            text: "OTP:".to_owned(),
            confirm: false,
        });
        let api = Arc::new(MockSshApi::default());
        let errors = Arc::new(AtomicUsize::new(0));

        let items_r = Arc::clone(&items);
        let api_r = Arc::clone(&api);
        let errors_w = Arc::clone(&errors);

        let controller = create_ssh_controller(SshControllerInput {
            items: Arc::new(move || items_r.lock().unwrap().clone()),
            api: Arc::new(move || Some(Arc::clone(&api_r) as Arc<dyn SshApi>)),
            refresh: Arc::new(|_| Box::pin(async { Ok(()) })),
            error: Arc::new(move || {
                errors_w.fetch_add(1, Ordering::SeqCst);
            }),
            resolve_retry_delay: Some(Duration::from_millis(5)),
        });

        let connected = Arc::new(Mutex::new(Vec::new()));
        let connected_cb = Arc::clone(&connected);

        controller.connect(
            cfg("srv-1"),
            Some(SshConnectOptions {
                dialog: Some(true),
                on_connected: Some(Arc::new(move |ready| {
                    connected_cb.lock().unwrap().push(ready);
                })),
                ..Default::default()
            }),
        );
        flush().await;

        // Non-replace duplicate connect while active is ignored.
        controller.connect(cfg("srv-1"), None);
        flush().await;
        assert_eq!(api.starts.lock().unwrap().len(), 1);

        // Failed respond while prompted sets attempt.error without triggering global error().
        api.fail_respond.store(true, Ordering::SeqCst);
        controller.respond("srv-1", "p1", "wrong");
        flush().await;
        assert!(controller.error("srv-1"));
        assert!(!controller.answered("srv-1"));
        assert_eq!(errors.load(Ordering::SeqCst), 0);

        // Replace restarts while preserving original on_connected callback.
        controller.connect(
            cfg("srv-1"),
            Some(SshConnectOptions {
                replace: Some(true),
                ..Default::default()
            }),
        );
        flush().await;
        assert_eq!(api.starts.lock().unwrap().len(), 2);
        assert_eq!(api.starts.lock().unwrap()[1].replace, Some(true));

        items.lock().unwrap()[0].stage = SshStage::Failed;
        controller.sync();
        assert_eq!(*connected.lock().unwrap(), vec![false]);

        // A subsequent connect attempt for the same server ID settles cleanly too.
        let second = Arc::new(Mutex::new(Vec::new()));
        let second_cb = Arc::clone(&second);
        controller.connect(
            cfg("srv-1"),
            Some(SshConnectOptions {
                on_connected: Some(Arc::new(move |ready| {
                    second_cb.lock().unwrap().push(ready);
                })),
                ..Default::default()
            }),
        );
        flush().await;
        assert_eq!(*second.lock().unwrap(), vec![false]);

        controller.dispose();
    }

    #[tokio::test]
    async fn cancel_interrupts_in_flight_task_and_forgets_unsaved_item() {
        let mut unsaved = make_item("tmp-1", SshStage::Connecting);
        unsaved.saved = false;
        let items = Arc::new(Mutex::new(vec![unsaved]));
        let api = Arc::new(MockSshApi::default());
        let gate = Arc::new(Notify::new());
        *api.start_gate.lock().unwrap() = Some(Arc::clone(&gate));

        let items_r = Arc::clone(&items);
        let api_r = Arc::clone(&api);

        let controller = create_ssh_controller(SshControllerInput {
            items: Arc::new(move || items_r.lock().unwrap().clone()),
            api: Arc::new(move || Some(Arc::clone(&api_r) as Arc<dyn SshApi>)),
            refresh: Arc::new(|_| Box::pin(async { Ok(()) })),
            error: Arc::new(|| {}),
            resolve_retry_delay: Some(Duration::from_millis(5)),
        });

        controller.connect(cfg("tmp-1"), None);
        assert!(controller.submitting("tmp-1"));

        controller.cancel("tmp-1");
        flush().await;

        assert!(!controller.submitting("tmp-1"));
        assert_eq!(*api.cancels.lock().unwrap(), vec!["tmp-1"]);
        assert_eq!(*api.forgets.lock().unwrap(), vec!["tmp-1"]);

        controller.dispose();
    }

    #[tokio::test]
    async fn resolve_retries_until_http_ready_and_respects_abort_signal() {
        let api = Arc::new(MockSshApi::default());
        let expected = SshHttp {
            url: "http://127.0.0.1:4200".to_owned(),
            password: "pw".to_owned(),
        };
        *api.resolve_queue.lock().unwrap() = vec![Ok(None), Ok(Some(expected.clone()))];

        let api_r = Arc::clone(&api);
        let controller = create_ssh_controller(SshControllerInput {
            items: Arc::new(Vec::new),
            api: Arc::new(move || Some(Arc::clone(&api_r) as Arc<dyn SshApi>)),
            refresh: Arc::new(|_| Box::pin(async { Ok(()) })),
            error: Arc::new(|| {}),
            resolve_retry_delay: Some(Duration::from_millis(5)),
        });

        let resolved = controller.resolve("srv-1", AbortSignal::new()).await.unwrap();
        assert_eq!(resolved, expected);

        // Aborting cancels waiting resolve.
        let signal = AbortSignal::new();
        let abort_trigger = signal.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(10)).await;
            abort_trigger.abort();
        });
        let err = controller.resolve("srv-1", signal).await.unwrap_err();
        assert_eq!(err, "Interrupted");

        // Restore calls start with background = true.
        let rev = controller.restore(cfg("srv-1")).unwrap().await.unwrap();
        assert_eq!(rev, 1);
        assert_eq!(api.starts.lock().unwrap()[0].background, Some(true));

        controller.dispose();
    }
}
