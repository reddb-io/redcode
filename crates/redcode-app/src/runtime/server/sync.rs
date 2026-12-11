//! 1:1 port of `packages/app/src/runtime/server/sync.tsx`.
//!
//! Headless server sync context coordinating global bootstrap, per-directory child stores,
//! refresh queue, connection resync, worktree inventory, config reload, and MCP toggling
//! (Rule 6: no DOM/JSX).

use crate::runtime::i18n::language::LanguageContext;
use crate::runtime::server::client::{
    OpenCodeEvent, OpenCodeEventLocation, OpenCodeEventSource, ServerConnectionStatus, ServerSDK,
    UnsubscribeFn,
};
use crate::runtime::server::errors::{ServerErrorValue, format_server_error};
use crate::runtime::server::global_sync::bootstrap::{
    BootstrapLocationApi, BootstrapLocationOutput, BootstrapLspApi, BootstrapProjectApi,
    BootstrapQueryClient, GlobalStore, LspQuery, PathQuery, bootstrap_directory, bootstrap_global,
    load_lsp_query, load_path_query,
};
use crate::runtime::server::global_sync::child_store::{
    ChildStoreHandle, ChildStoreManager, ChildStoreManagerInput, ChildStorePersistence,
    EmptyLocationDataSource, LocationDataSource, MemoryChildStorePersistence,
    create_child_store_manager,
};
use crate::runtime::server::global_sync::mcp::{McpStatusKind, ToggleMcpInput, toggle_mcp};
use crate::runtime::server::global_sync::queue::{QueueInput, RefreshQueue, create_refresh_queue};
use crate::runtime::server::global_sync::types::{ChildOptions, ProjectMeta, SyncStatus};
use crate::runtime::server::global_sync::utils::{
    CurrentProject, ProjectInfoInput, directory_key, normalize_project_info, update_project_info,
};
use crate::runtime::server::scope::ServerScope;
use crate::runtime::server::server_sync::connection::{
    ConnectionSync, create_connection_sync, reconnect_order,
};
use crate::runtime::server::types::{LspStatus, Path, Project, WorktreeDirectory};
use crate::ui::context::i18n::{UiI18nParamValue, UiI18nParams};
use crate::util::path::get_filename;
use crate::util::retry::RetryError;
use crate::workspaces::inventory::{
    WorktreeInventory, WorktreeInventoryApi, create_worktree_inventory, with_worktree_inventory,
    worktree_inventory_key, worktree_inventory_view_key,
};
use crate::workspaces::path_key::PathKey;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type ConnectionStatusFn = Arc<dyn Fn() -> ServerConnectionStatus + Send + Sync>;
pub type ShowToastFn = Arc<dyn Fn(SyncToast) + Send + Sync>;
pub type OpenExternalFn = Arc<dyn Fn(&str) + Send + Sync>;
pub type ClockFn = Arc<dyn Fn() -> u64 + Send + Sync>;
pub type WorktreeUpdatedCallback = Box<dyn Fn(&str, &[WorktreeDirectory]) + Send + Sync>;
pub type SyncWorktreeInventory = WorktreeInventory<WorktreeApiAdapter, WorktreeUpdatedCallback>;

/// `Send + Sync` projection of [`ServerSDK`] carrying the surface `sync.tsx` uses
/// (`scope`, `event`, and reactive `connection.status`).
#[derive(Clone)]
pub struct ServerSyncSdk {
    pub scope: ServerScope,
    pub event: OpenCodeEventSource,
    pub connection_status: ConnectionStatusFn,
}

impl ServerSyncSdk {
    /// Extracts the `Send + Sync` event stream, scope, and shared connection status handle
    /// from an existing [`ServerSDK`].
    pub fn from_sdk(sdk: &ServerSDK) -> (Self, Arc<Mutex<ServerConnectionStatus>>) {
        let status = Arc::new(Mutex::new(sdk.connection().status));
        let status_reader = Arc::clone(&status);
        let handle = Self {
            scope: sdk.scope().clone(),
            event: sdk.event().clone(),
            connection_status: Arc::new(move || *status_reader.lock().unwrap()),
        };
        (handle, status)
    }

    pub fn scope(&self) -> &ServerScope {
        &self.scope
    }

    pub fn event(&self) -> &OpenCodeEventSource {
        &self.event
    }

    pub fn status(&self) -> ServerConnectionStatus {
        (self.connection_status)()
    }
}

type SyncConnection = ConnectionSync<Box<dyn FnMut() + Send>, Box<dyn FnMut(bool) + Send>>;
type ViewCacheKey = (String, &'static str, Option<String>);
type BootingMap = Arc<Mutex<HashMap<String, broadcast::Sender<()>>>>;

fn system_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Query key matching `intelligenceSettingsKey` in `runtime/server/intelligence.ts`.
pub fn intelligence_settings_key(scope: &ServerScope) -> (String, &'static str, &'static str) {
    (scope.as_str().to_owned(), "intelligence", "settings")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncToastVariant {
    Default,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncToast {
    pub variant: SyncToastVariant,
    pub title: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerListItem {
    pub name: String,
    #[serde(rename = "integrationID", skip_serializing_if = "Option::is_none")]
    pub integration_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntegrationAuthMethod {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub has_form: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntegrationInfo {
    #[serde(default)]
    pub methods: Vec<IntegrationAuthMethod>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthConnectAttempt {
    pub url: String,
}

/// RPC surface of `serverSDK.api` consumed by `sync.tsx`.
pub trait ServerSyncApi: Send + Sync {
    fn location_get(
        &self,
        directory: Option<&str>,
    ) -> BoxFuture<Result<BootstrapLocationOutput, RetryError>>;

    fn lsp_status(&self, directory: &str) -> BoxFuture<Result<Vec<LspStatus>, RetryError>>;

    fn project_list(&self) -> BoxFuture<Result<Vec<ProjectInfoInput>, RetryError>>;

    fn worktree_list(&self, project_id: &str) -> BoxFuture<Result<Vec<WorktreeDirectory>, String>>;

    fn worktree_refresh(&self, project_id: &str) -> BoxFuture<Result<(), String>>;

    fn config_update(&self, patch: Value) -> BoxFuture<Result<(), String>>;

    fn mcp_connect(&self, directory: &str, server: &str) -> BoxFuture<Result<(), String>>;

    fn mcp_disconnect(&self, directory: &str, server: &str) -> BoxFuture<Result<(), String>>;

    fn mcp_list(&self, directory: &str) -> BoxFuture<Result<Vec<McpServerListItem>, String>>;

    fn integration_get(
        &self,
        directory: &str,
        integration_id: &str,
    ) -> BoxFuture<Result<Option<IntegrationInfo>, String>>;

    fn integration_oauth_connect(
        &self,
        directory: &str,
        integration_id: &str,
        method_id: &str,
    ) -> BoxFuture<Result<OAuthConnectAttempt, String>>;
}

/// Adapter exposing [`ServerSyncApi::location_get`] as [`BootstrapLocationApi`].
#[derive(Clone)]
pub struct LocationApiAdapter {
    api: Arc<dyn ServerSyncApi>,
}

impl BootstrapLocationApi for LocationApiAdapter {
    fn get(
        &self,
        directory: Option<&str>,
    ) -> impl Future<Output = Result<BootstrapLocationOutput, RetryError>> + Send {
        let api = Arc::clone(&self.api);
        let dir = directory.map(str::to_owned);
        async move { api.location_get(dir.as_deref()).await }
    }
}

/// Adapter exposing [`ServerSyncApi::project_list`] as [`BootstrapProjectApi`].
#[derive(Clone)]
pub struct ProjectApiAdapter {
    api: Arc<dyn ServerSyncApi>,
}

impl BootstrapProjectApi for ProjectApiAdapter {
    fn list(&self) -> impl Future<Output = Result<Vec<ProjectInfoInput>, RetryError>> + Send {
        let api = Arc::clone(&self.api);
        async move { api.project_list().await }
    }
}

/// Adapter exposing [`ServerSyncApi::lsp_status`] as [`BootstrapLspApi`].
#[derive(Clone)]
pub struct LspApiAdapter {
    api: Arc<dyn ServerSyncApi>,
}

impl BootstrapLspApi for LspApiAdapter {
    fn status(
        &self,
        directory: &str,
    ) -> impl Future<Output = Result<Vec<LspStatus>, RetryError>> + Send {
        let api = Arc::clone(&self.api);
        let dir = directory.to_owned();
        async move { api.lsp_status(&dir).await }
    }
}

/// Adapter exposing [`ServerSyncApi`] worktree operations as [`WorktreeInventoryApi`].
#[derive(Clone)]
pub struct WorktreeApiAdapter {
    api: Arc<dyn ServerSyncApi>,
}

impl WorktreeInventoryApi for WorktreeApiAdapter {
    type Error = String;

    fn list(
        &self,
        project_id: &str,
    ) -> impl Future<Output = Result<Vec<WorktreeDirectory>, Self::Error>> + Send {
        let api = Arc::clone(&self.api);
        let id = project_id.to_owned();
        async move { api.worktree_list(&id).await }
    }

    fn refresh(&self, project_id: &str) -> impl Future<Output = Result<(), Self::Error>> + Send {
        let api = Arc::clone(&self.api);
        let id = project_id.to_owned();
        async move { api.worktree_refresh(&id).await }
    }
}

/// Query-option builders returned by `makeQueryOptionsApi` (`QueryOptionsApi`).
#[derive(Clone)]
pub struct QueryOptionsApi {
    scope: ServerScope,
    location: Arc<LocationApiAdapter>,
    lsp: Arc<LspApiAdapter>,
}

impl QueryOptionsApi {
    pub fn new(scope: ServerScope, api: Arc<dyn ServerSyncApi>) -> Self {
        Self {
            scope,
            location: Arc::new(LocationApiAdapter {
                api: Arc::clone(&api),
            }),
            lsp: Arc::new(LspApiAdapter { api }),
        }
    }

    pub fn path(&self) -> PathQuery<'_, LocationApiAdapter> {
        load_path_query(&self.scope, None, self.location.as_ref())
    }

    pub fn lsp(&self, directory: &PathKey) -> LspQuery<'_, LspApiAdapter> {
        load_lsp_query(&self.scope, directory, self.lsp.as_ref())
    }
}

/// Location data adapter mirroring `Data["location"]` in `sync.tsx`.
pub trait ServerSyncData: LocationDataSource + Send + Sync {
    fn sync_location(&self, _directory: &str) -> BoxFuture<Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    fn evict_location(&self, _directory: &str) {}

    fn is_location_active(&self, _location: &OpenCodeEventLocation) -> bool {
        true
    }

    fn sync_commands(&self, _directory: &str) -> BoxFuture<Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    fn sync_mcp_servers(&self, _directory: &str) -> BoxFuture<Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    fn invalidate_mcp_servers(&self, _directory: &str) {}

    fn sync_mcp_resources(&self, _directory: &str) -> BoxFuture<Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    fn invalidate_mcp_resources(&self, _directory: &str) {}

    fn invalidate_config(&self) {}

    fn invalidate_provider(&self) {}

    fn sync_provider(&self) -> BoxFuture<Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    fn invalidate_model(&self) {}

    fn sync_model(&self) -> BoxFuture<Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NoopServerSyncData;

impl LocationDataSource for NoopServerSyncData {}
impl ServerSyncData for NoopServerSyncData {}

/// Invalidation record captured by [`SyncQueryClient`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryInvalidation {
    Scope {
        scope: String,
        refetch_none: bool,
    },
    IntelligenceSettings {
        key: (String, &'static str, &'static str),
        cancel_refetch: bool,
    },
}

#[derive(Default)]
struct SyncQueryClientInner {
    bootstrap: BootstrapQueryClient,
    project_views: HashMap<ViewCacheKey, Vec<Project>>,
    invalidations: Vec<QueryInvalidation>,
}

/// Headless query-cache facade coordinating worktree caches, view caches, and invalidations.
#[derive(Clone, Default)]
pub struct SyncQueryClient {
    inner: Arc<Mutex<SyncQueryClientInner>>,
}

impl SyncQueryClient {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_worktree_inventory(
        &self,
        key: (String, &'static str, String),
        items: Vec<WorktreeDirectory>,
    ) {
        self.inner
            .lock()
            .unwrap()
            .bootstrap
            .set_worktree_inventory(key, items);
    }

    pub fn bootstrap_snapshot(&self) -> BootstrapQueryClient {
        self.inner.lock().unwrap().bootstrap.clone()
    }

    pub fn set_project_view(&self, key: ViewCacheKey, projects: Vec<Project>) {
        self.inner
            .lock()
            .unwrap()
            .project_views
            .insert(key, projects);
    }

    pub fn get_project_view(&self, key: &ViewCacheKey) -> Option<Vec<Project>> {
        self.inner.lock().unwrap().project_views.get(key).cloned()
    }

    pub fn update_project_view<F>(&self, key: &ViewCacheKey, updater: F)
    where
        F: FnOnce(Vec<Project>) -> Vec<Project>,
    {
        let mut guard = self.inner.lock().unwrap();
        if let Some(existing) = guard.project_views.remove(key) {
            let next = updater(existing);
            guard.project_views.insert(key.clone(), next);
        }
    }

    pub fn invalidate_scope(&self, scope: &ServerScope) {
        self.inner
            .lock()
            .unwrap()
            .invalidations
            .push(QueryInvalidation::Scope {
                scope: scope.as_str().to_owned(),
                refetch_none: true,
            });
    }

    pub fn invalidate_intelligence_settings(&self, scope: &ServerScope) {
        self.inner
            .lock()
            .unwrap()
            .invalidations
            .push(QueryInvalidation::IntelligenceSettings {
                key: intelligence_settings_key(scope),
                cancel_refetch: false,
            });
    }

    pub fn invalidations(&self) -> Vec<QueryInvalidation> {
        self.inner.lock().unwrap().invalidations.clone()
    }
}

/// Inputs for [`create_server_sync_context`] / [`create_server_sync_context_inner`].
pub struct CreateServerSyncInput {
    /// Required reactive owner id (`getOwner()`). Passing `None` errors with
    /// `"ServerSync must be created within owner"`.
    pub owner_id: Option<u64>,
    pub server_sdk: ServerSyncSdk,
    pub api: Arc<dyn ServerSyncApi>,
    pub data: Arc<dyn ServerSyncData>,
    pub location_source: Option<Arc<dyn LocationDataSource>>,
    pub language: LanguageContext,
    pub persist: Option<Arc<dyn ChildStorePersistence>>,
    pub query_client: Option<SyncQueryClient>,
    pub show_toast: Option<ShowToastFn>,
    pub open_external: Option<OpenExternalFn>,
    pub now: Option<ClockFn>,
}

struct ServerSyncInner {
    server_sdk: ServerSyncSdk,
    api: Arc<dyn ServerSyncApi>,
    location_api: LocationApiAdapter,
    project_api: ProjectApiAdapter,
    data: Arc<dyn ServerSyncData>,
    language: LanguageContext,
    query_options: QueryOptionsApi,
    query_client: SyncQueryClient,
    store: Arc<Mutex<GlobalStore>>,
    path_pending: AtomicBool,
    path_data: Mutex<Option<Path>>,
    worktrees: SyncWorktreeInventory,
    booting: BootingMap,
    queue: OnceLock<RefreshQueue>,
    children: OnceLock<ChildStoreManager>,
    connection: Mutex<Option<SyncConnection>>,
    unsub: Mutex<Option<UnsubscribeFn>>,
    show_toast: ShowToastFn,
    open_external: OpenExternalFn,
    now: ClockFn,
}

struct BootingGuard {
    key: String,
    booting: BootingMap,
    children: ChildStoreManager,
}

impl Drop for BootingGuard {
    fn drop(&mut self) {
        if let Some(tx) = self.booting.lock().unwrap().remove(&self.key) {
            let _ = tx.send(());
        }
        self.children.unpin(&self.key);
    }
}

struct ReloadGuard {
    store: Arc<Mutex<GlobalStore>>,
}

impl Drop for ReloadGuard {
    fn drop(&mut self) {
        self.store.lock().unwrap().reload = None;
    }
}

fn format_language_error(language: &LanguageContext, err: &str) -> String {
    let lang = language.clone();
    let translator = move |key: &str, vars: Option<&BTreeMap<&str, String>>| -> String {
        let params = vars.map(|map| {
            map.iter()
                .map(|(&k, v)| (k.to_owned(), UiI18nParamValue::String(v.clone())))
                .collect::<UiI18nParams>()
        });
        lang.t(key, params.as_ref())
    };
    format_server_error(&ServerErrorValue::Text(err.to_owned()), Some(&translator), None)
}

fn parse_mcp_status(value: &Value) -> Option<McpStatusKind> {
    let raw = value
        .as_str()
        .or_else(|| value.as_object()?.get("status")?.as_str())?;
    match raw {
        "pending" => Some(McpStatusKind::Pending),
        "connected" => Some(McpStatusKind::Connected),
        "needs_auth" => Some(McpStatusKind::NeedsAuth),
        "disabled" => Some(McpStatusKind::Disabled),
        "failed" => Some(McpStatusKind::Failed),
        _ => None,
    }
}

impl ServerSyncInner {
    fn connected(&self) -> bool {
        self.server_sdk.status() == ServerConnectionStatus::Connected
    }

    fn paused(&self) -> bool {
        self.store.lock().unwrap().reload.is_some()
    }

    fn children(&self) -> &ChildStoreManager {
        self.children
            .get()
            .expect("ChildStoreManager initialized during construction")
    }

    fn queue(&self) -> &RefreshQueue {
        self.queue
            .get()
            .expect("RefreshQueue initialized during construction")
    }

    fn snapshot_global(&self) -> GlobalStore {
        let mut snapshot = self.store.lock().unwrap().clone();
        snapshot.path = if self.path_pending.load(Ordering::SeqCst) {
            Path::default()
        } else {
            self.path_data
                .lock()
                .unwrap()
                .clone()
                .unwrap_or(snapshot.path)
        };
        snapshot
    }

    async fn load_path(&self) -> Result<Path, RetryError> {
        if !self.connected() {
            return Ok(Path::default());
        }
        self.path_pending.store(true, Ordering::SeqCst);
        let result = self.query_options.path().fetch().await;
        self.path_pending.store(false, Ordering::SeqCst);
        if let Ok(ref path) = result {
            *self.path_data.lock().unwrap() = Some(path.clone());
            self.store.lock().unwrap().path = path.clone();
        }
        result
    }

    async fn bootstrap_refetch(&self) -> Option<u64> {
        if !self.connected() {
            return None;
        }
        let mut working = self.store.lock().unwrap().clone();
        let query_snapshot = self.query_client.bootstrap_snapshot();
        bootstrap_global(
            &self.location_api,
            &self.project_api,
            self.server_sdk.scope(),
            &mut working,
            &query_snapshot,
        )
        .await;
        {
            let mut store = self.store.lock().unwrap();
            store.path = working.path.clone();
            store.project = working.project;
        }
        *self.path_data.lock().unwrap() = Some(working.path);
        self.path_pending.store(false, Ordering::SeqCst);
        Some((self.now)())
    }

    fn spawn_bootstrap_refetch(self: &Arc<Self>) {
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let inner = Arc::clone(self);
            handle.spawn(async move {
                let _ = inner.bootstrap_refetch().await;
            });
        }
    }

    async fn bootstrap_instance(&self, directory: &str) {
        let key = directory_key(directory);
        if key.is_empty() {
            return;
        }

        let waiter = {
            let mut booting = self.booting.lock().unwrap();
            if let Some(tx) = booting.get(&key) {
                Some(tx.subscribe())
            } else {
                let (tx, _) = broadcast::channel(1);
                booting.insert(key.clone(), tx);
                None
            }
        };

        if let Some(mut rx) = waiter {
            let _ = rx.recv().await;
            return;
        }

        let children = self.children().clone();
        children.pin(&key);
        let _guard = BootingGuard {
            key: key.clone(),
            booting: Arc::clone(&self.booting),
            children: children.clone(),
        };

        let Ok(child) = children.ensure_child(directory) else {
            return;
        };

        let global_projects = self.store.lock().unwrap().project.clone();
        let mut state = child.snapshot();
        if state.status != SyncStatus::Complete {
            child.set_status(SyncStatus::Partial);
        }

        let dir_owned = directory.to_owned();
        let (sync_res, ()) = tokio::join!(
            self.data.sync_location(&dir_owned),
            bootstrap_directory(
                &dir_owned,
                &self.location_api,
                &mut state,
                &global_projects,
                |err| {
                    let mut params = UiI18nParams::new();
                    params.insert("project".to_owned(), UiI18nParamValue::String(err.project));
                    let title = self
                        .language
                        .t("toast.project.reloadFailed.title", Some(&params));
                    let description = format_language_error(&self.language, &err.error.message);
                    (self.show_toast)(SyncToast {
                        variant: SyncToastVariant::Error,
                        title,
                        description,
                    });
                },
            ),
        );

        let _ = sync_res;
        child.set_project(state.project);
        child.set_status(state.status);
    }

    fn apply_project_update(&self, update: CurrentProject) {
        let cached = self.worktrees.cached(&update.id);
        let mut store = self.store.lock().unwrap();
        for project in &mut store.project {
            if project.id == update.id {
                let updated = update_project_info(project, update.clone());
                *project = with_worktree_inventory(&updated, cached.as_deref());
            }
        }
    }

    fn handle_event(self: &Arc<Self>, event: &Arc<OpenCodeEvent>) {
        if let Some(conn) = self.connection.lock().unwrap().as_mut() {
            conn.handle_event(&event.r#type, Some(&event.data));
        }

        if event.r#type == "intelligence.settings.updated" {
            self.query_client
                .invalidate_intelligence_settings(self.server_sdk.scope());
            return;
        }

        if event.r#type == "project.updated"
            && let Ok(update) = serde_json::from_value::<CurrentProject>(event.data.clone())
        {
            self.apply_project_update(update);
        }

        if event.r#type == "worktree.updated" {
            let project_id = event
                .data
                .as_object()
                .and_then(|obj| obj.get("projectID"))
                .and_then(Value::as_str)
                .map(str::to_owned);
            if let Some(id) = project_id
                && let Ok(handle) = tokio::runtime::Handle::try_current()
            {
                let inner = Arc::clone(self);
                handle.spawn(async move {
                    let _ = inner.worktrees.list(&id).await;
                });
            }
            self.spawn_bootstrap_refetch();
            return;
        }

        let Some(ref location) = event.location else {
            if event.r#type == "config.updated" || event.r#type == "agent.updated" {
                self.spawn_bootstrap_refetch();
            }
            return;
        };

        let key = directory_key(&location.directory);

        if event.r#type == "location.shutdown" {
            self.queue().clear(&key);
            return;
        }

        if !self.children().has_child(&key) || !self.data.is_location_active(location) {
            return;
        }

        if event.r#type == "config.updated" || event.r#type == "agent.updated" {
            self.queue().push(key);
        }
    }
}

/// `project` sub-API exposed on [`ServerSync`].
#[derive(Clone)]
pub struct ServerSyncProjectApi {
    inner: Arc<ServerSyncInner>,
}

impl ServerSyncProjectApi {
    pub fn update(&self, update: CurrentProject) {
        self.inner.apply_project_update(update);
    }

    pub async fn resolve_directories(&self, directories: &[String]) {
        let mut resolved_ids: Vec<String> = Vec::new();
        let futures = directories.iter().map(|dir| {
            let api = Arc::clone(&self.inner.api);
            let dir_owned = dir.clone();
            async move {
                let res = api.location_get(Some(&dir_owned)).await.ok();
                (dir_owned, res)
            }
        });

        let results = futures_join_all(futures).await;
        for (directory, location) in results {
            let Some(location) = location else {
                continue;
            };
            if let Ok(child) = self.inner.children().child(
                &directory,
                ChildOptions {
                    bootstrap: Some(false),
                    mcp: None,
                },
            ) {
                child.set_project(location.project.id.clone());
            }
            resolved_ids.push(location.project.id);
        }

        let missing: HashSet<String> = {
            let store = self.inner.store.lock().unwrap();
            resolved_ids
                .into_iter()
                .filter(|id| !id.is_empty() && !store.project.iter().any(|p| p.id == *id))
                .collect()
        };

        if missing.is_empty() {
            return;
        }

        // A folder first opened after bootstrap can belong to a project absent from the local catalog.
        let Ok(projects) = self.inner.api.project_list().await else {
            return;
        };

        let mut store = self.inner.store.lock().unwrap();
        for item in projects {
            let normalized = normalize_project_info(item);
            if !missing.contains(&normalized.id)
                || store.project.iter().any(|known| known.id == normalized.id)
            {
                continue;
            }
            let cached = self.inner.worktrees.cached(&normalized.id);
            store
                .project
                .push(with_worktree_inventory(&normalized, cached.as_deref()));
        }
    }

    pub fn meta(&self, directory: &str, patch: ProjectMeta) -> Result<(), String> {
        self.inner.children().project_meta(directory, patch)
    }

    pub fn icon(&self, directory: &str, value: Option<String>) -> Result<(), String> {
        self.inner.children().project_icon(directory, value)
    }
}

async fn futures_join_all<I, F, T>(iter: I) -> Vec<T>
where
    I: IntoIterator<Item = F>,
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    let handles: Vec<_> = iter.into_iter().map(tokio::spawn).collect();
    let mut out = Vec::with_capacity(handles.len());
    for handle in handles {
        if let Ok(value) = handle.await {
            out.push(value);
        }
    }
    out
}

/// `mcp` sub-API exposed on [`ServerSync`].
#[derive(Clone)]
pub struct ServerSyncMcpApi {
    inner: Arc<ServerSyncInner>,
}

impl ServerSyncMcpApi {
    pub async fn toggle(&self, directory: &str, name: &str) -> Result<(), String> {
        let key = directory_key(directory);
        let child = self.inner.children().child(
            &key,
            ChildOptions {
                bootstrap: Some(false),
                mcp: None,
            },
        )?;
        let mcp_map = child.mcp();
        let Some(status) = mcp_map.get(name).and_then(parse_mcp_status) else {
            return Ok(());
        };

        let error_slot: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let api_connect = Arc::clone(&self.inner.api);
        let api_disconnect = Arc::clone(&self.inner.api);
        let api_auth = Arc::clone(&self.inner.api);
        let open_external = Arc::clone(&self.inner.open_external);
        let data_refresh = Arc::clone(&self.inner.data);

        let key_connect = key.clone();
        let name_connect = name.to_owned();
        let err_connect = Arc::clone(&error_slot);

        let key_disconnect = key.clone();
        let name_disconnect = name.to_owned();
        let err_disconnect = Arc::clone(&error_slot);

        let key_auth = key.clone();
        let name_auth = name.to_owned();
        let err_auth = Arc::clone(&error_slot);

        let key_refresh = key.clone();
        let err_refresh = Arc::clone(&error_slot);

        toggle_mcp(ToggleMcpInput {
            status,
            connect: move || async move {
                if let Err(err) = api_connect.mcp_connect(&key_connect, &name_connect).await {
                    *err_connect.lock().unwrap() = Some(err);
                }
            },
            disconnect: move || async move {
                if let Err(err) = api_disconnect
                    .mcp_disconnect(&key_disconnect, &name_disconnect)
                    .await
                {
                    *err_disconnect.lock().unwrap() = Some(err);
                }
            },
            authenticate: move || async move {
                let result: Result<(), String> = async {
                    let servers = api_auth.mcp_list(&key_auth).await?;
                    let server = servers.into_iter().find(|item| item.name == name_auth);
                    let Some(integration_id) = server.and_then(|s| s.integration_id) else {
                        return Err(format!(
                            "MCP server {name_auth} has no authentication integration"
                        ));
                    };

                    let integration = api_auth
                        .integration_get(&key_auth, &integration_id)
                        .await?;
                    let method = integration.and_then(|info| {
                        info.methods
                            .into_iter()
                            .find(|item| item.kind == "oauth" && !item.has_form)
                    });
                    let Some(method) = method else {
                        return Err(format!(
                            "MCP server {name_auth} requires an interactive authentication form"
                        ));
                    };

                    let attempt = api_auth
                        .integration_oauth_connect(&key_auth, &integration_id, &method.id)
                        .await?;
                    open_external(&attempt.url);
                    Ok(())
                }
                .await;

                if let Err(err) = result {
                    *err_auth.lock().unwrap() = Some(err);
                }
            },
            refresh: move || async move {
                if err_refresh.lock().unwrap().is_some() {
                    return;
                }
                data_refresh.invalidate_mcp_servers(&key_refresh);
                data_refresh.invalidate_mcp_resources(&key_refresh);
                let (s_res, r_res) = tokio::join!(
                    data_refresh.sync_mcp_servers(&key_refresh),
                    data_refresh.sync_mcp_resources(&key_refresh),
                );
                if let Err(err) = s_res.and(r_res) {
                    *err_refresh.lock().unwrap() = Some(err);
                }
            },
        })
        .await;

        let captured = error_slot.lock().unwrap().take();
        match captured {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }
}

/// Handle returned by [`create_server_sync_context`] (`ServerSync`).
#[derive(Clone)]
pub struct ServerSync {
    inner: Arc<ServerSyncInner>,
}

impl ServerSync {
    pub fn data(&self) -> GlobalStore {
        self.inner.snapshot_global()
    }

    pub fn set<F>(&self, updater: F)
    where
        F: FnOnce(&mut GlobalStore),
    {
        let mut store = self.inner.store.lock().unwrap();
        updater(&mut store);
    }

    pub fn query_options(&self) -> &QueryOptionsApi {
        &self.inner.query_options
    }

    pub fn query_client(&self) -> &SyncQueryClient {
        &self.inner.query_client
    }

    pub fn child(
        &self,
        directory: &str,
        options: ChildOptions,
    ) -> Result<ChildStoreHandle, String> {
        self.inner.children().child(directory, options)
    }

    pub fn child_for_owner(
        &self,
        owner_id: u64,
        directory: &str,
        options: ChildOptions,
    ) -> Result<ChildStoreHandle, String> {
        self.inner
            .children()
            .child_for_owner(owner_id, directory, options)
    }

    pub fn disable_mcp(&self, directory: &str) {
        self.inner.children().disable_mcp(directory);
    }

    pub fn children_manager(&self) -> &ChildStoreManager {
        self.inner.children()
    }

    pub async fn load_path(&self) -> Result<Path, RetryError> {
        self.inner.load_path().await
    }

    pub async fn bootstrap_refetch(&self) -> Option<u64> {
        self.inner.bootstrap_refetch().await
    }

    pub async fn bootstrap_instance(&self, directory: &str) {
        self.inner.bootstrap_instance(directory).await;
    }

    pub async fn update_config(&self, patch: Value) -> Result<(), String> {
        self.inner.store.lock().unwrap().reload = Some("pending".to_owned());
        let _guard = ReloadGuard {
            store: Arc::clone(&self.inner.store),
        };

        self.inner.api.config_update(patch).await?;

        self.inner.data.invalidate_config();
        let _ = self.inner.bootstrap_refetch().await;
        self.inner.data.invalidate_provider();
        self.inner.data.invalidate_model();
        let _ = tokio::join!(
            self.inner.data.sync_provider(),
            self.inner.data.sync_model(),
        );
        Ok(())
    }

    pub fn project(&self) -> ServerSyncProjectApi {
        ServerSyncProjectApi {
            inner: Arc::clone(&self.inner),
        }
    }

    pub fn worktrees(&self) -> &SyncWorktreeInventory {
        &self.inner.worktrees
    }

    pub fn mcp(&self) -> ServerSyncMcpApi {
        ServerSyncMcpApi {
            inner: Arc::clone(&self.inner),
        }
    }

    /// Synchronizes the current `serverSDK.connection.status()` into the connection state machine.
    pub fn sync_connection_status(&self) {
        let status = self.inner.server_sdk.status();
        self.set_connection_status(status);
    }

    pub fn set_connection_status(&self, status: ServerConnectionStatus) {
        if let Some(conn) = self.inner.connection.lock().unwrap().as_mut() {
            conn.set_status(status);
        }
    }

    /// Runs all cleanup handlers registered by `createServerSyncContextInner`:
    /// unsubscribes events, disposes the refresh queue, and disposes every child directory.
    pub fn dispose(&self) {
        if let Some(unsub) = self.inner.unsub.lock().unwrap().take() {
            unsub();
        }
        self.inner.queue().dispose();
        let dirs = self.inner.children().child_keys();
        for directory in dirs {
            let _ = self
                .inner
                .children()
                .dispose_directory(&directory_key(&directory));
        }
        self.inner.children().dispose();
        if let Some(conn) = self.inner.connection.lock().unwrap().as_mut() {
            conn.dispose();
        }
    }
}

/// Core implementation mirroring `createServerSyncContextInner`.
pub fn create_server_sync_context_inner(input: CreateServerSyncInput) -> Result<ServerSync, String> {
    let Some(root_owner_id) = input.owner_id else {
        return Err("ServerSync must be created within owner".to_owned());
    };

    let scope = input.server_sdk.scope().clone();
    let query_options = QueryOptionsApi::new(scope.clone(), Arc::clone(&input.api));
    let query_client = input.query_client.unwrap_or_default();
    let store = Arc::new(Mutex::new(GlobalStore::default()));
    let show_toast: ShowToastFn = input.show_toast.unwrap_or_else(|| Arc::new(|_| {}));
    let open_external: OpenExternalFn = input.open_external.unwrap_or_else(|| Arc::new(|_| {}));
    let now: ClockFn = input.now.unwrap_or_else(|| Arc::new(system_now_ms));

    let store_for_wt = Arc::clone(&store);
    let query_client_for_wt = query_client.clone();
    let scope_for_wt = scope.clone();
    let worktrees = create_worktree_inventory(
        scope.clone(),
        Arc::new(WorktreeApiAdapter {
            api: Arc::clone(&input.api),
        }),
        Box::new(move |project_id: &str, items: &[WorktreeDirectory]| {
            {
                let mut locked = store_for_wt.lock().unwrap();
                for project in &mut locked.project {
                    if project.id == project_id {
                        *project = with_worktree_inventory(project, Some(items));
                    }
                }
            }
            query_client_for_wt.set_worktree_inventory(
                worktree_inventory_key(&scope_for_wt, project_id),
                items.to_vec(),
            );
            for key in [
                worktree_inventory_view_key(&scope_for_wt, Some(project_id)),
                worktree_inventory_view_key(&scope_for_wt, None),
            ] {
                query_client_for_wt.update_project_view(&key, |projects| {
                    projects
                        .into_iter()
                        .map(|project| {
                            if project.id == project_id {
                                with_worktree_inventory(&project, Some(items))
                            } else {
                                project
                            }
                        })
                        .collect()
                });
            }
        }) as WorktreeUpdatedCallback,
    );

    let location_api = LocationApiAdapter {
        api: Arc::clone(&input.api),
    };
    let project_api = ProjectApiAdapter {
        api: Arc::clone(&input.api),
    };

    let inner = Arc::new(ServerSyncInner {
        server_sdk: input.server_sdk,
        api: input.api,
        location_api,
        project_api,
        data: input.data,
        language: input.language.clone(),
        query_options,
        query_client,
        store,
        path_pending: AtomicBool::new(true),
        path_data: Mutex::new(None),
        worktrees,
        booting: Arc::new(Mutex::new(HashMap::new())),
        queue: OnceLock::new(),
        children: OnceLock::new(),
        connection: Mutex::new(None),
        unsub: Mutex::new(None),
        show_toast,
        open_external,
        now: Arc::clone(&now),
    });

    let weak_queue = Arc::downgrade(&inner);
    let weak_boot = Arc::downgrade(&inner);
    let weak_inst = Arc::downgrade(&inner);
    let queue = create_refresh_queue(QueueInput {
        paused: Arc::new(move || weak_queue.upgrade().is_some_and(|s| s.paused())),
        key: Some(Arc::new(directory_key)),
        bootstrap: Arc::new(move || {
            let weak = Weak::clone(&weak_boot);
            Box::pin(async move {
                if let Some(state) = weak.upgrade() {
                    let _ = state.bootstrap_refetch().await;
                }
            })
        }),
        bootstrap_instance: Arc::new(move |directory| {
            let weak = Weak::clone(&weak_inst);
            Box::pin(async move {
                if let Some(state) = weak.upgrade() {
                    state.bootstrap_instance(&directory).await;
                }
            })
        }),
    });
    let _ = inner.queue.set(queue);

    let weak_connected = Arc::downgrade(&inner);
    let weak_booting = Arc::downgrade(&inner);
    let weak_on_boot = Arc::downgrade(&inner);
    let weak_on_mcp = Arc::downgrade(&inner);
    let weak_on_dispose = Arc::downgrade(&inner);
    let lang_for_child = input.language;

    let children = create_child_store_manager(ChildStoreManagerInput {
        root_owner_id,
        connected: Arc::new(move || weak_connected.upgrade().is_some_and(|s| s.connected())),
        scope,
        persist: input
            .persist
            .unwrap_or_else(|| Arc::new(MemoryChildStorePersistence::new())),
        is_booting: Arc::new(move |directory| {
            weak_booting
                .upgrade()
                .is_some_and(|s| s.booting.lock().unwrap().contains_key(directory))
        }),
        is_loading_sessions: Arc::new(|_| false),
        on_bootstrap: Arc::new(move |directory| {
            let Some(state) = weak_on_boot.upgrade() else {
                return;
            };
            if !state.connected() {
                return;
            }
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                let dir = directory.to_owned();
                handle.spawn(async move {
                    state.bootstrap_instance(&dir).await;
                });
            }
        }),
        on_mcp: Arc::new(move |directory, _| {
            let Some(state) = weak_on_mcp.upgrade() else {
                return;
            };
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                let dir = directory.to_owned();
                handle.spawn(async move {
                    let (cmd_res, srv_res, res_res) = tokio::join!(
                        state.data.sync_commands(&dir),
                        state.data.sync_mcp_servers(&dir),
                        state.data.sync_mcp_resources(&dir),
                    );
                    if let Err(err) = cmd_res.and(srv_res).and(res_res) {
                        let mut params = UiI18nParams::new();
                        params.insert(
                            "project".to_owned(),
                            UiI18nParamValue::String(get_filename(Some(&dir))),
                        );
                        let title = state
                            .language
                            .t("toast.project.reloadFailed.title", Some(&params));
                        let description = format_language_error(&state.language, &err);
                        (state.show_toast)(SyncToast {
                            variant: SyncToastVariant::Error,
                            title,
                            description,
                        });
                    }
                });
            }
        }),
        on_dispose: Arc::new(move |directory| {
            let Some(state) = weak_on_dispose.upgrade() else {
                return;
            };
            let key = directory_key(directory);
            state.queue().clear(&key);
            state.data.evict_location(&key);
        }),
        translate: Arc::new(move |key| lang_for_child.t(key, None)),
        data: input
            .location_source
            .unwrap_or_else(|| Arc::new(EmptyLocationDataSource)),
        global_path: Path::default(),
        now: Some(now),
        on_query_registered: None,
    });
    let _ = inner.children.set(children);

    let weak_inv = Arc::downgrade(&inner);
    let weak_conn = Arc::downgrade(&inner);
    let mut connection: SyncConnection = create_connection_sync(
        Box::new(move || {
            if let Some(state) = weak_inv.upgrade() {
                state
                    .query_client
                    .invalidate_scope(state.server_sdk.scope());
            }
        }),
        Box::new(move |restart| {
            let Some(state) = weak_conn.upgrade() else {
                return;
            };
            if restart {
                state.spawn_bootstrap_refetch();
            }
            // The refresh queue re-syncs two directories at a time, held ones first.
            let children = state.children();
            let active_dirs: Vec<String> = children
                .child_keys()
                .into_iter()
                .filter(|dir| children.active(dir))
                .collect();
            for directory in reconnect_order(&active_dirs, |dir| children.pinned(dir)) {
                state.queue().push(directory);
            }
        }),
    );
    connection.set_status(inner.server_sdk.status());
    *inner.connection.lock().unwrap() = Some(connection);

    let weak_event = Arc::downgrade(&inner);
    let unsub = inner.server_sdk.event().listen(move |event| {
        if let Some(state) = weak_event.upgrade() {
            state.handle_event(event);
        }
    });
    *inner.unsub.lock().unwrap() = Some(unsub);

    Ok(ServerSync { inner })
}

/// Public entry point matching `createServerSyncContext`.
pub fn create_server_sync_context(input: CreateServerSyncInput) -> Result<ServerSync, String> {
    create_server_sync_context_inner(input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::platform::platform::PlatformKind;
    use crate::runtime::server::client::{CreateServerSdkInput, create_server_sdk_context};
    use crate::runtime::server::global_sync::bootstrap::BootstrapLocationProject;
    use crate::runtime::server::global_sync::child_store::LocationMcpServer;
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase};
    use crate::runtime::server::registry::ServerConnectionAny;
    use serde_json::json;
    use std::sync::atomic::AtomicUsize;
    use std::time::Duration;
    use tokio::sync::Notify;

    #[derive(Default)]
    struct StubApi {
        projects: Mutex<Vec<ProjectInfoInput>>,
        worktrees: Mutex<HashMap<String, Vec<WorktreeDirectory>>>,
        mcp_servers: Mutex<Vec<McpServerListItem>>,
        integrations: Mutex<HashMap<String, IntegrationInfo>>,
        calls: Mutex<Vec<String>>,
        project_list_count: AtomicUsize,
        location_gate: Option<Arc<Notify>>,
    }

    impl ServerSyncApi for StubApi {
        fn location_get(
            &self,
            directory: Option<&str>,
        ) -> BoxFuture<Result<BootstrapLocationOutput, RetryError>> {
            let dir = directory.unwrap_or("/repo").to_owned();
            let gate = self.location_gate.clone();
            self.calls.lock().unwrap().push(format!("location.get:{dir}"));
            let project_id = format!("prj:{}", dir.trim_start_matches('/'));
            Box::pin(async move {
                if let Some(g) = gate {
                    g.notified().await;
                }
                Ok(BootstrapLocationOutput {
                    directory: dir.clone(),
                    project: BootstrapLocationProject {
                        id: project_id,
                        directory: dir,
                        canonical: None,
                    },
                })
            })
        }

        fn lsp_status(&self, directory: &str) -> BoxFuture<Result<Vec<LspStatus>, RetryError>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("lsp.status:{directory}"));
            Box::pin(async { Ok(Vec::new()) })
        }

        fn project_list(&self) -> BoxFuture<Result<Vec<ProjectInfoInput>, RetryError>> {
            self.project_list_count.fetch_add(1, Ordering::SeqCst);
            let list = self.projects.lock().unwrap().clone();
            Box::pin(async move { Ok(list) })
        }

        fn worktree_list(
            &self,
            project_id: &str,
        ) -> BoxFuture<Result<Vec<WorktreeDirectory>, String>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("worktree.list:{project_id}"));
            let list = self
                .worktrees
                .lock()
                .unwrap()
                .get(project_id)
                .cloned()
                .unwrap_or_default();
            Box::pin(async move { Ok(list) })
        }

        fn worktree_refresh(&self, project_id: &str) -> BoxFuture<Result<(), String>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("worktree.refresh:{project_id}"));
            Box::pin(async { Ok(()) })
        }

        fn config_update(&self, _patch: Value) -> BoxFuture<Result<(), String>> {
            self.calls.lock().unwrap().push("config.update".to_owned());
            Box::pin(async { Ok(()) })
        }

        fn mcp_connect(&self, directory: &str, server: &str) -> BoxFuture<Result<(), String>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("mcp.connect:{directory}:{server}"));
            Box::pin(async { Ok(()) })
        }

        fn mcp_disconnect(&self, directory: &str, server: &str) -> BoxFuture<Result<(), String>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("mcp.disconnect:{directory}:{server}"));
            Box::pin(async { Ok(()) })
        }

        fn mcp_list(&self, _directory: &str) -> BoxFuture<Result<Vec<McpServerListItem>, String>> {
            let list = self.mcp_servers.lock().unwrap().clone();
            Box::pin(async move { Ok(list) })
        }

        fn integration_get(
            &self,
            _directory: &str,
            integration_id: &str,
        ) -> BoxFuture<Result<Option<IntegrationInfo>, String>> {
            let info = self
                .integrations
                .lock()
                .unwrap()
                .get(integration_id)
                .cloned();
            Box::pin(async move { Ok(info) })
        }

        fn integration_oauth_connect(
            &self,
            _directory: &str,
            integration_id: &str,
            method_id: &str,
        ) -> BoxFuture<Result<OAuthConnectAttempt, String>> {
            let url = format!("https://auth.example/{integration_id}/{method_id}");
            Box::pin(async move { Ok(OAuthConnectAttempt { url }) })
        }
    }

    #[derive(Default)]
    struct StubData {
        events: Mutex<Vec<String>>,
        active_dirs: Mutex<HashSet<String>>,
        mcp_by_dir: Mutex<HashMap<String, Vec<LocationMcpServer>>>,
    }

    impl LocationDataSource for StubData {
        fn mcp_server_list(&self, directory: &str) -> Option<Vec<LocationMcpServer>> {
            self.mcp_by_dir.lock().unwrap().get(directory).cloned()
        }
    }

    impl ServerSyncData for StubData {
        fn sync_location(&self, directory: &str) -> BoxFuture<Result<(), String>> {
            self.events
                .lock()
                .unwrap()
                .push(format!("sync:{directory}"));
            Box::pin(async { Ok(()) })
        }

        fn evict_location(&self, directory: &str) {
            self.events
                .lock()
                .unwrap()
                .push(format!("evict:{directory}"));
        }

        fn is_location_active(&self, location: &OpenCodeEventLocation) -> bool {
            self.active_dirs
                .lock()
                .unwrap()
                .contains(&location.directory)
        }

        fn invalidate_mcp_servers(&self, directory: &str) {
            self.events
                .lock()
                .unwrap()
                .push(format!("invalidate_mcp_servers:{directory}"));
        }

        fn sync_mcp_servers(&self, directory: &str) -> BoxFuture<Result<(), String>> {
            self.events
                .lock()
                .unwrap()
                .push(format!("sync_mcp_servers:{directory}"));
            Box::pin(async { Ok(()) })
        }

        fn invalidate_mcp_resources(&self, directory: &str) {
            self.events
                .lock()
                .unwrap()
                .push(format!("invalidate_mcp_resources:{directory}"));
        }

        fn sync_mcp_resources(&self, directory: &str) -> BoxFuture<Result<(), String>> {
            self.events
                .lock()
                .unwrap()
                .push(format!("sync_mcp_resources:{directory}"));
            Box::pin(async { Ok(()) })
        }

        fn invalidate_config(&self) {
            self.events
                .lock()
                .unwrap()
                .push("invalidate_config".to_owned());
        }

        fn invalidate_provider(&self) {
            self.events
                .lock()
                .unwrap()
                .push("invalidate_provider".to_owned());
        }

        fn sync_provider(&self) -> BoxFuture<Result<(), String>> {
            self.events
                .lock()
                .unwrap()
                .push("sync_provider".to_owned());
            Box::pin(async { Ok(()) })
        }

        fn invalidate_model(&self) {
            self.events
                .lock()
                .unwrap()
                .push("invalidate_model".to_owned());
        }

        fn sync_model(&self) -> BoxFuture<Result<(), String>> {
            self.events.lock().unwrap().push("sync_model".to_owned());
            Box::pin(async { Ok(()) })
        }
    }

    fn make_sdk(connected: bool) -> ServerSDK {
        let sdk = create_server_sdk_context(CreateServerSdkInput {
            server: ServerConnectionAny::Http(ServerHttp {
                kind: "http".to_owned(),
                http: ServerHttpBase {
                    url: "http://localhost:4096".to_owned(),
                    password: None,
                },
                display_name: None,
                label: None,
            }),
            scope: ServerScope::local(),
            platform_kind: PlatformKind::Desktop,
            window_id: Some("win-1".to_owned()),
            version: Some("1.0.0".to_owned()),
            storage: None,
            fetch: None,
            media_fetcher: None,
            object_url_store: None,
            reconnect: None,
            on_resync: None,
        });
        if connected {
            sdk.set_connection_state(ServerConnectionStatus::Connected, 0, None);
        }
        sdk
    }

    fn assert_send_sync<T: Send + Sync>() {}

    fn current_project(id: &str, canonical: &str, name: Option<&str>) -> CurrentProject {
        CurrentProject {
            id: id.to_owned(),
            canonical: canonical.to_owned(),
            name: name.map(str::to_owned),
            ..Default::default()
        }
    }

    #[test]
    fn requires_owner_to_construct() {
        assert_send_sync::<ServerSync>();
        let sdk = make_sdk(true);
        let (sync_sdk, _status) = ServerSyncSdk::from_sdk(&sdk);
        let api = Arc::new(StubApi::default());
        let data = Arc::new(StubData::default());
        let err = create_server_sync_context(CreateServerSyncInput {
            owner_id: None,
            server_sdk: sync_sdk,
            api,
            data,
            location_source: None,
            language: LanguageContext::default(),
            persist: None,
            query_client: None,
            show_toast: None,
            open_external: None,
            now: None,
        })
        .err()
        .expect("missing owner should error");
        assert_eq!(err, "ServerSync must be created within owner");
    }

    #[tokio::test]
    async fn bootstraps_updates_worktrees_and_preserves_inventory_on_project_updates() {
        let sdk = make_sdk(true);
        let (sync_sdk, _status) = ServerSyncSdk::from_sdk(&sdk);
        let api = Arc::new(StubApi::default());
        api.projects
            .lock()
            .unwrap()
            .push(ProjectInfoInput::Current(current_project(
                "p1",
                "/repo",
                Some("Initial"),
            )));
        api.worktrees.lock().unwrap().insert(
            "p1".to_owned(),
            vec![
                WorktreeDirectory {
                    directory: "/repo".to_owned(),
                    branch: Some("main".to_owned()),
                },
                WorktreeDirectory {
                    directory: "/repo/wt".to_owned(),
                    branch: Some("feat".to_owned()),
                },
            ],
        );

        let data = Arc::new(StubData::default());
        let query_client = SyncQueryClient::new();
        let sync = create_server_sync_context(CreateServerSyncInput {
            owner_id: Some(1),
            server_sdk: sync_sdk,
            api: Arc::clone(&api) as Arc<dyn ServerSyncApi>,
            data: Arc::clone(&data) as Arc<dyn ServerSyncData>,
            location_source: Some(Arc::clone(&data) as Arc<dyn LocationDataSource>),
            language: LanguageContext::default(),
            persist: None,
            query_client: Some(query_client.clone()),
            show_toast: None,
            open_external: None,
            now: Some(Arc::new(|| 12_345)),
        })
        .unwrap();

        // QueryOptionsApi keys match TS shape.
        assert_eq!(
            sync.query_options().path().query_key,
            ("local".to_owned(), None, "path")
        );
        assert_eq!(
            sync.query_options().lsp(&"/repo".to_owned()).query_key,
            ("local".to_owned(), "/repo".to_owned(), "lsp")
        );

        // Before path resolves, global path is empty.
        assert_eq!(sync.data().path, Path::default());

        assert_eq!(sync.bootstrap_refetch().await, Some(12_345));
        assert_eq!(sync.data().path.directory, "/repo");
        assert_eq!(sync.data().project.len(), 1);

        // Seed view caches before worktree list updates them.
        let scoped_key = worktree_inventory_view_key(sdk.scope(), Some("p1"));
        let all_key = worktree_inventory_view_key(sdk.scope(), None);
        query_client.set_project_view(scoped_key.clone(), sync.data().project);
        query_client.set_project_view(all_key.clone(), sync.data().project);

        let items = sync.worktrees().list("p1").await.unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(sync.data().project[0].sandboxes, vec!["/repo/wt"]);
        assert_eq!(
            query_client.get_project_view(&scoped_key).unwrap()[0].sandboxes,
            vec!["/repo/wt"]
        );
        assert_eq!(
            query_client.get_project_view(&all_key).unwrap()[0].sandboxes,
            vec!["/repo/wt"]
        );

        // Wire `project.updated` arrives without worktrees -> cached inventory stays intact.
        sdk.publish_event(Arc::new(OpenCodeEvent {
            id: "ev-1".to_owned(),
            created: None,
            r#type: "project.updated".to_owned(),
            location: None,
            data: json!({
                "id": "p1",
                "canonical": "/repo",
                "name": "Renamed"
            }),
        }));
        assert_eq!(sync.data().project[0].name.as_deref(), Some("Renamed"));
        assert_eq!(sync.data().project[0].sandboxes, vec!["/repo/wt"]);

        // `intelligence.settings.updated` invalidates intelligence query key.
        sdk.publish_event(Arc::new(OpenCodeEvent {
            id: "ev-2".to_owned(),
            created: None,
            r#type: "intelligence.settings.updated".to_owned(),
            location: None,
            data: json!({}),
        }));
        assert!(query_client.invalidations().contains(
            &QueryInvalidation::IntelligenceSettings {
                key: intelligence_settings_key(sdk.scope()),
                cancel_refetch: false,
            }
        ));

        sync.dispose();
    }

    #[tokio::test]
    async fn resolves_unknown_directories_and_updates_config_and_toggles_mcp() {
        let sdk = make_sdk(true);
        let (sync_sdk, _status) = ServerSyncSdk::from_sdk(&sdk);
        let api = Arc::new(StubApi::default());
        api.projects
            .lock()
            .unwrap()
            .push(ProjectInfoInput::Current(current_project(
                "prj:newdir",
                "/newdir",
                Some("New"),
            )));
        api.mcp_servers.lock().unwrap().push(McpServerListItem {
            name: "oauth_srv".to_owned(),
            integration_id: Some("int-1".to_owned()),
        });
        api.mcp_servers.lock().unwrap().push(McpServerListItem {
            name: "form_srv".to_owned(),
            integration_id: Some("int-form".to_owned()),
        });
        api.integrations.lock().unwrap().insert(
            "int-1".to_owned(),
            IntegrationInfo {
                methods: vec![IntegrationAuthMethod {
                    id: "m-oauth".to_owned(),
                    kind: "oauth".to_owned(),
                    has_form: false,
                }],
            },
        );
        api.integrations.lock().unwrap().insert(
            "int-form".to_owned(),
            IntegrationInfo {
                methods: vec![IntegrationAuthMethod {
                    id: "m-form".to_owned(),
                    kind: "oauth".to_owned(),
                    has_form: true,
                }],
            },
        );

        let data = Arc::new(StubData::default());
        data.mcp_by_dir.lock().unwrap().insert(
            "/newdir".to_owned(),
            vec![
                LocationMcpServer {
                    name: "conn_srv".to_owned(),
                    status: json!("connected"),
                },
                LocationMcpServer {
                    name: "off_srv".to_owned(),
                    status: json!({ "status": "disabled" }),
                },
                LocationMcpServer {
                    name: "pending_srv".to_owned(),
                    status: json!("pending"),
                },
                LocationMcpServer {
                    name: "oauth_srv".to_owned(),
                    status: json!("needs_auth"),
                },
                LocationMcpServer {
                    name: "form_srv".to_owned(),
                    status: json!("needs_auth"),
                },
                LocationMcpServer {
                    name: "noint_srv".to_owned(),
                    status: json!("needs_auth"),
                },
            ],
        );

        let opened = Arc::new(Mutex::new(Vec::<String>::new()));
        let opened_cb = Arc::clone(&opened);

        let sync = create_server_sync_context(CreateServerSyncInput {
            owner_id: Some(1),
            server_sdk: sync_sdk,
            api: Arc::clone(&api) as Arc<dyn ServerSyncApi>,
            data: Arc::clone(&data) as Arc<dyn ServerSyncData>,
            location_source: Some(Arc::clone(&data) as Arc<dyn LocationDataSource>),
            language: LanguageContext::default(),
            persist: None,
            query_client: None,
            show_toast: None,
            open_external: Some(Arc::new(move |url| {
                opened_cb.lock().unwrap().push(url.to_owned());
            })),
            now: None,
        })
        .unwrap();

        sync.project()
            .resolve_directories(&["/newdir".to_owned()])
            .await;
        assert_eq!(api.project_list_count.load(Ordering::SeqCst), 1);
        assert_eq!(sync.data().project.len(), 1);
        assert_eq!(sync.data().project[0].id, "prj:newdir");
        let child = sync
            .child(
                "/newdir",
                ChildOptions {
                    bootstrap: Some(false),
                    mcp: None,
                },
            )
            .unwrap();
        assert_eq!(child.project(), "prj:newdir");

        // Second resolve for an already-known project skips `project.list()`.
        sync.project()
            .resolve_directories(&["/newdir".to_owned()])
            .await;
        assert_eq!(api.project_list_count.load(Ordering::SeqCst), 1);

        // updateConfig invalidates config/provider/model and syncs provider + model.
        sync.update_config(json!({ "model": "claude" }))
            .await
            .unwrap();
        assert_eq!(sync.data().reload, None);
        let events = data.events.lock().unwrap().clone();
        assert!(events.contains(&"invalidate_config".to_owned()));
        assert!(events.contains(&"invalidate_provider".to_owned()));
        assert!(events.contains(&"invalidate_model".to_owned()));
        assert!(events.contains(&"sync_provider".to_owned()));
        assert!(events.contains(&"sync_model".to_owned()));

        // MCP toggle cases.
        sync.mcp().toggle("/newdir", "pending_srv").await.unwrap();
        sync.mcp().toggle("/newdir", "conn_srv").await.unwrap();
        sync.mcp().toggle("/newdir", "off_srv").await.unwrap();
        sync.mcp().toggle("/newdir", "oauth_srv").await.unwrap();
        assert_eq!(
            *opened.lock().unwrap(),
            vec!["https://auth.example/int-1/m-oauth".to_owned()]
        );

        let form_err = sync.mcp().toggle("/newdir", "form_srv").await.unwrap_err();
        assert_eq!(
            form_err,
            "MCP server form_srv requires an interactive authentication form"
        );
        let no_int_err = sync.mcp().toggle("/newdir", "noint_srv").await.unwrap_err();
        assert_eq!(
            no_int_err,
            "MCP server noint_srv has no authentication integration"
        );

        let calls = api.calls.lock().unwrap().clone();
        assert!(calls.contains(&"mcp.disconnect:/newdir:conn_srv".to_owned()));
        assert!(calls.contains(&"mcp.connect:/newdir:off_srv".to_owned()));

        sync.dispose();
    }

    #[tokio::test]
    async fn deduplicates_bootstrap_instance_and_routes_location_events() {
        let sdk = make_sdk(true);
        let (sync_sdk, _status) = ServerSyncSdk::from_sdk(&sdk);
        let gate = Arc::new(Notify::new());
        let api = Arc::new(StubApi {
            location_gate: Some(Arc::clone(&gate)),
            ..Default::default()
        });
        let data = Arc::new(StubData::default());
        data.active_dirs.lock().unwrap().insert("/dir-a".to_owned());

        let sync = create_server_sync_context(CreateServerSyncInput {
            owner_id: Some(1),
            server_sdk: sync_sdk,
            api: Arc::clone(&api) as Arc<dyn ServerSyncApi>,
            data: Arc::clone(&data) as Arc<dyn ServerSyncData>,
            location_source: Some(Arc::clone(&data) as Arc<dyn LocationDataSource>),
            language: LanguageContext::default(),
            persist: None,
            query_client: None,
            show_toast: None,
            open_external: None,
            now: None,
        })
        .unwrap();

        let s1 = sync.clone();
        let s2 = sync.clone();
        let t1 = tokio::spawn(async move { s1.bootstrap_instance("/dir-a").await });
        while !api
            .calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c == "location.get:/dir-a")
        {
            tokio::task::yield_now().await;
        }
        assert!(sync.children_manager().pinned("/dir-a"));

        let t2 = tokio::spawn(async move { s2.bootstrap_instance("/dir-a").await });
        tokio::time::sleep(Duration::from_millis(10)).await;
        gate.notify_waiters();
        t1.await.unwrap();
        t2.await.unwrap();

        assert!(!sync.children_manager().pinned("/dir-a"));
        let sync_calls: Vec<_> = data
            .events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| *e == "sync:/dir-a")
            .cloned()
            .collect();
        assert_eq!(sync_calls.len(), 1);

        // `location.shutdown` clears pending queue without panicking; `dispose` evicts child.
        sdk.publish_event(Arc::new(OpenCodeEvent {
            id: "ev-shut".to_owned(),
            created: None,
            r#type: "location.shutdown".to_owned(),
            location: Some(OpenCodeEventLocation {
                directory: "/dir-a".to_owned(),
                workspace_id: None,
            }),
            data: json!({}),
        }));

        sync.dispose();
        assert!(
            data.events
                .lock()
                .unwrap()
                .contains(&"evict:/dir-a".to_owned())
        );
    }
}
