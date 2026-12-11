//! 1:1 port of `packages/gui-extensions/src/terminal/model.ts`.
//!
//! Headless terminal workspace model: LRU-cached per-session terminal workspaces, persistent vs
//! legacy PTY mode discovery, focus handoff state machine, terminal lifecycle operations
//! (`create`, `update`, `trim`, `clone`, `open`, `close`, `move`), and shared Ghostty module load.

use crate::gui_extensions::sdk::core::Cleanup;
use crate::gui_extensions::terminal::state::{
    LocalPty, MAX_TERMINAL_SESSIONS, TerminalState, number_from_title,
};
use crate::gui_extensions::terminal::title::default_title;
use serde::{Deserialize, Serialize};
use std::any::Any;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::watch;

/// Persisted store key for terminal workspace state.
pub const STORE: &str = "terminals";

/// The raw key terminals used before extensions, in the same workspace storage file.
pub const LEGACY: &str = "workspace:terminal";

/// Maximum number of retained terminal handoff entries (LRU).
pub const HANDOFF_MAX: usize = 40;

/// Boxed `Send` future used across async terminal model operations.
pub type TerminalFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Listener invoked when a server emits a terminal-related event.
pub type TerminalEventListener = Arc<dyn Fn(TerminalServerEvent) + Send + Sync>;

/// Shared Ghostty load result type.
pub type GhosttyResult = Result<Arc<dyn Any + Send + Sync>, String>;

/// Shared loader for the Ghostty runtime handle; a failed load is cleared so the next caller retries.
pub type GhosttyLoader = Arc<dyn Fn() -> TerminalFuture<GhosttyResult> + Send + Sync>;

type SharedGhosttyRx = watch::Receiver<Option<GhosttyResult>>;
type SharedGhosttyTx = watch::Sender<Option<GhosttyResult>>;

struct SharedGhosttySlot {
    id: u64,
    rx: SharedGhosttyRx,
}

/// Builds the canonical workspace cache/storage key (`${server}\0${directory}`).
pub fn workspace_key(server: &str, directory: &str) -> String {
    format!("{server}\0{directory}")
}

/// Clears serialized viewport/scrollback metadata from a local PTY entry when present.
pub fn trim_terminal(pty: &mut LocalPty) {
    if pty.buffer.is_none() && pty.cursor.is_none() && pty.scroll_y.is_none() {
        return;
    }

    pty.buffer = None;
    pty.cursor = None;
    pty.scroll_y = None;
}

/// Discovery state for persistent vs legacy PTY support on a workspace's server.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TerminalMode {
    #[default]
    Checking,
    Persistent,
    Legacy,
    Unavailable,
}

/// Pending or active focus request inside a terminal workspace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusRequest {
    pub request: u64,
    pub id: Option<String>,
    pub pending: bool,
}

/// Structured error returned by [`TerminalClient`] calls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalError {
    pub message: String,
    pub status: Option<u16>,
}

impl TerminalError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            status: None,
        }
    }

    pub fn with_status(mut self, status: u16) -> Self {
        self.status = Some(status);
        self
    }

    /// Whether the server reported HTTP 404 (persistent PTY endpoint unsupported).
    pub fn is_unsupported(&self) -> bool {
        self.status == Some(404)
    }
}

impl fmt::Display for TerminalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for TerminalError {}

/// Running or stopped persistent PTY entry returned by the server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistentPtyInfo {
    pub id: String,
    pub title: String,
    pub status: String,
}

/// Input payload for creating a persistent PTY.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreatePersistentPtyInput {
    pub session_id: String,
    pub cwd: String,
    pub args: Vec<String>,
    pub title: String,
    pub env: BTreeMap<String, String>,
}

/// Terminal dimensions sent on PTY updates.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PtySize {
    pub rows: f64,
    pub cols: f64,
}

/// Input payload for updating a legacy PTY.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UpdatePtyInput {
    pub pty_id: String,
    pub directory: String,
    pub title: Option<String>,
    pub size: Option<PtySize>,
}

/// Result payload for creating a legacy PTY.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PtyCreateResult {
    pub id: String,
    pub title: Option<String>,
}

/// Partial update applied to a stored [`LocalPty`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LocalPtyPatch {
    pub id: String,
    pub title: Option<String>,
    pub title_number: Option<f64>,
    pub rows: Option<f64>,
    pub cols: Option<f64>,
    pub buffer: Option<String>,
    pub scroll_y: Option<f64>,
    pub cursor: Option<f64>,
    pub persistent: Option<bool>,
}

impl LocalPtyPatch {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            ..Self::default()
        }
    }

    fn apply_to(&self, target: &mut LocalPty) {
        if let Some(ref title) = self.title {
            target.title = title.clone();
        }
        if let Some(title_number) = self.title_number {
            target.title_number = title_number;
        }
        if let Some(rows) = self.rows {
            target.rows = Some(rows);
        }
        if let Some(cols) = self.cols {
            target.cols = Some(cols);
        }
        if let Some(ref buffer) = self.buffer {
            target.buffer = Some(buffer.clone());
        }
        if let Some(scroll_y) = self.scroll_y {
            target.scroll_y = Some(scroll_y);
        }
        if let Some(cursor) = self.cursor {
            target.cursor = Some(cursor);
        }
        if let Some(persistent) = self.persistent {
            target.persistent = Some(persistent);
        }
    }
}

/// Server RPC surface required by [`TerminalWorkspace`].
pub trait TerminalClient: Send + Sync {
    fn list_persistent_pty(
        &self,
        session_id: &str,
    ) -> TerminalFuture<Result<Vec<PersistentPtyInfo>, TerminalError>>;

    fn create_persistent_pty(
        &self,
        input: CreatePersistentPtyInput,
    ) -> TerminalFuture<Result<PersistentPtyInfo, TerminalError>>;

    fn remove_persistent_pty(&self, pty_id: &str) -> TerminalFuture<Result<(), TerminalError>>;

    fn create_pty(
        &self,
        directory: &str,
        title: &str,
    ) -> TerminalFuture<Result<Option<PtyCreateResult>, TerminalError>>;

    fn update_pty(&self, input: UpdatePtyInput) -> TerminalFuture<Result<(), TerminalError>>;

    fn remove_pty(
        &self,
        pty_id: &str,
        directory: &str,
    ) -> TerminalFuture<Result<(), TerminalError>>;
}

/// Server event stream notifications consumed by [`TerminalWorkspace`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalServerEvent {
    ServerConnected,
    PersistentPtyAdded {
        session_id: String,
    },
    PersistentPtyRemoved {
        session_id: String,
    },
    PtyExited {
        id: String,
        directory: Option<String>,
    },
}

/// Event subscription surface on a server's live data controller.
pub trait TerminalServerData: Send + Sync {
    fn subscribe(&self, listener: TerminalEventListener) -> Cleanup;
}

/// No-op [`TerminalServerData`] for offline tests or static servers.
#[derive(Clone, Debug, Default)]
pub struct EmptyTerminalServerData;

impl TerminalServerData for EmptyTerminalServerData {
    fn subscribe(&self, _listener: TerminalEventListener) -> Cleanup {
        Box::new(|| {})
    }
}

/// Live server reference kept by a cached [`TerminalWorkspace`].
#[derive(Clone)]
pub struct TerminalServerRef {
    pub id: String,
    pub client: Arc<dyn TerminalClient>,
    pub data: Arc<dyn TerminalServerData>,
}

impl fmt::Debug for TerminalServerRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TerminalServerRef")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// Mounted session reference passed to [`TerminalModel::load`].
#[derive(Clone, Debug)]
pub struct TerminalSessionRef {
    pub id: String,
    pub server: TerminalServerRef,
    pub directory: String,
    pub pending: bool,
}

/// Sessions list provider used to resolve the live [`TerminalServerRef`] for a session's server id.
pub trait TerminalSessions: Send + Sync {
    fn list(&self) -> Vec<TerminalSessionRef>;
}

/// Persisted workspace terminal store (`storage.store("terminals", ...)`).
pub trait TerminalStore: Send + Sync {
    fn value(&self) -> Option<TerminalState>;
    fn ready(&self) -> bool;
    fn update(&self, mutate: Box<dyn FnOnce(&mut TerminalState) + Send>);
    fn set(&self, next: TerminalState);
}

/// In-memory [`TerminalStore`] implementation for headless runtime and tests.
#[derive(Clone)]
pub struct InMemoryTerminalStore {
    state: Arc<Mutex<Option<TerminalState>>>,
}

impl Default for InMemoryTerminalStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryTerminalStore {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(Some(TerminalState::default()))),
        }
    }

    pub fn unloaded() -> Self {
        Self {
            state: Arc::new(Mutex::new(None)),
        }
    }

    pub fn mark_loaded(&self, state: TerminalState) {
        *self.state.lock().unwrap() = Some(state);
    }
}

impl TerminalStore for InMemoryTerminalStore {
    fn value(&self) -> Option<TerminalState> {
        self.state.lock().unwrap().clone()
    }

    fn ready(&self) -> bool {
        self.state.lock().unwrap().is_some()
    }

    fn update(&self, mutate: Box<dyn FnOnce(&mut TerminalState) + Send>) {
        let mut guard = self.state.lock().unwrap();
        let draft = guard.get_or_insert_with(TerminalState::default);
        mutate(draft);
    }

    fn set(&self, next: TerminalState) {
        *self.state.lock().unwrap() = Some(next);
    }
}

/// Storage provider backing [`TerminalModel`].
pub trait TerminalStorage: Send + Sync {
    fn store(
        &self,
        key: &str,
        scope_server: &str,
        scope_directory: &str,
        legacy_from: &str,
    ) -> Arc<dyn TerminalStore>;

    fn remove(&self, key: &str, scope_server: &str, scope_directory: &str, legacy_from: &str);
}

/// In-memory [`TerminalStorage`] keyed by `(key, server, directory)`.
type TerminalStoreMap = HashMap<(String, String, String), Arc<InMemoryTerminalStore>>;
type RemovedTerminalStores = Vec<(String, String, String, String)>;

#[derive(Clone, Default)]
pub struct InMemoryTerminalStorage {
    stores: Arc<Mutex<TerminalStoreMap>>,
    removed: Arc<Mutex<RemovedTerminalStores>>,
}

impl InMemoryTerminalStorage {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn removed_calls(&self) -> Vec<(String, String, String, String)> {
        self.removed.lock().unwrap().clone()
    }
}

impl TerminalStorage for InMemoryTerminalStorage {
    fn store(
        &self,
        key: &str,
        scope_server: &str,
        scope_directory: &str,
        _legacy_from: &str,
    ) -> Arc<dyn TerminalStore> {
        let mut guard = self.stores.lock().unwrap();
        let store = guard
            .entry((
                key.to_owned(),
                scope_server.to_owned(),
                scope_directory.to_owned(),
            ))
            .or_insert_with(|| Arc::new(InMemoryTerminalStore::new()));
        Arc::clone(store) as Arc<dyn TerminalStore>
    }

    fn remove(&self, key: &str, scope_server: &str, scope_directory: &str, legacy_from: &str) {
        self.removed.lock().unwrap().push((
            key.to_owned(),
            scope_server.to_owned(),
            scope_directory.to_owned(),
            legacy_from.to_owned(),
        ));
        self.stores.lock().unwrap().remove(&(
            key.to_owned(),
            scope_server.to_owned(),
            scope_directory.to_owned(),
        ));
    }
}

/// LRU map storing transient terminal handoff payloads (`handoff.terminal`).
#[derive(Clone, Default)]
pub struct TerminalHandoff {
    inner: Arc<Mutex<HandoffState>>,
}

#[derive(Default)]
struct HandoffState {
    order: VecDeque<String>,
    values: HashMap<String, Vec<String>>,
}

impl TerminalHandoff {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&self, key: impl Into<String>, value: Vec<String>) {
        let key = key.into();
        let mut state = self.inner.lock().unwrap();
        if state.values.contains_key(&key) {
            state.order.retain(|item| item != &key);
        }
        state.order.push_back(key.clone());
        state.values.insert(key, value);

        while state.values.len() > HANDOFF_MAX {
            let Some(first) = state.order.pop_front() else {
                return;
            };
            state.values.remove(&first);
        }
    }

    pub fn get(&self, key: &str) -> Option<Vec<String>> {
        self.inner.lock().unwrap().values.get(key).cloned()
    }

    pub fn len(&self) -> usize {
        self.inner.lock().unwrap().values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.lock().unwrap().values.is_empty()
    }
}

/// Workspace scope targeted by [`TerminalModel::remove`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceTarget {
    pub server: String,
    pub directory: String,
}

/// Configuration passed to [`create_terminal_model`].
pub struct TerminalModelInput {
    pub storage: Arc<dyn TerminalStorage>,
    pub sessions: Arc<dyn TerminalSessions>,
    pub handoff: Option<TerminalHandoff>,
    pub ghostty_loader: Option<GhosttyLoader>,
}

struct WorkspaceUiState {
    focus: Option<FocusRequest>,
    creation_error: Option<String>,
    mode: TerminalMode,
    remote: Vec<LocalPty>,
    selected: Option<String>,
    sequence: u64,
    last_failure: Option<String>,
    pending: bool,
    disposed: bool,
    cleanups: Vec<Cleanup>,
}

struct TerminalWorkspaceInner {
    stored: Arc<dyn TerminalStore>,
    server: TerminalServerRef,
    directory: String,
    key: String,
    session_id: String,
    focus_counter: AtomicU64,
    initial_load_tx: watch::Sender<bool>,
    initial_load_rx: watch::Receiver<bool>,
    ui: Mutex<WorkspaceUiState>,
}

impl TerminalWorkspaceInner {
    fn resolve_initial_load(&self) {
        let _ = self.initial_load_tx.send(true);
    }

    async fn wait_initial_load(&self) {
        let mut rx = self.initial_load_rx.clone();
        while !*rx.borrow() {
            if rx.changed().await.is_err() {
                break;
            }
        }
    }

    fn all_ptys(&self) -> Vec<LocalPty> {
        let stored_all = self.stored.value().map(|s| s.all).unwrap_or_default();
        let remote = self.ui.lock().unwrap().remote.clone();
        let mut combined = Vec::with_capacity(stored_all.len() + remote.len());
        combined.extend(stored_all);
        combined.extend(remote);
        combined
    }

    fn active_id(&self) -> Option<String> {
        let selected = self.ui.lock().unwrap().selected.clone();
        let stored_active = self.stored.value().and_then(|s| s.active);
        let candidate = selected.or(stored_active);
        let list = self.all_ptys();
        if let Some(ref id) = candidate
            && list.iter().any(|item| &item.id == id)
        {
            return candidate;
        }
        list.first().map(|item| item.id.clone())
    }

    fn request_focus_internal(&self, id: Option<&str>, pending: bool) -> u64 {
        let request = self.focus_counter.fetch_add(1, Ordering::SeqCst) + 1;
        self.ui.lock().unwrap().focus = Some(FocusRequest {
            request,
            id: id.map(str::to_owned),
            pending,
        });
        request
    }

    fn focus_requested(&self, id: Option<&str>) -> bool {
        let Some(id) = id.filter(|s| !s.is_empty()) else {
            return false;
        };
        let guard = self.ui.lock().unwrap();
        let Some(ref focus) = guard.focus else {
            return false;
        };
        if focus.pending {
            return false;
        }
        match focus.id.as_deref() {
            None => true,
            Some(target) => target == id,
        }
    }

    fn cancel_focus_request(&self, request: Option<u64>) {
        let mut guard = self.ui.lock().unwrap();
        if let Some(req) = request
            && guard.focus.as_ref().map(|f| f.request) != Some(req)
        {
            return;
        }
        guard.focus = None;
    }

    fn pick_next_terminal_number(&self) -> usize {
        let existing: HashSet<usize> = self
            .all_ptys()
            .into_iter()
            .filter_map(|pty| {
                if pty.title_number.is_finite() && pty.title_number > 0.0 {
                    Some(pty.title_number as usize)
                } else {
                    number_from_title(&pty.title)
                }
            })
            .collect();

        (1..=(existing.len() + 1))
            .find(|n| !existing.contains(n))
            .unwrap_or(1)
    }

    fn remove_exited(&self, id: &str) {
        let list = self.all_ptys();
        let Some(index) = list.iter().position(|x| x.id == id) else {
            return;
        };
        let current_active = self.active_id();
        let next = if current_active.as_deref() == Some(id) {
            if index == 0 {
                list.get(1).map(|p| p.id.clone())
            } else {
                list.first().map(|p| p.id.clone())
            }
        } else {
            current_active
        };

        self.stored.update(Box::new(move |draft| {
            draft.active = next;
            if index < draft.all.len() {
                draft.all.remove(index);
            }
        }));
    }

    async fn refresh(self: &Arc<Self>) {
        let current = {
            let mut ui = self.ui.lock().unwrap();
            if ui.pending || ui.disposed {
                return;
            }
            ui.sequence = ui.sequence.saturating_add(1);
            ui.sequence
        };

        let result = self.server.client.list_persistent_pty(&self.session_id).await;

        let mut ui = self.ui.lock().unwrap();
        if ui.disposed || current != ui.sequence {
            return;
        }

        match result {
            Ok(list) => {
                ui.last_failure = None;
                let next: Vec<LocalPty> = list
                    .into_iter()
                    .filter(|item| item.status == "running")
                    .map(|item| {
                        let title_number = number_from_title(&item.title).unwrap_or(0) as f64;
                        LocalPty {
                            id: item.id,
                            title: item.title,
                            title_number,
                            rows: None,
                            cols: None,
                            buffer: None,
                            scroll_y: None,
                            cursor: None,
                            persistent: Some(true),
                        }
                    })
                    .collect();

                let unchanged = next.len() == ui.remote.len()
                    && next.iter().zip(ui.remote.iter()).all(|(item, previous)| {
                        previous.id == item.id && previous.title == item.title
                    });

                if !unchanged {
                    ui.remote = next;
                }
                ui.mode = TerminalMode::Persistent;
                drop(ui);
                self.resolve_initial_load();
            }
            Err(error) => {
                let unsupported = error.is_unsupported();
                ui.mode = if unsupported {
                    TerminalMode::Legacy
                } else {
                    TerminalMode::Unavailable
                };
                ui.last_failure = Some(error.message);
                drop(ui);
                self.resolve_initial_load();
            }
        }
    }

    fn spawn_refresh(self: &Arc<Self>) {
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            let inner = Arc::clone(self);
            rt.spawn(async move {
                inner.refresh().await;
            });
        }
    }

    fn handle_event(self: &Arc<Self>, event: TerminalServerEvent) {
        match event {
            TerminalServerEvent::ServerConnected => {
                if !self.ui.lock().unwrap().pending {
                    self.spawn_refresh();
                }
            }
            TerminalServerEvent::PersistentPtyAdded { session_id }
            | TerminalServerEvent::PersistentPtyRemoved { session_id } => {
                if session_id == self.session_id && !self.ui.lock().unwrap().pending {
                    self.spawn_refresh();
                }
            }
            TerminalServerEvent::PtyExited { id, directory } => {
                if directory.as_deref() == Some(self.directory.as_str()) {
                    self.remove_exited(&id);
                }
            }
        }
    }
}

/// Per-session/workspace terminal state controller (`TerminalWorkspace` in `terminal/model.ts`).
#[derive(Clone)]
pub struct TerminalWorkspace {
    inner: Arc<TerminalWorkspaceInner>,
}

impl TerminalWorkspace {
    fn create(
        storage: &Arc<dyn TerminalStorage>,
        server: TerminalServerRef,
        directory: String,
        key: String,
        session_id: String,
        pending: bool,
    ) -> Self {
        let stored = storage.store(STORE, &server.id, &directory, LEGACY);
        let (initial_load_tx, initial_load_rx) = watch::channel(false);

        let inner = Arc::new(TerminalWorkspaceInner {
            stored,
            server: server.clone(),
            directory,
            key,
            session_id,
            focus_counter: AtomicU64::new(0),
            initial_load_tx,
            initial_load_rx,
            ui: Mutex::new(WorkspaceUiState {
                focus: None,
                creation_error: None,
                mode: TerminalMode::Checking,
                remote: Vec::new(),
                selected: None,
                sequence: 0,
                last_failure: None,
                pending,
                disposed: false,
                cleanups: Vec::new(),
            }),
        });

        let weak = Arc::downgrade(&inner);
        let unsub = server.data.subscribe(Arc::new(move |event| {
            if let Some(strong) = weak.upgrade() {
                strong.handle_event(event);
            }
        }));
        inner.ui.lock().unwrap().cleanups.push(unsub);

        if !pending {
            inner.spawn_refresh();
        }

        Self { inner }
    }

    /// Workspace cache key: collapses to `${server}\0${directory}` when running in legacy mode.
    pub fn key(&self) -> String {
        let mode = self.inner.ui.lock().unwrap().mode;
        if mode == TerminalMode::Legacy {
            workspace_key(&self.inner.server.id, &self.inner.directory)
        } else {
            self.inner.key.clone()
        }
    }

    pub fn server(&self) -> TerminalServerRef {
        self.inner.server.clone()
    }

    pub fn directory(&self) -> &str {
        &self.inner.directory
    }

    pub fn mode(&self) -> TerminalMode {
        self.inner.ui.lock().unwrap().mode
    }

    pub fn ready(&self) -> bool {
        self.inner.stored.ready() && self.inner.ui.lock().unwrap().mode != TerminalMode::Checking
    }

    pub fn all(&self) -> Vec<LocalPty> {
        self.inner.all_ptys()
    }

    pub fn active(&self) -> Option<String> {
        self.inner.active_id()
    }

    pub fn creation_error(&self) -> Option<String> {
        self.inner.ui.lock().unwrap().creation_error.clone()
    }

    /// Updates pending state (e.g., once a session finishes creation) and triggers initial refresh.
    pub fn set_pending(&self, pending: bool) {
        let should_refresh = {
            let mut ui = self.inner.ui.lock().unwrap();
            let was_pending = ui.pending;
            ui.pending = pending;
            was_pending && !pending && !ui.disposed
        };
        if should_refresh {
            self.inner.spawn_refresh();
        }
    }

    /// Refreshes persistent PTYs from the server and updates [`TerminalMode`].
    pub async fn refresh(&self) {
        self.inner.refresh().await;
    }

    /// Waits for the initial persistent-PTY probe to settle (or for the workspace to dispose).
    pub async fn wait_initial_load(&self) {
        self.inner.wait_initial_load().await;
    }

    /// Processes a server event directly (used both by subscriptions and headless callers/tests).
    pub fn handle_server_event(&self, event: TerminalServerEvent) {
        self.inner.handle_event(event);
    }

    pub fn clear(&self) {
        self.inner.stored.set(TerminalState {
            active: None,
            all: Vec::new(),
        });
    }

    /// Creates a new terminal in persistent or legacy mode (mirrors `workspace.new()` in TS).
    pub async fn create_terminal(&self) -> Result<Option<LocalPty>, String> {
        self.inner.ui.lock().unwrap().creation_error = None;
        let next_number = self.inner.pick_next_terminal_number();
        let focus_request = self.inner.request_focus_internal(None, true);

        let create_result: Result<Option<(String, Option<String>, bool)>, String> = async {
            let initial_mode = self.inner.ui.lock().unwrap().mode;
            if initial_mode == TerminalMode::Checking {
                self.inner.wait_initial_load().await;
            }
            let mode_after_wait = {
                let ui = self.inner.ui.lock().unwrap();
                if ui.disposed || ui.mode == TerminalMode::Checking {
                    return Ok(None);
                }
                ui.mode
            };
            if mode_after_wait == TerminalMode::Unavailable {
                self.inner.refresh().await;
                let ui = self.inner.ui.lock().unwrap();
                if ui.mode == TerminalMode::Unavailable {
                    return Err(ui
                        .last_failure
                        .clone()
                        .unwrap_or_else(|| "Terminal service unavailable".to_owned()));
                }
            }

            let mode = self.inner.ui.lock().unwrap().mode;
            if mode == TerminalMode::Persistent {
                let info = self
                    .inner
                    .server
                    .client
                    .create_persistent_pty(CreatePersistentPtyInput {
                        session_id: self.inner.session_id.clone(),
                        cwd: self.inner.directory.clone(),
                        args: Vec::new(),
                        title: default_title(next_number),
                        env: BTreeMap::new(),
                    })
                    .await
                    .map_err(|e| e.message)?;
                return Ok(Some((info.id, Some(info.title), true)));
            }

            let created = self
                .inner
                .server
                .client
                .create_pty(&self.inner.directory, &default_title(next_number))
                .await
                .map_err(|e| e.message)?;
            Ok(created.map(|data| (data.id, data.title, false)))
        }
        .await;

        match create_result {
            Ok(Some((id, title, persistent))) if !id.is_empty() => {
                let new_terminal = LocalPty {
                    id: id.clone(),
                    title: title.unwrap_or_else(|| default_title(next_number)),
                    title_number: next_number as f64,
                    rows: None,
                    cols: None,
                    buffer: None,
                    scroll_y: None,
                    cursor: None,
                    persistent: Some(persistent),
                };

                if persistent {
                    let mut ui = self.inner.ui.lock().unwrap();
                    ui.remote.retain(|item| item.id != id);
                    ui.remote.push(new_terminal.clone());
                    ui.selected = Some(id.clone());
                    if ui.focus.as_ref().map(|f| f.request) == Some(focus_request) {
                        ui.focus = Some(FocusRequest {
                            request: focus_request,
                            id: Some(id),
                            pending: false,
                        });
                    }
                } else {
                    let terminal_for_store = new_terminal.clone();
                    let active_id = id.clone();
                    self.inner.stored.update(Box::new(move |draft| {
                        draft.all.push(terminal_for_store);
                        draft.active = Some(active_id);
                    }));
                    let mut ui = self.inner.ui.lock().unwrap();
                    ui.selected = None;
                    if ui.focus.as_ref().map(|f| f.request) == Some(focus_request) {
                        ui.focus = Some(FocusRequest {
                            request: focus_request,
                            id: Some(id),
                            pending: false,
                        });
                    }
                }

                Ok(Some(new_terminal))
            }
            Ok(_) => {
                self.inner.cancel_focus_request(Some(focus_request));
                Ok(None)
            }
            Err(message) => {
                self.inner.cancel_focus_request(Some(focus_request));
                self.inner.ui.lock().unwrap().creation_error = Some(message.clone());
                Err(message)
            }
        }
    }

    /// Optimistically updates a local terminal and sends the change to the server, reverting on failure.
    pub async fn update(&self, patch: LocalPtyPatch) -> Result<(), TerminalError> {
        if self
            .inner
            .ui
            .lock()
            .unwrap()
            .remote
            .iter()
            .any(|item| item.id == patch.id)
        {
            return Ok(());
        }

        let list = self.inner.all_ptys();
        let index = list.iter().position(|x| x.id == patch.id);
        let previous = index.and_then(|idx| list.get(idx).cloned());

        if let Some(idx) = index {
            let patch_apply = patch.clone();
            self.inner.stored.update(Box::new(move |draft| {
                if let Some(slot) = draft.all.get_mut(idx) {
                    patch_apply.apply_to(slot);
                }
            }));
        }

        let size = match (patch.cols, patch.rows) {
            (Some(cols), Some(rows)) if cols != 0.0 && rows != 0.0 => Some(PtySize { rows, cols }),
            _ => None,
        };

        let result = self
            .inner
            .server
            .client
            .update_pty(UpdatePtyInput {
                pty_id: patch.id.clone(),
                directory: self.inner.directory.clone(),
                title: patch.title.clone(),
                size,
            })
            .await;

        if result.is_err()
            && let Some(prev) = previous
        {
            let current_list = self.inner.all_ptys();
            if let Some(current_index) = current_list.iter().position(|item| item.id == patch.id) {
                self.inner.stored.update(Box::new(move |draft| {
                    if let Some(slot) = draft.all.get_mut(current_index) {
                        *slot = prev;
                    }
                }));
            }
        }

        result
    }

    pub fn trim(&self, id: &str) {
        if self
            .inner
            .ui
            .lock()
            .unwrap()
            .remote
            .iter()
            .any(|item| item.id == id)
        {
            return;
        }
        let list = self.inner.all_ptys();
        let Some(index) = list.iter().position(|x| x.id == id) else {
            return;
        };
        self.inner.stored.update(Box::new(move |draft| {
            if let Some(pty) = draft.all.get_mut(index) {
                trim_terminal(pty);
            }
        }));
    }

    pub fn trim_all(&self) {
        self.inner.stored.update(Box::new(|draft| {
            for pty in &mut draft.all {
                trim_terminal(pty);
            }
        }));
    }

    /// Replaces a local terminal entry in place with a freshly spawned PTY sharing its title/number
    /// (mirrors `workspace.clone(id)` in TS).
    pub async fn clone_terminal(&self, id: &str) {
        if self
            .inner
            .ui
            .lock()
            .unwrap()
            .remote
            .iter()
            .any(|item| item.id == id)
        {
            return;
        }
        let list = self.inner.all_ptys();
        let Some(index) = list.iter().position(|x| x.id == id) else {
            return;
        };
        let pty = list[index].clone();

        let created = self
            .inner
            .server
            .client
            .create_pty(&self.inner.directory, &pty.title)
            .await
            .ok()
            .flatten();

        let Some(data) = created.filter(|d| !d.id.is_empty()) else {
            return;
        };

        let was_active = self.inner.active_id().as_deref() == Some(pty.id.as_str());

        self.inner.stored.update(Box::new(move |draft| {
            if let Some(slot) = draft.all.get_mut(index) {
                slot.id = data.id.clone();
                slot.title = data.title.unwrap_or(pty.title);
                slot.title_number = pty.title_number;
                slot.buffer = None;
                slot.cursor = None;
                slot.scroll_y = None;
                slot.rows = None;
                slot.cols = None;
            }
            if was_active {
                draft.active = Some(data.id);
            }
        }));
    }

    pub fn open(&self, id: &str) {
        if self
            .inner
            .ui
            .lock()
            .unwrap()
            .remote
            .iter()
            .any(|item| item.id == id)
        {
            self.inner.ui.lock().unwrap().selected = Some(id.to_owned());
            return;
        }
        self.inner.ui.lock().unwrap().selected = None;
        let next_id = id.to_owned();
        self.inner.stored.update(Box::new(move |draft| {
            draft.active = Some(next_id);
        }));
    }

    pub fn request_focus(&self, id: Option<&str>) -> u64 {
        self.inner.request_focus_internal(id, false)
    }

    pub fn focus_requested(&self, id: Option<&str>) -> bool {
        self.inner.focus_requested(id)
    }

    pub fn consume_focus(&self, id: &str) {
        if !self.inner.focus_requested(Some(id)) {
            return;
        }
        self.inner.ui.lock().unwrap().focus = None;
    }

    pub fn cancel_focus(&self) {
        self.inner.cancel_focus_request(None);
    }

    /// Headless equivalent of the DOM `focusin` listener: cancels pending/active focus when focus
    /// moves outside `#terminal-panel, [data-slot="terminal-tabs-toolbar"]`.
    pub fn on_outside_focus(&self, inside_terminal_panel: bool) {
        if !inside_terminal_panel && self.inner.ui.lock().unwrap().focus.is_some() {
            self.cancel_focus();
        }
    }

    pub async fn close(&self, id: &str) {
        let is_remote = self
            .inner
            .ui
            .lock()
            .unwrap()
            .remote
            .iter()
            .any(|item| item.id == id);

        if is_remote {
            if self
                .inner
                .server
                .client
                .remove_persistent_pty(id)
                .await
                .is_ok()
            {
                self.inner.refresh().await;
            }
            return;
        }

        let list = self.inner.all_ptys();
        if let Some(index) = list.iter().position(|f| f.id == id) {
            let target_id = id.to_owned();
            self.inner.stored.update(Box::new(move |draft| {
                if draft.active.as_deref() == Some(target_id.as_str()) {
                    draft.active = if index > 0 {
                        draft.all.get(index - 1).map(|p| p.id.clone())
                    } else {
                        draft.all.get(1).map(|p| p.id.clone())
                    };
                }
                if index < draft.all.len() {
                    draft.all.remove(index);
                }
            }));
        }

        let _ = self
            .inner
            .server
            .client
            .remove_pty(id, &self.inner.directory)
            .await;
    }

    /// Reorders a local terminal tab to index `to` (mirrors `workspace.move(id, to)` in TS).
    pub fn move_terminal(&self, id: &str, to: usize) {
        let stored_len = self
            .inner
            .stored
            .value()
            .map(|s| s.all.len())
            .unwrap_or(0);
        if self
            .inner
            .ui
            .lock()
            .unwrap()
            .remote
            .iter()
            .any(|item| item.id == id)
            || to >= stored_len
        {
            return;
        }
        let list = self.inner.all_ptys();
        let Some(index) = list.iter().position(|f| f.id == id) else {
            return;
        };

        self.inner.stored.update(Box::new(move |draft| {
            if index >= draft.all.len() {
                return;
            }
            let item = draft.all.remove(index);
            let insert_at = to.min(draft.all.len());
            draft.all.insert(insert_at, item);
        }));
    }

    pub fn is_disposed(&self) -> bool {
        self.inner.ui.lock().unwrap().disposed
    }

    pub fn dispose(&self) {
        let cleanups = {
            let mut ui = self.inner.ui.lock().unwrap();
            if ui.disposed {
                return;
            }
            ui.disposed = true;
            std::mem::take(&mut ui.cleanups)
        };
        self.inner.resolve_initial_load();
        for cleanup in cleanups {
            cleanup();
        }
    }
}

struct CacheState {
    order: VecDeque<String>,
    entries: HashMap<String, TerminalWorkspace>,
}

struct TerminalModelInner {
    storage: Arc<dyn TerminalStorage>,
    sessions: Arc<dyn TerminalSessions>,
    handoff: TerminalHandoff,
    ghostty_loader: GhosttyLoader,
    ghostty_slot: Mutex<Option<SharedGhosttySlot>>,
    ghostty_seq: AtomicU64,
    cache: Mutex<CacheState>,
    disposed: AtomicBool,
}

impl TerminalModelInner {
    fn prune(&self) {
        let evicted = {
            let mut cache = self.cache.lock().unwrap();
            let mut dropped = Vec::new();
            while cache.entries.len() > MAX_TERMINAL_SESSIONS {
                let Some(first) = cache.order.pop_front() else {
                    break;
                };
                if let Some(entry) = cache.entries.remove(&first) {
                    dropped.push(entry);
                }
            }
            dropped
        };
        for workspace in evicted {
            workspace.dispose();
        }
    }
}

/// Top-level terminal extension model managing cached workspaces, handoff, and shared Ghostty load
/// (`TerminalModel` in `terminal/model.ts`).
#[derive(Clone)]
pub struct TerminalModel {
    inner: Arc<TerminalModelInner>,
}

impl TerminalModel {
    /// Returns the cached [`TerminalWorkspace`] for `session`, promoting it in the LRU cache, or
    /// creates and caches a new one (pruning oldest entries past [`MAX_TERMINAL_SESSIONS`]).
    pub fn load(&self, session: &TerminalSessionRef) -> TerminalWorkspace {
        let key = format!(
            "{}\0{}",
            workspace_key(&session.server.id, &session.directory),
            session.id
        );

        {
            let mut cache = self.inner.cache.lock().unwrap();
            if let Some(existing) = cache.entries.get(&key).cloned() {
                cache.order.retain(|item| item != &key);
                cache.order.push_back(key);
                return existing;
            }
        }

        // A cached workspace keeps talking to its own server after the route moves on.
        let server = self
            .inner
            .sessions
            .list()
            .into_iter()
            .find(|item| item.server.id == session.server.id)
            .map(|item| item.server)
            .unwrap_or_else(|| session.server.clone());

        let workspace = TerminalWorkspace::create(
            &self.inner.storage,
            server,
            session.directory.clone(),
            key.clone(),
            session.id.clone(),
            session.pending,
        );

        {
            let mut cache = self.inner.cache.lock().unwrap();
            cache.order.retain(|item| item != &key);
            cache.order.push_back(key.clone());
            cache.entries.insert(key, workspace.clone());
        }
        self.inner.prune();

        workspace
    }

    /// The one Ghostty runtime load shared across workspaces; a failed load is retried on next call.
    pub async fn ghostty(&self) -> GhosttyResult {
        enum GhosttyAction {
            Wait(SharedGhosttyRx),
            Load { id: u64, tx: SharedGhosttyTx },
        }

        let action = {
            let mut slot = self.inner.ghostty_slot.lock().unwrap();
            if let Some(ref active) = *slot {
                GhosttyAction::Wait(active.rx.clone())
            } else {
                let id = self.inner.ghostty_seq.fetch_add(1, Ordering::SeqCst) + 1;
                let (tx, rx) = watch::channel(None);
                *slot = Some(SharedGhosttySlot { id, rx });
                GhosttyAction::Load { id, tx }
            }
        };

        match action {
            GhosttyAction::Load { id, tx } => {
                let result = (self.inner.ghostty_loader)().await;
                if result.is_err() {
                    let mut guard = self.inner.ghostty_slot.lock().unwrap();
                    if guard.as_ref().map(|s| s.id) == Some(id) {
                        *guard = None;
                    }
                }
                let _ = tx.send(Some(result.clone()));
                result
            }
            GhosttyAction::Wait(mut rx) => loop {
                if let Some(res) = rx.borrow().clone() {
                    return res;
                }
                if rx.changed().await.is_err() {
                    return Err("ghostty load channel closed".to_owned());
                }
            },
        }
    }

    /// Accessor for the window-local LRU terminal handoff map.
    pub fn handoff(&self) -> &TerminalHandoff {
        &self.inner.handoff
    }

    /// Clears every cached workspace matching `(server, directory)` and removes stored/legacy state.
    pub fn remove(&self, value: &WorkspaceTarget) {
        let prefix = format!("{}\0", workspace_key(&value.server, &value.directory));
        let matching: Vec<TerminalWorkspace> = self
            .inner
            .cache
            .lock()
            .unwrap()
            .entries
            .iter()
            .filter(|(key, _)| key.starts_with(&prefix))
            .map(|(_, ws)| ws.clone())
            .collect();

        for workspace in matching {
            workspace.clear();
        }

        // Also drops terminals saved before extensions, which opening the store would otherwise import.
        self.inner
            .storage
            .remove(STORE, &value.server, &value.directory, LEGACY);
    }

    /// Disposes every cached workspace and clears the LRU cache.
    pub fn dispose(&self) {
        self.inner.disposed.store(true, Ordering::SeqCst);
        let workspaces: Vec<TerminalWorkspace> = {
            let mut cache = self.inner.cache.lock().unwrap();
            cache.order.clear();
            cache.entries.drain().map(|(_, ws)| ws).collect()
        };
        for workspace in workspaces {
            workspace.dispose();
        }
    }

    pub fn cache_len(&self) -> usize {
        self.inner.cache.lock().unwrap().entries.len()
    }
}

/// Creates a new [`TerminalModel`] (`createTerminalModel` in `terminal/model.ts`).
pub fn create_terminal_model(input: TerminalModelInput) -> TerminalModel {
    let ghostty_loader = input.ghostty_loader.unwrap_or_else(|| {
        Arc::new(|| {
            Box::pin(async {
                Err("ghostty runtime loader not configured in headless mode".to_owned())
            })
        })
    });

    TerminalModel {
        inner: Arc::new(TerminalModelInner {
            storage: input.storage,
            sessions: input.sessions,
            handoff: input.handoff.unwrap_or_default(),
            ghostty_loader,
            ghostty_slot: Mutex::new(None),
            ghostty_seq: AtomicU64::new(0),
            cache: Mutex::new(CacheState {
                order: VecDeque::new(),
                entries: HashMap::new(),
            }),
            disposed: AtomicBool::new(false),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    struct MockServerData {
        listeners: Arc<Mutex<Vec<(usize, TerminalEventListener)>>>,
        next_id: AtomicUsize,
    }

    impl MockServerData {
        fn new() -> Self {
            Self {
                listeners: Arc::new(Mutex::new(Vec::new())),
                next_id: AtomicUsize::new(1),
            }
        }

        fn emit(&self, event: TerminalServerEvent) {
            let snapshot: Vec<TerminalEventListener> = self
                .listeners
                .lock()
                .unwrap()
                .iter()
                .map(|(_, l)| Arc::clone(l))
                .collect();
            for listener in snapshot {
                listener(event.clone());
            }
        }
    }

    impl TerminalServerData for MockServerData {
        fn subscribe(&self, listener: TerminalEventListener) -> Cleanup {
            let id = self.next_id.fetch_add(1, Ordering::SeqCst);
            self.listeners.lock().unwrap().push((id, listener));
            let listeners = Arc::clone(&self.listeners);
            Box::new(move || {
                listeners.lock().unwrap().retain(|(entry_id, _)| *entry_id != id);
            })
        }
    }

    struct MockTerminalClient {
        list_replies: Mutex<VecDeque<Result<Vec<PersistentPtyInfo>, TerminalError>>>,
        create_persistent_replies: Mutex<VecDeque<Result<PersistentPtyInfo, TerminalError>>>,
        create_legacy_replies: Mutex<VecDeque<Result<Option<PtyCreateResult>, TerminalError>>>,
        update_replies: Mutex<VecDeque<Result<(), TerminalError>>>,
        remove_persistent_calls: Mutex<Vec<String>>,
        remove_legacy_calls: Mutex<Vec<(String, String)>>,
        update_calls: Mutex<Vec<UpdatePtyInput>>,
    }

    impl MockTerminalClient {
        fn new() -> Self {
            Self {
                list_replies: Mutex::new(VecDeque::new()),
                create_persistent_replies: Mutex::new(VecDeque::new()),
                create_legacy_replies: Mutex::new(VecDeque::new()),
                update_replies: Mutex::new(VecDeque::new()),
                remove_persistent_calls: Mutex::new(Vec::new()),
                remove_legacy_calls: Mutex::new(Vec::new()),
                update_calls: Mutex::new(Vec::new()),
            }
        }

        fn push_list(&self, reply: Result<Vec<PersistentPtyInfo>, TerminalError>) {
            self.list_replies.lock().unwrap().push_back(reply);
        }

        fn push_create_persistent(&self, reply: Result<PersistentPtyInfo, TerminalError>) {
            self.create_persistent_replies.lock().unwrap().push_back(reply);
        }

        fn push_create_legacy(&self, reply: Result<Option<PtyCreateResult>, TerminalError>) {
            self.create_legacy_replies.lock().unwrap().push_back(reply);
        }

        fn push_update(&self, reply: Result<(), TerminalError>) {
            self.update_replies.lock().unwrap().push_back(reply);
        }
    }

    impl TerminalClient for MockTerminalClient {
        fn list_persistent_pty(
            &self,
            _session_id: &str,
        ) -> TerminalFuture<Result<Vec<PersistentPtyInfo>, TerminalError>> {
            let reply = self
                .list_replies
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| Ok(Vec::new()));
            Box::pin(async move { reply })
        }

        fn create_persistent_pty(
            &self,
            input: CreatePersistentPtyInput,
        ) -> TerminalFuture<Result<PersistentPtyInfo, TerminalError>> {
            let reply = self
                .create_persistent_replies
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| {
                    Ok(PersistentPtyInfo {
                        id: "p-default".to_owned(),
                        title: input.title,
                        status: "running".to_owned(),
                    })
                });
            Box::pin(async move { reply })
        }

        fn remove_persistent_pty(&self, pty_id: &str) -> TerminalFuture<Result<(), TerminalError>> {
            self.remove_persistent_calls
                .lock()
                .unwrap()
                .push(pty_id.to_owned());
            Box::pin(async { Ok(()) })
        }

        fn create_pty(
            &self,
            _directory: &str,
            title: &str,
        ) -> TerminalFuture<Result<Option<PtyCreateResult>, TerminalError>> {
            let fallback_title = title.to_owned();
            let reply = self
                .create_legacy_replies
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| {
                    Ok(Some(PtyCreateResult {
                        id: "pty-default".to_owned(),
                        title: Some(fallback_title),
                    }))
                });
            Box::pin(async move { reply })
        }

        fn update_pty(&self, input: UpdatePtyInput) -> TerminalFuture<Result<(), TerminalError>> {
            self.update_calls.lock().unwrap().push(input);
            let reply = self
                .update_replies
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(Ok(()));
            Box::pin(async move { reply })
        }

        fn remove_pty(
            &self,
            pty_id: &str,
            directory: &str,
        ) -> TerminalFuture<Result<(), TerminalError>> {
            self.remove_legacy_calls
                .lock()
                .unwrap()
                .push((pty_id.to_owned(), directory.to_owned()));
            Box::pin(async { Ok(()) })
        }
    }

    struct MockSessions(Mutex<Vec<TerminalSessionRef>>);

    impl TerminalSessions for MockSessions {
        fn list(&self) -> Vec<TerminalSessionRef> {
            self.0.lock().unwrap().clone()
        }
    }

    fn make_session(
        server_id: &str,
        directory: &str,
        session_id: &str,
        client: Arc<MockTerminalClient>,
        data: Arc<MockServerData>,
        pending: bool,
    ) -> TerminalSessionRef {
        TerminalSessionRef {
            id: session_id.to_owned(),
            server: TerminalServerRef {
                id: server_id.to_owned(),
                client,
                data,
            },
            directory: directory.to_owned(),
            pending,
        }
    }

    #[tokio::test]
    async fn persistent_mode_discovers_running_ptys_creates_and_closes_them() {
        let storage = Arc::new(InMemoryTerminalStorage::new());
        let client = Arc::new(MockTerminalClient::new());
        let data = Arc::new(MockServerData::new());

        client.push_list(Ok(vec![
            PersistentPtyInfo {
                id: "p1".to_owned(),
                title: "Terminal 1".to_owned(),
                status: "running".to_owned(),
            },
            PersistentPtyInfo {
                id: "p-dead".to_owned(),
                title: "Terminal 2".to_owned(),
                status: "exited".to_owned(),
            },
        ]));
        client.push_create_persistent(Ok(PersistentPtyInfo {
            id: "p2".to_owned(),
            title: "Terminal 2".to_owned(),
            status: "running".to_owned(),
        }));
        client.push_list(Ok(vec![PersistentPtyInfo {
            id: "p1".to_owned(),
            title: "Terminal 1".to_owned(),
            status: "running".to_owned(),
        }]));

        let session = make_session("srv", "/repo", "ses_1", client.clone(), data, true);
        let model = create_terminal_model(TerminalModelInput {
            storage,
            sessions: Arc::new(MockSessions(Mutex::new(vec![session.clone()]))),
            handoff: None,
            ghostty_loader: None,
        });

        let ws = model.load(&session);
        assert_eq!(ws.mode(), TerminalMode::Checking);
        assert!(!ws.ready());

        ws.set_pending(false);
        ws.wait_initial_load().await;
        assert_eq!(ws.mode(), TerminalMode::Persistent);
        assert!(ws.ready());
        assert_eq!(ws.key(), "srv\0/repo\0ses_1");
        assert_eq!(ws.all().len(), 1);
        assert_eq!(ws.all()[0].id, "p1");
        assert_eq!(ws.all()[0].title_number, 1.0);
        assert_eq!(ws.active().as_deref(), Some("p1"));

        // Creating a persistent terminal picks next free number (2) and requests focus for it.
        let created = ws.create_terminal().await.unwrap().unwrap();
        assert_eq!(created.id, "p2");
        assert_eq!(created.title, "Terminal 2");
        assert_eq!(created.persistent, Some(true));
        assert_eq!(ws.active().as_deref(), Some("p2"));
        assert!(ws.focus_requested(Some("p2")));
        ws.consume_focus("p2");
        assert!(!ws.focus_requested(Some("p2")));

        // Closing a persistent terminal invokes remove_persistent_pty and refreshes.
        ws.close("p2").await;
        assert_eq!(*client.remove_persistent_calls.lock().unwrap(), vec!["p2"]);
        assert_eq!(ws.all().len(), 1);
        assert_eq!(ws.all()[0].id, "p1");
    }

    #[tokio::test]
    async fn legacy_mode_on_404_supports_create_update_rollback_trim_clone_move_exit_and_close() {
        let storage = Arc::new(InMemoryTerminalStorage::new());
        let client = Arc::new(MockTerminalClient::new());
        let data = Arc::new(MockServerData::new());

        client.push_list(Err(TerminalError::new("Not Found").with_status(404)));
        client.push_create_legacy(Ok(Some(PtyCreateResult {
            id: "t1".to_owned(),
            title: Some("Terminal 1".to_owned()),
        })));
        client.push_create_legacy(Ok(Some(PtyCreateResult {
            id: "t2".to_owned(),
            title: Some("Terminal 2".to_owned()),
        })));
        client.push_create_legacy(Ok(Some(PtyCreateResult {
            id: "t1-clone".to_owned(),
            title: Some("Custom".to_owned()),
        })));

        let session = make_session("srv", "/repo", "ses_2", client.clone(), data.clone(), true);
        let model = create_terminal_model(TerminalModelInput {
            storage,
            sessions: Arc::new(MockSessions(Mutex::new(vec![session.clone()]))),
            handoff: None,
            ghostty_loader: None,
        });

        let ws = model.load(&session);
        ws.set_pending(false);
        ws.wait_initial_load().await;

        assert_eq!(ws.mode(), TerminalMode::Legacy);
        // Legacy key omits session id.
        assert_eq!(ws.key(), "srv\0/repo");

        ws.create_terminal().await.unwrap();
        ws.create_terminal().await.unwrap();
        assert_eq!(
            ws.all().iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            vec!["t1", "t2"]
        );
        assert_eq!(ws.active().as_deref(), Some("t2"));

        // Update succeeds and applies fields + sends size.
        client.push_update(Ok(()));
        let mut patch = LocalPtyPatch::new("t1");
        patch.title = Some("Custom".to_owned());
        patch.rows = Some(30.0);
        patch.cols = Some(100.0);
        patch.buffer = Some("hello".to_owned());
        patch.cursor = Some(5.0);
        patch.scroll_y = Some(2.0);
        ws.update(patch).await.unwrap();
        assert_eq!(ws.all()[0].title, "Custom");
        assert_eq!(ws.all()[0].buffer.as_deref(), Some("hello"));
        assert_eq!(
            client.update_calls.lock().unwrap()[0].size,
            Some(PtySize {
                rows: 30.0,
                cols: 100.0
            })
        );

        // Failed update reverts to previous value.
        client.push_update(Err(TerminalError::new("boom")));
        let mut bad_patch = LocalPtyPatch::new("t1");
        bad_patch.title = Some("Reverted".to_owned());
        assert!(ws.update(bad_patch).await.is_err());
        assert_eq!(ws.all()[0].title, "Custom");

        // Trim clears buffer/cursor/scroll_y.
        ws.trim("t1");
        assert_eq!(ws.all()[0].buffer, None);
        assert_eq!(ws.all()[0].cursor, None);
        assert_eq!(ws.all()[0].scroll_y, None);

        // Open t1, then clone replaces t1 in place and preserves active selection.
        ws.open("t1");
        assert_eq!(ws.active().as_deref(), Some("t1"));
        ws.clone_terminal("t1").await;
        assert_eq!(ws.all()[0].id, "t1-clone");
        assert_eq!(ws.active().as_deref(), Some("t1-clone"));

        // Move reorders tabs.
        ws.move_terminal("t1-clone", 1);
        assert_eq!(
            ws.all().iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            vec!["t2", "t1-clone"]
        );

        // pty.exited for another directory is ignored; matching directory removes it.
        data.emit(TerminalServerEvent::PtyExited {
            id: "t1-clone".to_owned(),
            directory: Some("/other".to_owned()),
        });
        assert_eq!(ws.all().len(), 2);

        data.emit(TerminalServerEvent::PtyExited {
            id: "t1-clone".to_owned(),
            directory: Some("/repo".to_owned()),
        });
        assert_eq!(
            ws.all().iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            vec!["t2"]
        );
        assert_eq!(ws.active().as_deref(), Some("t2"));

        // Close removes remaining terminal and notifies server.
        ws.close("t2").await;
        assert!(ws.all().is_empty());
        assert_eq!(
            *client.remove_legacy_calls.lock().unwrap(),
            vec![("t2".to_owned(), "/repo".to_owned())]
        );
    }

    #[tokio::test]
    async fn unavailable_mode_retries_on_create_and_records_creation_error() {
        let storage = Arc::new(InMemoryTerminalStorage::new());
        let client = Arc::new(MockTerminalClient::new());
        let data = Arc::new(MockServerData::new());

        client.push_list(Err(TerminalError::new("gateway down").with_status(503)));
        client.push_list(Err(TerminalError::new("still down").with_status(503)));

        let session = make_session("srv", "/repo", "ses_3", client, data, true);
        let model = create_terminal_model(TerminalModelInput {
            storage,
            sessions: Arc::new(MockSessions(Mutex::new(vec![session.clone()]))),
            handoff: None,
            ghostty_loader: None,
        });

        let ws = model.load(&session);
        ws.set_pending(false);
        ws.wait_initial_load().await;
        assert_eq!(ws.mode(), TerminalMode::Unavailable);

        let err = ws.create_terminal().await.unwrap_err();
        assert_eq!(err, "still down");
        assert_eq!(ws.creation_error().as_deref(), Some("still down"));
        assert!(!ws.focus_requested(Some("any")));
    }

    #[tokio::test]
    async fn lru_cache_handoff_limit_remove_and_shared_ghostty_retry_on_failure() {
        let storage = Arc::new(InMemoryTerminalStorage::new());
        let client = Arc::new(MockTerminalClient::new());
        let data = Arc::new(MockServerData::new());
        let attempts = Arc::new(AtomicUsize::new(0));
        let attempts_ref = Arc::clone(&attempts);

        let model = create_terminal_model(TerminalModelInput {
            storage: storage.clone(),
            sessions: Arc::new(MockSessions(Mutex::new(Vec::new()))),
            handoff: None,
            ghostty_loader: Some(Arc::new(move || {
                let n = attempts_ref.fetch_add(1, Ordering::SeqCst);
                Box::pin(async move {
                    if n == 0 {
                        Err("wasm load failed".to_owned())
                    } else {
                        Ok(Arc::new(42usize) as Arc<dyn Any + Send + Sync>)
                    }
                })
            })),
        });

        // Ghostty fails first, clears slot, then caches second load.
        assert_eq!(model.ghostty().await.unwrap_err(), "wasm load failed");
        let first_ok = model.ghostty().await.unwrap();
        let second_ok = model.ghostty().await.unwrap();
        assert_eq!(*first_ok.downcast_ref::<usize>().unwrap(), 42);
        assert!(Arc::ptr_eq(&first_ok, &second_ok));
        assert_eq!(attempts.load(Ordering::SeqCst), 2);

        // Handoff enforces LRU capacity HANDOFF_MAX = 40.
        for i in 0..=HANDOFF_MAX {
            model.handoff().set(format!("k{i}"), vec![format!("v{i}")]);
        }
        assert_eq!(model.handoff().len(), HANDOFF_MAX);
        assert_eq!(model.handoff().get("k0"), None);
        assert_eq!(
            model.handoff().get(&format!("k{HANDOFF_MAX}")),
            Some(vec![format!("v{HANDOFF_MAX}")])
        );

        // Workspace LRU evicts oldest past MAX_TERMINAL_SESSIONS and disposes it.
        let mut first_ws = None;
        for i in 0..=MAX_TERMINAL_SESSIONS {
            let s = make_session(
                "srv",
                "/repo",
                &format!("s-{i}"),
                client.clone(),
                data.clone(),
                true,
            );
            let ws = model.load(&s);
            if i == 0 {
                first_ws = Some(ws);
            }
        }
        assert_eq!(model.cache_len(), MAX_TERMINAL_SESSIONS);
        assert!(first_ws.unwrap().is_disposed());

        // Focus outside cancellation.
        let ws = model.load(&make_session("srv", "/repo", "s-1", client, data, true));
        ws.request_focus(Some("t1"));
        assert!(ws.focus_requested(Some("t1")));
        ws.on_outside_focus(true);
        assert!(ws.focus_requested(Some("t1")));
        ws.on_outside_focus(false);
        assert!(!ws.focus_requested(Some("t1")));

        // Remove clears matching workspaces and calls storage.remove with LEGACY.
        model.remove(&WorkspaceTarget {
            server: "srv".to_owned(),
            directory: "/repo".to_owned(),
        });
        assert_eq!(
            storage.removed_calls(),
            vec![(
                STORE.to_owned(),
                "srv".to_owned(),
                "/repo".to_owned(),
                LEGACY.to_owned(),
            )]
        );

        model.dispose();
        assert_eq!(model.cache_len(), 0);
        assert!(ws.is_disposed());
    }
}
