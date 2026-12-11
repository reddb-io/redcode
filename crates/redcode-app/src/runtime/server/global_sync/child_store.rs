//! 1:1 port of `packages/app/src/runtime/server/global-sync/child-store.ts`.

use crate::runtime::persistence::storage::{Persist, PersistTarget};
use crate::runtime::server::global_sync::eviction::{
    can_dispose_directory, pick_directories_to_evict,
};
use crate::runtime::server::global_sync::types::{
    ChildOptions, DIR_IDLE_TTL_MS, DirState, DisposeCheck, EvictPlan, IconCache, MAX_DIR_STORES,
    MetaCache, ProjectMeta, State, SyncStatus,
};
use crate::runtime::server::global_sync::utils::{
    AgentListInput, DirectoryKey, ProviderListInput, RawAgentInfo, RawModelInfo, RawProviderInfo,
    directory_key, normalize_agent_list, normalize_provider_list,
};
use crate::runtime::server::persistence::{
    IconState, ProjectCommandsMeta, ProjectIconMeta, ProjectState, VcsBranchInfo, VcsState,
};
use crate::runtime::server::scope::ServerScope;
use crate::runtime::server::types::{
    Agent, Config, LspStatus, Path, ProviderListResponse, VcsInfo,
};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::task::JoinHandle;

pub type ConnectedFn = Arc<dyn Fn() -> bool + Send + Sync>;
pub type DirPredicateFn = Arc<dyn Fn(&str) -> bool + Send + Sync>;
pub type DirCallbackFn = Arc<dyn Fn(&str) + Send + Sync>;
pub type McpCallbackFn = Arc<dyn Fn(&str, &ChildStoreHandle) + Send + Sync>;
pub type TranslateFn = Arc<dyn Fn(&str) -> String + Send + Sync>;
pub type ClockFn = Arc<dyn Fn() -> u64 + Send + Sync>;
pub type QueryRegisteredFn = Arc<dyn Fn(LspQueryRegistration) + Send + Sync>;
pub type DisposerFn = Box<dyn FnOnce() + Send>;

fn system_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocationInfo {
    pub directory: String,
    pub project_directory: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LocationConfigEntry {
    pub is_document: bool,
    pub info: Config,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LocationMcpServer {
    pub name: String,
    pub status: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LocationMcpResource {
    pub server: String,
    pub uri: String,
    pub value: Value,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocationVcsBranch {
    pub current: Option<String>,
    pub default: Option<String>,
}

/// Live data source backing derived getters on each child directory store (`Data["location"]`).
pub trait LocationDataSource: Send + Sync {
    fn info(&self, _directory: &str) -> Option<LocationInfo> {
        None
    }
    fn config_list(&self, _directory: &str) -> Option<Vec<LocationConfigEntry>> {
        None
    }
    fn agent_list(&self, _directory: &str) -> Option<Vec<RawAgentInfo>> {
        None
    }
    fn command_list(&self, _directory: &str) -> Option<Vec<Value>> {
        None
    }
    fn reference_list(&self, _directory: &str) -> Option<Vec<Value>> {
        None
    }
    fn provider_list(&self, _directory: &str) -> Option<Vec<RawProviderInfo>> {
        None
    }
    fn model_list(&self, _directory: &str) -> Option<Vec<RawModelInfo>> {
        None
    }
    fn mcp_server_list(&self, _directory: &str) -> Option<Vec<LocationMcpServer>> {
        None
    }
    fn mcp_resource_list(&self, _directory: &str) -> Option<Vec<LocationMcpResource>> {
        None
    }
    fn vcs_info(&self, _directory: &str) -> Option<LocationVcsBranch> {
        None
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct EmptyLocationDataSource;

impl LocationDataSource for EmptyLocationDataSource {}

/// Persistence adapter for workspace-scoped VCS, project metadata, and project icon caches.
pub trait ChildStorePersistence: Send + Sync {
    fn open_vcs(&self, target: &PersistTarget) -> Option<VcsState>;
    fn open_project_meta(&self, target: &PersistTarget) -> Option<ProjectState>;
    fn save_project_meta(&self, target: &PersistTarget, state: &ProjectState);
    fn open_icon(&self, target: &PersistTarget) -> Option<IconState>;
    fn save_icon(&self, target: &PersistTarget, state: &IconState);
}

#[derive(Default)]
pub struct MemoryChildStorePersistence {
    vcs: Mutex<HashMap<String, VcsState>>,
    meta: Mutex<HashMap<String, ProjectState>>,
    icon: Mutex<HashMap<String, IconState>>,
}

impl MemoryChildStorePersistence {
    pub fn new() -> Self {
        Self::default()
    }

    fn key(target: &PersistTarget) -> String {
        format!(
            "{}:{}",
            target.storage.as_deref().unwrap_or("default"),
            target.key
        )
    }
}

impl ChildStorePersistence for MemoryChildStorePersistence {
    fn open_vcs(&self, target: &PersistTarget) -> Option<VcsState> {
        let key = Self::key(target);
        let mut map = self.vcs.lock().unwrap();
        Some(map.entry(key).or_default().clone())
    }

    fn open_project_meta(&self, target: &PersistTarget) -> Option<ProjectState> {
        let key = Self::key(target);
        let mut map = self.meta.lock().unwrap();
        Some(map.entry(key).or_default().clone())
    }

    fn save_project_meta(&self, target: &PersistTarget, state: &ProjectState) {
        self.meta
            .lock()
            .unwrap()
            .insert(Self::key(target), state.clone());
    }

    fn open_icon(&self, target: &PersistTarget) -> Option<IconState> {
        let key = Self::key(target);
        let mut map = self.icon.lock().unwrap();
        Some(map.entry(key).or_default().clone())
    }

    fn save_icon(&self, target: &PersistTarget, state: &IconState) {
        self.icon
            .lock()
            .unwrap()
            .insert(Self::key(target), state.clone());
    }
}

#[derive(Clone, Debug, Default)]
struct LspQueryState {
    is_success: bool,
    data: Vec<LspStatus>,
}

/// Handle for a directory's registered LSP query (`useQuery` in `child-store.ts`).
#[derive(Clone)]
pub struct LspQueryRegistration {
    pub query_key: (String, &'static str),
    enabled: Arc<dyn Fn() -> bool + Send + Sync>,
    state: Arc<Mutex<LspQueryState>>,
}

impl LspQueryRegistration {
    pub fn enabled(&self) -> bool {
        (self.enabled)()
    }

    pub fn is_success(&self) -> bool {
        self.state.lock().unwrap().is_success
    }

    pub fn data(&self) -> Vec<LspStatus> {
        self.state.lock().unwrap().data.clone()
    }

    pub fn set_result(&self, data: Vec<LspStatus>) {
        let mut state = self.state.lock().unwrap();
        state.is_success = true;
        state.data = data;
    }
}

#[derive(Clone, Debug)]
struct ChildMutableState {
    project: String,
    project_meta: Option<ProjectMeta>,
    initial_meta: Option<ProjectMeta>,
    icon: Option<String>,
    initial_icon: Option<String>,
    status: SyncStatus,
    cached_vcs: Option<VcsInfo>,
}

/// Live handle to one directory's child store (`[Store<State>, SetStoreFunction<State>]`).
#[derive(Clone)]
pub struct ChildStoreHandle {
    directory: String,
    mutable: Arc<Mutex<ChildMutableState>>,
    instance_queries_enabled: Arc<AtomicBool>,
    lsp_query: LspQueryRegistration,
    data: Arc<dyn LocationDataSource>,
    global_home: String,
}

impl ChildStoreHandle {
    pub fn empty(directory: impl Into<String>) -> Self {
        let dir = directory.into();
        let key = directory_key(&dir);
        let enabled_flag = Arc::new(AtomicBool::new(false));
        let enabled_ref = Arc::clone(&enabled_flag);
        Self {
            directory: dir,
            mutable: Arc::new(Mutex::new(ChildMutableState {
                project: String::new(),
                project_meta: None,
                initial_meta: None,
                icon: None,
                initial_icon: None,
                status: SyncStatus::Loading,
                cached_vcs: None,
            })),
            instance_queries_enabled: enabled_flag,
            lsp_query: LspQueryRegistration {
                query_key: (key, "lsp"),
                enabled: Arc::new(move || enabled_ref.load(Ordering::SeqCst)),
                state: Arc::new(Mutex::new(LspQueryState::default())),
            },
            data: Arc::new(EmptyLocationDataSource),
            global_home: String::new(),
        }
    }

    pub fn directory(&self) -> &str {
        &self.directory
    }

    pub fn status(&self) -> SyncStatus {
        self.mutable.lock().unwrap().status
    }

    pub fn set_status(&self, status: SyncStatus) {
        self.mutable.lock().unwrap().status = status;
    }

    pub fn project(&self) -> String {
        self.mutable.lock().unwrap().project.clone()
    }

    pub fn set_project(&self, project: impl Into<String>) {
        self.mutable.lock().unwrap().project = project.into();
    }

    pub fn project_meta(&self) -> Option<ProjectMeta> {
        self.mutable.lock().unwrap().project_meta.clone()
    }

    pub fn set_project_meta(&self, meta: Option<ProjectMeta>) {
        self.mutable.lock().unwrap().project_meta = meta;
    }

    pub fn icon(&self) -> Option<String> {
        self.mutable.lock().unwrap().icon.clone()
    }

    pub fn set_icon(&self, icon: Option<String>) {
        self.mutable.lock().unwrap().icon = icon;
    }

    pub fn provider_ready(&self) -> bool {
        self.data.provider_list(&self.directory).is_some()
            && self.data.model_list(&self.directory).is_some()
    }

    pub fn provider(&self) -> ProviderListResponse {
        let Some(providers) = self.data.provider_list(&self.directory) else {
            return ProviderListResponse::default();
        };
        let Some(models) = self.data.model_list(&self.directory) else {
            return ProviderListResponse::default();
        };
        normalize_provider_list(ProviderListInput::Raw(providers), Some(&models))
    }

    pub fn config(&self) -> Config {
        let mut merged = Config::new();
        if let Some(entries) = self.data.config_list(&self.directory) {
            for entry in entries {
                if entry.is_document {
                    merged.extend(entry.info);
                }
            }
        }
        merged
    }

    pub fn path(&self) -> Path {
        let location = self.data.info(&self.directory);
        Path {
            state: String::new(),
            config: String::new(),
            worktree: location
                .as_ref()
                .map(|loc| loc.project_directory.clone())
                .unwrap_or_default(),
            directory: location
                .map(|loc| loc.directory)
                .unwrap_or_else(|| self.directory.clone()),
            home: self.global_home.clone(),
        }
    }

    pub fn agent(&self) -> Vec<Agent> {
        let raw = self.data.agent_list(&self.directory).unwrap_or_default();
        normalize_agent_list(AgentListInput::Raw(raw))
    }

    pub fn command(&self) -> Vec<Value> {
        self.data.command_list(&self.directory).unwrap_or_default()
    }

    pub fn reference(&self) -> Vec<Value> {
        self.data
            .reference_list(&self.directory)
            .unwrap_or_default()
    }

    pub fn mcp_ready(&self) -> bool {
        self.data.mcp_server_list(&self.directory).is_some()
    }

    pub fn mcp(&self) -> BTreeMap<String, Value> {
        self.data
            .mcp_server_list(&self.directory)
            .unwrap_or_default()
            .into_iter()
            .map(|server| (server.name, server.status))
            .collect()
    }

    pub fn mcp_resource(&self) -> BTreeMap<String, Value> {
        self.data
            .mcp_resource_list(&self.directory)
            .unwrap_or_default()
            .into_iter()
            .map(|res| (format!("{}:{}", res.server, res.uri), res.value))
            .collect()
    }

    pub fn lsp_ready(&self) -> bool {
        self.instance_queries_enabled.load(Ordering::SeqCst) && self.lsp_query.is_success()
    }

    pub fn lsp(&self) -> Vec<LspStatus> {
        if self.lsp_query.is_success() {
            self.lsp_query.data()
        } else {
            Vec::new()
        }
    }

    pub fn lsp_query(&self) -> &LspQueryRegistration {
        &self.lsp_query
    }

    pub fn vcs(&self) -> Option<VcsInfo> {
        if let Some(vcs) = self.data.vcs_info(&self.directory) {
            return Some(VcsInfo {
                branch: vcs.current,
                default_branch: vcs.default,
            });
        }
        self.mutable.lock().unwrap().cached_vcs.clone()
    }

    pub fn snapshot(&self) -> State {
        let (project, project_meta, icon, status) = {
            let state = self.mutable.lock().unwrap();
            (
                state.project.clone(),
                state.project_meta.clone(),
                state.icon.clone(),
                state.status,
            )
        };
        State {
            status,
            agent: self.agent(),
            command: self.command(),
            reference: self.reference(),
            project,
            project_meta,
            icon,
            provider_ready: self.provider_ready(),
            provider: self.provider(),
            config: self.config(),
            path: self.path(),
            mcp_ready: self.mcp_ready(),
            mcp: self.mcp(),
            mcp_resource: self.mcp_resource(),
            lsp_ready: self.lsp_ready(),
            lsp: self.lsp(),
            vcs: self.vcs(),
        }
    }
}

pub struct ChildStoreManagerInput {
    pub root_owner_id: u64,
    pub connected: ConnectedFn,
    pub scope: ServerScope,
    pub persist: Arc<dyn ChildStorePersistence>,
    pub is_booting: DirPredicateFn,
    pub is_loading_sessions: DirPredicateFn,
    pub on_bootstrap: DirCallbackFn,
    pub on_mcp: McpCallbackFn,
    pub on_dispose: DirCallbackFn,
    pub translate: TranslateFn,
    pub data: Arc<dyn LocationDataSource>,
    pub global_path: Path,
    pub now: Option<ClockFn>,
    pub on_query_registered: Option<QueryRegisteredFn>,
}

struct MetaCacheEntry {
    target: PersistTarget,
    cache: MetaCache,
}

struct IconCacheEntry {
    target: PersistTarget,
    cache: IconCache,
}

#[derive(Default)]
struct ManagerState {
    children: HashMap<DirectoryKey, ChildStoreHandle>,
    meta_cache: HashMap<DirectoryKey, MetaCacheEntry>,
    icon_cache: HashMap<DirectoryKey, IconCacheEntry>,
    lifecycle: HashMap<DirectoryKey, DirState>,
    pins: HashMap<DirectoryKey, usize>,
    owner_pins: HashMap<u64, HashSet<DirectoryKey>>,
    disposers: HashMap<DirectoryKey, DisposerFn>,
    mcp_directories: HashSet<DirectoryKey>,
    active_directories: HashSet<DirectoryKey>,
    activation_toggles: HashMap<DirectoryKey, Arc<AtomicBool>>,
}

struct ChildStoreManagerInner {
    input: ChildStoreManagerInput,
    now: ClockFn,
    state: Mutex<ManagerState>,
    sweep_task: Mutex<Option<JoinHandle<()>>>,
}

#[derive(Clone)]
pub struct ChildStoreManager {
    inner: Arc<ChildStoreManagerInner>,
}

impl ChildStoreManager {
    fn mark_key(&self, key: &str) {
        if key.is_empty() {
            return;
        }
        let now = (self.inner.now)();
        self.inner
            .state
            .lock()
            .unwrap()
            .lifecycle
            .insert(key.to_string(), DirState { last_access_at: now });
        self.run_eviction(Some(key));
    }

    pub fn mark(&self, directory: &str) {
        let key = directory_key(directory);
        self.mark_key(&key);
    }

    pub fn pin(&self, directory: &str) {
        let key = directory_key(directory);
        if key.is_empty() {
            return;
        }
        {
            let mut state = self.inner.state.lock().unwrap();
            let count = state.pins.get(&key).copied().unwrap_or(0) + 1;
            state.pins.insert(key.clone(), count);
        }
        self.mark_key(&key);
    }

    pub fn unpin(&self, directory: &str) {
        let key = directory_key(directory);
        if key.is_empty() {
            return;
        }
        let should_evict = {
            let mut state = self.inner.state.lock().unwrap();
            let current = state.pins.get(&key).copied().unwrap_or(0);
            if current > 1 {
                state.pins.insert(key, current - 1);
                false
            } else {
                state.pins.remove(&key);
                true
            }
        };
        if should_evict {
            self.run_eviction(None);
        }
    }

    pub fn pinned(&self, directory: &str) -> bool {
        let key = directory_key(directory);
        self.inner
            .state
            .lock()
            .unwrap()
            .pins
            .get(&key)
            .copied()
            .unwrap_or(0)
            > 0
    }

    fn pin_for_owner(&self, owner_id: u64, key: &str) {
        if owner_id == self.inner.input.root_owner_id {
            return;
        }
        let already_pinned = {
            let mut state = self.inner.state.lock().unwrap();
            let entry = state.owner_pins.entry(owner_id).or_default();
            !entry.insert(key.to_string())
        };
        if !already_pinned {
            self.pin(key);
        }
    }

    /// Releases all directory pins held by a non-root owner scope (mirrors `onCleanup`).
    pub fn release_owner(&self, owner_id: u64) {
        let dirs: Vec<DirectoryKey> = {
            let mut state = self.inner.state.lock().unwrap();
            state
                .owner_pins
                .remove(&owner_id)
                .map(|set| set.into_iter().collect())
                .unwrap_or_default()
        };
        for dir in dirs {
            self.unpin(&dir);
        }
    }

    pub fn dispose_directory(&self, directory: &str) -> bool {
        let key = directory_key(directory);
        let (has_store, is_pinned) = {
            let state = self.inner.state.lock().unwrap();
            (
                state.children.contains_key(&key),
                state.pins.get(&key).copied().unwrap_or(0) > 0,
            )
        };

        let booting = (self.inner.input.is_booting)(&key);
        let loading_sessions = (self.inner.input.is_loading_sessions)(&key);

        if !can_dispose_directory(&DisposeCheck {
            directory: key.clone(),
            has_store,
            pinned: is_pinned,
            booting,
            loading_sessions,
        }) {
            return false;
        }

        let disposer = {
            let mut state = self.inner.state.lock().unwrap();
            if !state.children.contains_key(&key) || state.pins.get(&key).copied().unwrap_or(0) > 0
            {
                return false;
            }
            state.meta_cache.remove(&key);
            state.icon_cache.remove(&key);
            state.lifecycle.remove(&key);
            state.mcp_directories.remove(&key);
            state.active_directories.remove(&key);
            state.activation_toggles.remove(&key);
            state.children.remove(&key);
            state.disposers.remove(&key)
        };

        if let Some(dispose) = disposer {
            dispose();
        }
        (self.inner.input.on_dispose)(&key);
        true
    }

    fn run_eviction(&self, skip: Option<&str>) {
        let (stores, lifecycle, pins) = {
            let state = self.inner.state.lock().unwrap();
            if state.children.is_empty() {
                return;
            }
            let stores: Vec<String> = state.children.keys().cloned().collect();
            let pins: HashSet<String> = stores
                .iter()
                .filter(|dir| state.pins.get(*dir).copied().unwrap_or(0) > 0)
                .cloned()
                .collect();
            (stores, state.lifecycle.clone(), pins)
        };

        let list: Vec<String> = pick_directories_to_evict(&EvictPlan {
            stores,
            state: lifecycle,
            pins,
            max: MAX_DIR_STORES,
            ttl: DIR_IDLE_TTL_MS,
            now: (self.inner.now)(),
        })
        .into_iter()
        .filter(|directory| skip.is_none_or(|s| directory != s))
        .collect();

        for directory in list {
            let _ = self.dispose_directory(&directory_key(&directory));
        }
    }

    pub fn sweep(&self) {
        self.run_eviction(None);
    }

    pub fn has_child(&self, directory: &str) -> bool {
        let key = directory_key(directory);
        self.inner.state.lock().unwrap().children.contains_key(&key)
    }

    pub fn get_child(&self, directory: &str) -> Option<ChildStoreHandle> {
        let key = directory_key(directory);
        self.inner.state.lock().unwrap().children.get(&key).cloned()
    }

    pub fn insert_child(&self, directory: &str, handle: ChildStoreHandle) {
        let key = directory_key(directory);
        self.inner
            .state
            .lock()
            .unwrap()
            .children
            .insert(key, handle);
    }

    pub fn child_keys(&self) -> Vec<DirectoryKey> {
        self.inner
            .state
            .lock()
            .unwrap()
            .children
            .keys()
            .cloned()
            .collect()
    }

    pub fn ensure_child(&self, directory: &str) -> Result<ChildStoreHandle, String> {
        let key = directory_key(directory);
        let existing = self.inner.state.lock().unwrap().children.get(&key).cloned();

        if existing.is_none() {
            let vcs_target = Persist::server_workspace(&self.inner.input.scope, directory, "vcs");
            let vcs = self
                .inner
                .input
                .persist
                .open_vcs(&vcs_target)
                .ok_or_else(|| {
                    (self.inner.input.translate)("error.childStore.persistedCacheCreateFailed")
                })?;

            let meta_target =
                Persist::server_workspace(&self.inner.input.scope, directory, "project");
            let meta = self
                .inner
                .input
                .persist
                .open_project_meta(&meta_target)
                .ok_or_else(|| {
                    (self.inner.input.translate)(
                        "error.childStore.persistedProjectMetadataCreateFailed",
                    )
                })?;

            let icon_target = Persist::server_workspace(&self.inner.input.scope, directory, "icon");
            let icon = self
                .inner
                .input
                .persist
                .open_icon(&icon_target)
                .ok_or_else(|| {
                    (self.inner.input.translate)(
                        "error.childStore.persistedProjectIconCreateFailed",
                    )
                })?;

            let initial_meta = meta.value.clone();
            let initial_icon = icon.value.clone();
            let cached_vcs = vcs.value.map(|v| VcsInfo {
                branch: v.branch,
                default_branch: v.default_branch,
            });

            let instance_queries_enabled = Arc::new(AtomicBool::new(false));
            let connected = Arc::clone(&self.inner.input.connected);
            let enabled_flag = Arc::clone(&instance_queries_enabled);
            let lsp_query = LspQueryRegistration {
                query_key: (key.clone(), "lsp"),
                enabled: Arc::new(move || connected() && enabled_flag.load(Ordering::SeqCst)),
                state: Arc::new(Mutex::new(LspQueryState::default())),
            };

            let handle = ChildStoreHandle {
                directory: directory.to_string(),
                mutable: Arc::new(Mutex::new(ChildMutableState {
                    project: String::new(),
                    project_meta: initial_meta.clone(),
                    initial_meta,
                    icon: initial_icon.clone(),
                    initial_icon,
                    status: SyncStatus::Loading,
                    cached_vcs,
                })),
                instance_queries_enabled: Arc::clone(&instance_queries_enabled),
                lsp_query: lsp_query.clone(),
                data: Arc::clone(&self.inner.input.data),
                global_home: self.inner.input.global_path.home.clone(),
            };

            let inserted = {
                let mut state = self.inner.state.lock().unwrap();
                if state.children.contains_key(&key) {
                    false
                } else {
                    state.meta_cache.insert(
                        key.clone(),
                        MetaCacheEntry {
                            target: meta_target,
                            cache: MetaCache {
                                store: meta,
                                ready: true,
                            },
                        },
                    );
                    state.icon_cache.insert(
                        key.clone(),
                        IconCacheEntry {
                            target: icon_target,
                            cache: IconCache {
                                store: icon,
                                ready: true,
                            },
                        },
                    );
                    state.children.insert(key.clone(), handle);
                    state
                        .activation_toggles
                        .insert(key.clone(), instance_queries_enabled);
                    true
                }
            };

            if inserted && let Some(ref on_query) = self.inner.input.on_query_registered {
                on_query(lsp_query);
            }
        }

        self.mark_key(&key);
        self.inner
            .state
            .lock()
            .unwrap()
            .children
            .get(&key)
            .cloned()
            .ok_or_else(|| (self.inner.input.translate)("error.childStore.storeCreateFailed"))
    }

    /// Applies an asynchronously hydrated VCS entry when the child store has no VCS yet.
    pub fn apply_hydrated_vcs(&self, directory: &str, cached: VcsBranchInfo) {
        if cached.branch.as_deref().is_none_or(str::is_empty) {
            return;
        }
        let Some(handle) = self.get_child(directory) else {
            return;
        };
        let mut mutable = handle.mutable.lock().unwrap();
        if mutable.cached_vcs.is_none() {
            mutable.cached_vcs = Some(VcsInfo {
                branch: cached.branch,
                default_branch: cached.default_branch,
            });
        }
    }

    /// Applies an asynchronously hydrated project metadata entry if unchanged since creation.
    pub fn apply_hydrated_project_meta(&self, directory: &str, value: Option<ProjectMeta>) {
        let Some(handle) = self.get_child(directory) else {
            return;
        };
        let mut mutable = handle.mutable.lock().unwrap();
        if mutable.project_meta == mutable.initial_meta {
            mutable.project_meta = value;
        }
    }

    /// Applies an asynchronously hydrated project icon if unchanged since creation.
    pub fn apply_hydrated_icon(&self, directory: &str, value: Option<String>) {
        let Some(handle) = self.get_child(directory) else {
            return;
        };
        let mut mutable = handle.mutable.lock().unwrap();
        if mutable.icon == mutable.initial_icon {
            mutable.icon = value;
        }
    }

    pub fn child(
        &self,
        directory: &str,
        options: ChildOptions,
    ) -> Result<ChildStoreHandle, String> {
        self.child_for_owner(self.inner.input.root_owner_id, directory, options)
    }

    pub fn child_for_owner(
        &self,
        owner_id: u64,
        directory: &str,
        options: ChildOptions,
    ) -> Result<ChildStoreHandle, String> {
        let key = directory_key(directory);
        let child_store = self.ensure_child(directory)?;
        self.pin_for_owner(owner_id, &key);

        if options.mcp == Some(true) {
            self.enable_mcp(directory, &key, &child_store);
        }

        let should_bootstrap = options.bootstrap.unwrap_or(true);
        if should_bootstrap {
            self.activate(&key);
        }

        if should_bootstrap && child_store.status() == SyncStatus::Loading {
            (self.inner.input.on_bootstrap)(directory);
        }

        Ok(child_store)
    }

    fn enable_mcp(&self, directory: &str, key: &str, child_store: &ChildStoreHandle) {
        let newly_enabled = {
            let mut state = self.inner.state.lock().unwrap();
            state.mcp_directories.insert(key.to_string())
        };
        if !newly_enabled {
            return;
        }
        if child_store.status() != SyncStatus::Loading {
            (self.inner.input.on_mcp)(directory, child_store);
        }
    }

    /// Passive project metadata reads must not initialize the directory.
    /// A real directory access enables these queries once for the store lifetime.
    fn activate(&self, key: &str) {
        let toggle = {
            let mut state = self.inner.state.lock().unwrap();
            if !state.active_directories.insert(key.to_string()) {
                return;
            }
            state.activation_toggles.get(key).cloned()
        };
        if let Some(flag) = toggle {
            flag.store(true, Ordering::SeqCst);
        }
    }

    pub fn mcp(&self, directory: &str) -> bool {
        let key = directory_key(directory);
        self.inner
            .state
            .lock()
            .unwrap()
            .mcp_directories
            .contains(&key)
    }

    pub fn active(&self, directory: &str) -> bool {
        let key = directory_key(directory);
        self.inner
            .state
            .lock()
            .unwrap()
            .active_directories
            .contains(&key)
    }

    pub fn disable_mcp(&self, directory: &str) {
        let key = directory_key(directory);
        self.inner
            .state
            .lock()
            .unwrap()
            .mcp_directories
            .remove(&key);
    }

    pub fn project_meta(&self, directory: &str, patch: ProjectMeta) -> Result<(), String> {
        let key = directory_key(directory);
        let store = self.ensure_child(directory)?;

        let previous = store.project_meta().unwrap_or_default();
        let icon = match patch.icon {
            Some(patch_icon) => {
                let prev_icon = previous.icon.unwrap_or_default();
                Some(ProjectIconMeta {
                    override_icon: patch_icon.override_icon.or(prev_icon.override_icon),
                    color: patch_icon.color.or(prev_icon.color),
                })
            }
            None => previous.icon,
        };
        let commands = match patch.commands {
            Some(patch_commands) => {
                let prev_commands = previous.commands.unwrap_or_default();
                Some(ProjectCommandsMeta {
                    start: patch_commands.start.or(prev_commands.start),
                })
            }
            None => previous.commands,
        };
        let next = ProjectMeta {
            name: patch.name.or(previous.name),
            icon,
            commands,
        };

        let target_and_state = {
            let mut state = self.inner.state.lock().unwrap();
            let Some(cached) = state.meta_cache.get_mut(&key) else {
                return Ok(());
            };
            cached.cache.store.value = Some(next.clone());
            (cached.target.clone(), cached.cache.store.clone())
        };

        self.inner
            .input
            .persist
            .save_project_meta(&target_and_state.0, &target_and_state.1);
        store.set_project_meta(Some(next));
        Ok(())
    }

    pub fn project_icon(&self, directory: &str, value: Option<String>) -> Result<(), String> {
        let key = directory_key(directory);
        let store = self.ensure_child(directory)?;
        if store.icon() == value {
            return Ok(());
        }

        let target_and_state = {
            let mut state = self.inner.state.lock().unwrap();
            let Some(cached) = state.icon_cache.get_mut(&key) else {
                return Ok(());
            };
            cached.cache.store.value = value.clone();
            (cached.target.clone(), cached.cache.store.clone())
        };

        self.inner
            .input
            .persist
            .save_icon(&target_and_state.0, &target_and_state.1);
        store.set_icon(value);
        Ok(())
    }

    pub fn dispose(&self) {
        if let Some(handle) = self.inner.sweep_task.lock().unwrap().take() {
            handle.abort();
        }
        let disposers: Vec<DisposerFn> = {
            let mut state = self.inner.state.lock().unwrap();
            state.disposers.drain().map(|(_, f)| f).collect()
        };
        for dispose in disposers {
            dispose();
        }
    }
}

pub fn create_child_store_manager(input: ChildStoreManagerInput) -> ChildStoreManager {
    let now = input
        .now
        .clone()
        .unwrap_or_else(|| Arc::new(system_now_ms));
    let inner = Arc::new(ChildStoreManagerInner {
        input,
        now,
        state: Mutex::new(ManagerState::default()),
        sweep_task: Mutex::new(None),
    });

    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        let weak: Weak<ChildStoreManagerInner> = Arc::downgrade(&inner);
        let period_ms = DIR_IDLE_TTL_MS.min(60_000);
        let task = handle.spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(period_ms)).await;
                let Some(upgraded) = weak.upgrade() else {
                    break;
                };
                let manager = ChildStoreManager { inner: upgraded };
                manager.sweep();
            }
        });
        *inner.sweep_task.lock().unwrap() = Some(task);
    }

    ChildStoreManager { inner }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Harness {
        manager: ChildStoreManager,
        bootstraps: Arc<Mutex<Vec<String>>>,
        mcp_loads: Arc<Mutex<Vec<String>>>,
        disposed: Arc<Mutex<Vec<String>>>,
        queries: Arc<Mutex<Vec<LspQueryRegistration>>>,
    }

    fn setup(connected: Option<ConnectedFn>, now: Option<ClockFn>) -> Harness {
        let bootstraps = Arc::new(Mutex::new(Vec::<String>::new()));
        let mcp_loads = Arc::new(Mutex::new(Vec::<String>::new()));
        let disposed = Arc::new(Mutex::new(Vec::<String>::new()));
        let queries = Arc::new(Mutex::new(Vec::<LspQueryRegistration>::new()));

        let bootstraps_ref = Arc::clone(&bootstraps);
        let mcp_loads_ref = Arc::clone(&mcp_loads);
        let disposed_ref = Arc::clone(&disposed);
        let queries_ref = Arc::clone(&queries);

        let manager = create_child_store_manager(ChildStoreManagerInput {
            root_owner_id: 0,
            connected: connected.unwrap_or_else(|| Arc::new(|| true)),
            scope: ServerScope::local(),
            persist: Arc::new(MemoryChildStorePersistence::new()),
            is_booting: Arc::new(|_| false),
            is_loading_sessions: Arc::new(|_| false),
            on_bootstrap: Arc::new(move |dir| {
                bootstraps_ref.lock().unwrap().push(dir.to_string());
            }),
            on_mcp: Arc::new(move |dir, _| {
                mcp_loads_ref.lock().unwrap().push(dir.to_string());
            }),
            on_dispose: Arc::new(move |dir| {
                disposed_ref.lock().unwrap().push(dir.to_string());
            }),
            translate: Arc::new(|key| key.to_string()),
            data: Arc::new(EmptyLocationDataSource),
            global_path: Path::default(),
            now,
            on_query_registered: Some(Arc::new(move |query| {
                queries_ref.lock().unwrap().push(query);
            })),
        });

        Harness {
            manager,
            bootstraps,
            mcp_loads,
            disposed,
            queries,
        }
    }

    #[test]
    fn does_not_evict_the_active_directory_during_mark() {
        let h = setup(None, None);

        for index in 0..30 {
            let directory = format!("/pinned-{index}");
            h.manager
                .insert_child(&directory, ChildStoreHandle::empty(&directory));
            h.manager.pin(&directory);
        }

        h.manager
            .insert_child("/active", ChildStoreHandle::empty("/active"));
        h.manager.mark("/active");

        assert!(h.manager.has_child("/active"));
        h.manager.dispose();
    }

    #[test]
    fn starts_new_child_stores_as_loading_and_bootstraps_them_on_first_access() {
        let h = setup(None, None);

        let store = h.manager.child("/project", ChildOptions::default()).unwrap();

        assert_eq!(store.status(), SyncStatus::Loading);
        assert_eq!(*h.bootstraps.lock().unwrap(), vec!["/project".to_string()]);
        h.manager.dispose();
    }

    #[test]
    fn provides_the_requested_directory_while_the_path_query_is_pending() {
        let h = setup(None, None);

        let store = h
            .manager
            .child(
                "/project",
                ChildOptions {
                    bootstrap: Some(false),
                    mcp: None,
                },
            )
            .unwrap();

        assert_eq!(store.path().directory, "/project");
        assert_eq!(store.path().worktree, "");
        h.manager.dispose();
    }

    #[test]
    fn syncs_mcp_only_when_requested_for_the_directory() {
        let h = setup(None, None);

        let store = h
            .manager
            .child(
                "/project",
                ChildOptions {
                    bootstrap: Some(false),
                    mcp: None,
                },
            )
            .unwrap();
        assert_eq!(h.queries.lock().unwrap().len(), 1);

        store.set_status(SyncStatus::Complete);
        h.manager
            .child(
                "/project",
                ChildOptions {
                    bootstrap: Some(false),
                    mcp: Some(true),
                },
            )
            .unwrap();
        assert_eq!(*h.mcp_loads.lock().unwrap(), vec!["/project".to_string()]);
        assert!(h.manager.mcp("/project"));

        h.manager.disable_mcp("/project");
        assert!(!h.manager.mcp("/project"));
        h.manager.dispose();
    }

    #[test]
    fn keeps_non_bootstrapping_children_passive_until_a_real_directory_access() {
        let h = setup(None, None);

        let store = h
            .manager
            .child(
                "/project",
                ChildOptions {
                    bootstrap: Some(false),
                    mcp: None,
                },
            )
            .unwrap();

        assert_eq!(h.queries.lock().unwrap().len(), 1);
        assert!(!h.queries.lock().unwrap()[0].enabled());
        assert_eq!(store.path().directory, "/project");
        assert!(!store.provider_ready());
        assert!(!store.lsp_ready());
        assert!(h.bootstraps.lock().unwrap().is_empty());

        h.manager.child("/project", ChildOptions::default()).unwrap();
        assert!(h.queries.lock().unwrap()[0].enabled());
        assert_eq!(*h.bootstraps.lock().unwrap(), vec!["/project".to_string()]);

        h.manager
            .child(
                "/project",
                ChildOptions {
                    bootstrap: Some(false),
                    mcp: None,
                },
            )
            .unwrap();
        assert!(h.queries.lock().unwrap()[0].enabled());
        h.manager.dispose();
    }

    #[test]
    fn does_not_enable_location_queries_before_the_event_handshake() {
        let connected = Arc::new(AtomicBool::new(false));
        let connected_ref = Arc::clone(&connected);
        let h = setup(
            Some(Arc::new(move || connected_ref.load(Ordering::SeqCst))),
            None,
        );

        h.manager
            .child("/handshake", ChildOptions::default())
            .unwrap();
        assert!(!h.queries.lock().unwrap()[0].enabled());

        connected.store(true, Ordering::SeqCst);
        assert!(h.queries.lock().unwrap()[0].enabled());
        h.manager.dispose();
    }

    #[test]
    fn sweeps_an_unpinned_child_after_its_idle_deadline() {
        let now = Arc::new(Mutex::new(1_000u64));
        let now_ref = Arc::clone(&now);
        let h = setup(None, Some(Arc::new(move || *now_ref.lock().unwrap())));

        h.manager.ensure_child("/idle").unwrap();
        assert!(h.manager.has_child("/idle"));

        *now.lock().unwrap() += DIR_IDLE_TTL_MS + 1;
        h.manager.sweep();

        assert!(!h.manager.has_child("/idle"));
        assert_eq!(*h.disposed.lock().unwrap(), vec!["/idle".to_string()]);
        h.manager.dispose();
    }

    #[test]
    fn merges_project_meta_and_updates_project_icon_and_owner_pins() {
        let now = Arc::new(Mutex::new(1_000u64));
        let now_ref = Arc::clone(&now);
        let h = setup(None, Some(Arc::new(move || *now_ref.lock().unwrap())));

        let store = h
            .manager
            .child_for_owner(42, "/owned", ChildOptions::default())
            .unwrap();
        assert!(h.manager.pinned("/owned"));

        h.manager
            .project_meta(
                "/owned",
                ProjectMeta {
                    name: Some("Alpha".to_string()),
                    icon: Some(ProjectIconMeta {
                        override_icon: Some("rocket".to_string()),
                        color: None,
                    }),
                    commands: Some(ProjectCommandsMeta {
                        start: Some("cargo run".to_string()),
                    }),
                },
            )
            .unwrap();
        h.manager
            .project_meta(
                "/owned",
                ProjectMeta {
                    name: None,
                    icon: Some(ProjectIconMeta {
                        override_icon: None,
                        color: Some("orange".to_string()),
                    }),
                    commands: None,
                },
            )
            .unwrap();
        assert_eq!(
            store.project_meta(),
            Some(ProjectMeta {
                name: Some("Alpha".to_string()),
                icon: Some(ProjectIconMeta {
                    override_icon: Some("rocket".to_string()),
                    color: Some("orange".to_string()),
                }),
                commands: Some(ProjectCommandsMeta {
                    start: Some("cargo run".to_string()),
                }),
            })
        );

        h.manager
            .project_icon("/owned", Some("data:image/png;base64,AAA".to_string()))
            .unwrap();
        assert_eq!(
            store.icon().as_deref(),
            Some("data:image/png;base64,AAA")
        );

        // Pinned owner protects against idle sweep until released.
        *now.lock().unwrap() += DIR_IDLE_TTL_MS + 1;
        h.manager.sweep();
        assert!(h.manager.has_child("/owned"));

        h.manager.release_owner(42);
        assert!(!h.manager.pinned("/owned"));
        assert!(!h.manager.has_child("/owned"));
        h.manager.dispose();
    }
}
