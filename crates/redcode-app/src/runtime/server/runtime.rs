//! 1:1 port of `packages/app/src/runtime/server/runtime.tsx`.
#![allow(clippy::arc_with_non_send_sync)]
//!
//! Headless global server runtime (`GlobalProvider` / `useGlobal` / `useServerCtx` / `ServerCtx`),
//! global model visibility/recents store, catalog update toast deduplication, per-server controller
//! lifecycle with credential-change recreation and unauthorized disposal, and project enrichment
//! (Rule 6: no DOM/JSX).

use crate::runtime::i18n::language::LanguageContext;
use crate::runtime::persistence::storage::KvStorage;
use crate::runtime::platform::platform::PlatformKind;
use crate::runtime::server::client::{
    CreateServerSdkInput, OpenCodeEvent, ServerSDK, TransportFetchFn, UnsubscribeFn,
    create_server_sdk_context,
};
use crate::runtime::server::current::{GlobalServerSource, ServerController};
use crate::runtime::server::data::{SessionMutations, create_desktop_data};
use crate::runtime::server::global_sync::bootstrap::{
    BootstrapLocationOutput, BootstrapLocationProject,
};
use crate::runtime::server::global_sync::child_store::{
    ChildStorePersistence, LocationDataSource,
};
use crate::runtime::server::global_sync::types::ChildOptions;
use crate::runtime::server::global_sync::utils::ProjectInfoInput;
use crate::runtime::server::health::ServerHealth;
use crate::runtime::server::persistence::{
    ModelRefEntry, ModelState, ModelVisibility, ProjectCommandsMeta, ProjectEntry, UserModelEntry,
};
use crate::runtime::server::registry::{
    RECENTLY_CLOSED_DISPLAY_LIMIT, ServerConnection, ServerConnectionAny, ServerConnectionKey,
    ServerProjects, ServersRegistry,
};
use crate::runtime::server::scope::ServerScope;
use crate::runtime::server::sync::{
    BoxFuture, CreateServerSyncInput, IntegrationInfo, McpServerListItem, NoopServerSyncData,
    OAuthConnectAttempt, ServerSync, ServerSyncApi, ServerSyncData, ServerSyncSdk, SyncToast,
    SyncToastVariant, create_server_sync_context_inner,
};
use crate::runtime::server::types::{LspStatus, Project, WorktreeDirectory};
use crate::schema::session;
use crate::session::handoff_machine::{
    SessionHandoffEvent, SessionHandoffState, create_session_handoff_state,
    transition_session_handoff,
};
use crate::session_ui::timeline::detail::{TIMELINE_PRESETS, TimelineDetail, timeline_preset};
use crate::shell::layout::helpers::{
    ProjectIcon, ResolvedProject, ResolvedSessionDetailsProject, SessionProjectLike,
    resolve_project_for_session, resolve_session_details_project,
};
use crate::shell::notifications::coordinator::{
    NotificationCoordinator, create_notification_coordinator,
};
use crate::shell::notifications::notification::{
    NotificationSettings, ServerNotificationInput, ServerNotificationState,
    create_server_notification_state,
};
use crate::ui::context::helper::{SimpleContext, create_simple_context};
use crate::ui::context::i18n::{UiI18nParamValue, UiI18nParams};
use crate::util::retry::RetryError;
use crate::workspaces::path_key::path_key;
use crate::workspaces::paths::{
    WorktreeDirectory as WorkspaceWorktreeDirectory, WorkspaceProject,
};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub const GLOBAL_CONTEXT_NAME: &str = "Global";
pub const CATALOG_UPDATE_THROTTLE_MS: u64 = 60_000;

pub type ClockFn = Arc<dyn Fn() -> u64 + Send + Sync>;
pub type TimelineDetailFn = Arc<dyn Fn() -> TimelineDetail + Send + Sync>;
pub type RuntimeToastFn = Arc<dyn Fn(RuntimeToast) + Send + Sync>;
pub type ServerSyncApiFactory =
    Arc<dyn Fn(&ServerConnectionAny, &ServerScope) -> Arc<dyn ServerSyncApi> + Send + Sync>;
pub type ServerSyncDataFactory =
    Arc<dyn Fn(&ServerConnectionAny, &ServerScope) -> Arc<dyn ServerSyncData> + Send + Sync>;
pub type ChildPersistenceFactory =
    Arc<dyn Fn(&ServerConnectionAny, &ServerScope) -> Arc<dyn ChildStorePersistence> + Send + Sync>;

fn system_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Checks whether an HTTP server URL points to localhost / 127.0.0.1 (`isLocalHost` in `runtime.tsx`).
pub fn is_local_host(url: &str) -> bool {
    let without_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let host = without_scheme.split(':').next().unwrap_or("");
    host == "localhost" || host == "127.0.0.1"
}

/// Whether a server connection is considered local in `createServerController`.
pub fn is_local_connection(conn: &ServerConnectionAny) -> bool {
    matches!(conn, ServerConnectionAny::Sidecar(s) if s.variant == "base")
        || matches!(conn, ServerConnectionAny::Http(h) if is_local_host(&h.http.url))
}

/// What an HTTP server's controller authenticates with; other servers keep one controller per id
/// (`credentials` in `runtime.tsx`).
pub fn server_credentials(conn: &ServerConnectionAny) -> String {
    match conn {
        ServerConnectionAny::Http(h) => {
            format!("{}\n{}", h.http.url, h.http.password.as_deref().unwrap_or(""))
        }
        ServerConnectionAny::Sidecar(_) | ServerConnectionAny::Extension(_) => String::new(),
    }
}

/// Initial message limit derived from timeline detail preset (`compact` -> 40, else 20).
pub fn initial_message_limit(detail: &TimelineDetail) -> usize {
    if timeline_preset(detail).is_some_and(|preset| preset.id == "compact") {
        40
    } else {
        20
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuntimeToastVariant {
    Default,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeToast {
    pub variant: RuntimeToastVariant,
    pub title: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderCatalogUpdate {
    #[serde(rename = "providerID")]
    pub provider_id: String,
    pub name: String,
    pub added: usize,
    pub removed: usize,
    pub renamed: usize,
}

/// Subscribes to `provider.catalog.updated` on `sdk` and emits deduplicated toasts
/// (60s window per `providerID:added:removed:renamed`), matching `announceCatalogUpdates`.
pub fn announce_catalog_updates(
    sdk: &ServerSDK,
    language: LanguageContext,
    show_toast: RuntimeToastFn,
    now: Option<ClockFn>,
) -> UnsubscribeFn {
    let now = now.unwrap_or_else(|| Arc::new(system_now_ms));
    let announced: Arc<Mutex<HashMap<String, u64>>> = Arc::new(Mutex::new(HashMap::new()));

    sdk.event().on("provider.catalog.updated", move |event: &Arc<OpenCodeEvent>| {
        let Ok(update) = serde_json::from_value::<ProviderCatalogUpdate>(event.data.clone()) else {
            return;
        };
        if update.added == 0 && update.removed == 0 && update.renamed == 0 {
            return;
        }
        let key = format!(
            "{}:{}:{}:{}",
            update.provider_id, update.added, update.removed, update.renamed
        );
        let timestamp = now();
        {
            let mut seen = announced.lock().unwrap();
            if timestamp.saturating_sub(seen.get(&key).copied().unwrap_or(0))
                < CATALOG_UPDATE_THROTTLE_MS
            {
                return;
            }
            seen.insert(key, timestamp);
        }

        let mut title_params = UiI18nParams::new();
        title_params.insert(
            "provider".to_owned(),
            UiI18nParamValue::String(update.name),
        );
        let title = language.t("provider.catalog.updated.title", Some(&title_params));

        let mut desc_params = UiI18nParams::new();
        desc_params.insert(
            "added".to_owned(),
            UiI18nParamValue::Number(update.added as f64),
        );
        desc_params.insert(
            "removed".to_owned(),
            UiI18nParamValue::Number(update.removed as f64),
        );
        desc_params.insert(
            "renamed".to_owned(),
            UiI18nParamValue::Number(update.renamed as f64),
        );
        let desc_key = if update.renamed > 0 {
            "provider.catalog.updated.renamed"
        } else {
            "provider.catalog.updated.description"
        };
        let description = language.t(desc_key, Some(&desc_params));

        show_toast(RuntimeToast {
            variant: RuntimeToastVariant::Default,
            title,
            description,
        });
    })
}

/// Global model visibility, recents, favorites, and variants store (`createGlobalModels`).
#[derive(Clone)]
pub struct GlobalModels {
    store: Arc<Mutex<ModelState>>,
    ready: Arc<Mutex<bool>>,
}

impl Default for GlobalModels {
    fn default() -> Self {
        Self::new(ModelState::default())
    }
}

impl GlobalModels {
    pub fn new(initial: ModelState) -> Self {
        Self {
            store: Arc::new(Mutex::new(initial)),
            ready: Arc::new(Mutex::new(true)),
        }
    }

    pub fn store(&self) -> ModelState {
        self.store.lock().unwrap().clone()
    }

    pub fn set<F>(&self, updater: F)
    where
        F: FnOnce(&mut ModelState),
    {
        let mut guard = self.store.lock().unwrap();
        updater(&mut guard);
    }

    pub fn ready(&self) -> bool {
        *self.ready.lock().unwrap()
    }

    pub fn set_ready(&self, ready: bool) {
        *self.ready.lock().unwrap() = ready;
    }

    pub fn recent(&self) -> Vec<ModelRefEntry> {
        self.store.lock().unwrap().recent.clone()
    }

    /// Marks models visible in the picker regardless of the "latest per family" default.
    pub fn show(&self, models: &[ModelRefEntry]) {
        let mut store = self.store.lock().unwrap();
        let mut seen: HashMap<String, usize> = store
            .user
            .iter()
            .enumerate()
            .map(|(index, item)| (format!("{}:{}", item.provider_id, item.model_id), index))
            .collect();

        for model in models {
            let key = format!("{}:{}", model.provider_id, model.model_id);
            if let Some(&index) = seen.get(&key) {
                store.user[index].visibility = ModelVisibility::Show;
                continue;
            }
            seen.insert(key, store.user.len());
            store.user.push(UserModelEntry {
                provider_id: model.provider_id.clone(),
                model_id: model.model_id.clone(),
                visibility: ModelVisibility::Show,
                favorite: None,
            });
        }
    }
}

pub fn create_global_models(initial: Option<ModelState>) -> GlobalModels {
    GlobalModels::new(initial.unwrap_or_default())
}

/// Enriched project entry produced by `ServerCtx.projects.resolve` / `list` / `recentlyClosed`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnrichedProject {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub worktree: String,
    pub expanded: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<ProjectIcon>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commands: Option<ProjectCommandsMeta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vcs: Option<String>,
    #[serde(default)]
    pub sandboxes: Vec<String>,
    #[serde(default)]
    pub worktrees: Vec<WorkspaceWorktreeDirectory>,
}

impl WorkspaceProject for EnrichedProject {
    fn worktree(&self) -> &str {
        &self.worktree
    }

    fn sandboxes(&self) -> &[String] {
        &self.sandboxes
    }

    fn worktrees(&self) -> &[WorkspaceWorktreeDirectory] {
        &self.worktrees
    }
}

impl SessionProjectLike for EnrichedProject {
    fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    fn icon(&self) -> Option<&ProjectIcon> {
        self.icon.as_ref()
    }
}

fn parse_project_icon(extra: &std::collections::BTreeMap<String, Value>) -> Option<ProjectIcon> {
    extra
        .get("icon")
        .and_then(|v| serde_json::from_value::<ProjectIcon>(v.clone()).ok())
}

fn parse_project_commands(
    extra: &std::collections::BTreeMap<String, Value>,
) -> Option<ProjectCommandsMeta> {
    extra
        .get("commands")
        .and_then(|v| serde_json::from_value::<ProjectCommandsMeta>(v.clone()).ok())
}

fn convert_worktrees(items: &[WorktreeDirectory]) -> Vec<WorkspaceWorktreeDirectory> {
    items
        .iter()
        .map(|w| WorkspaceWorktreeDirectory {
            directory: w.directory.clone(),
            strategy: None,
        })
        .collect()
}

struct StoredProjectAdapter {
    id: String,
    worktree: String,
    name: Option<String>,
    icon: Option<ProjectIcon>,
    commands: Option<ProjectCommandsMeta>,
    vcs: Option<String>,
    sandboxes: Vec<String>,
    worktrees: Vec<WorkspaceWorktreeDirectory>,
}

impl StoredProjectAdapter {
    fn from_project(project: &Project) -> Self {
        Self {
            id: project.id.clone(),
            worktree: project.worktree.clone(),
            name: project.name.clone(),
            icon: parse_project_icon(&project.extra),
            commands: parse_project_commands(&project.extra),
            vcs: project.vcs.clone(),
            sandboxes: project.sandboxes.clone(),
            worktrees: convert_worktrees(&project.worktrees),
        }
    }

    fn to_enriched(&self) -> EnrichedProject {
        EnrichedProject {
            id: Some(self.id.clone()),
            worktree: self.worktree.clone(),
            expanded: false,
            name: self.name.clone(),
            icon: self.icon.clone(),
            commands: self.commands.clone(),
            vcs: self.vcs.clone(),
            sandboxes: self.sandboxes.clone(),
            worktrees: self.worktrees.clone(),
        }
    }
}

impl WorkspaceProject for StoredProjectAdapter {
    fn worktree(&self) -> &str {
        &self.worktree
    }

    fn sandboxes(&self) -> &[String] {
        &self.sandboxes
    }

    fn worktrees(&self) -> &[WorkspaceWorktreeDirectory] {
        &self.worktrees
    }
}

impl SessionProjectLike for StoredProjectAdapter {
    fn id(&self) -> Option<&str> {
        Some(&self.id)
    }

    fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    fn icon(&self) -> Option<&ProjectIcon> {
        self.icon.as_ref()
    }
}

/// Project projection and actions scoped to one [`ServerCtx`].
#[derive(Clone)]
pub struct ServerCtxProjects {
    projects: ServerProjects,
    sync: ServerSync,
}

impl ServerCtxProjects {
    pub fn resolve(&self, project: &ProjectEntry) -> EnrichedProject {
        let child = self.sync.child(
            &project.worktree,
            ChildOptions {
                bootstrap: Some(false),
                mcp: None,
            },
        );
        let (project_id, child_meta, child_icon) = match child {
            Ok(handle) => (handle.project(), handle.project_meta(), handle.icon()),
            Err(_) => (String::new(), None, None),
        };

        let synced_projects = self.sync.data().project;
        let metadata = if !project_id.is_empty() {
            synced_projects.iter().find(|x| x.id == project_id)
        } else {
            synced_projects
                .iter()
                .find(|x| x.worktree == project.worktree)
        };

        let mut name = metadata.and_then(|m| m.name.clone());
        let mut icon = metadata.and_then(|m| parse_project_icon(&m.extra));
        let mut commands = metadata.and_then(|m| parse_project_commands(&m.extra));

        let use_child_meta = metadata.is_none() || metadata.is_some_and(|m| m.id == "global");
        if use_child_meta
            && let Some(meta) = child_meta
        {
            if let Some(meta_name) = meta.name {
                name = Some(meta_name);
            }
            if let Some(meta_icon) = meta.icon {
                icon = Some(ProjectIcon {
                    color: meta_icon.color,
                    url: None,
                    r#override: meta_icon.override_icon,
                });
            }
            if let Some(meta_commands) = meta.commands {
                commands = Some(meta_commands);
            }
        }

        // Preserve local icon override from per-workspace cache (childStore.icon).
        if let Some(icon_override) = child_icon {
            let mut next = icon.unwrap_or_default();
            next.r#override = Some(icon_override);
            icon = Some(next);
        }

        EnrichedProject {
            id: metadata.map(|m| m.id.clone()),
            worktree: project.worktree.clone(),
            expanded: project.expanded,
            name,
            icon,
            commands,
            vcs: metadata.and_then(|m| m.vcs.clone()),
            sandboxes: metadata.map(|m| m.sandboxes.clone()).unwrap_or_default(),
            worktrees: metadata
                .map(|m| convert_worktrees(&m.worktrees))
                .unwrap_or_default(),
        }
    }

    pub fn list(&self) -> Vec<EnrichedProject> {
        self.projects
            .list()
            .iter()
            .map(|project| self.resolve(project))
            .collect()
    }

    pub fn for_session(&self, session: &session::Info) -> Option<EnrichedProject> {
        let opened = self.list();
        let stored: Vec<StoredProjectAdapter> = self
            .sync
            .data()
            .project
            .iter()
            .map(StoredProjectAdapter::from_project)
            .collect();
        match resolve_project_for_session(session, &opened, &stored)? {
            ResolvedProject::Opened(project) => Some(project.clone()),
            ResolvedProject::Stored(project) => Some(project.to_enriched()),
        }
    }

    pub fn details_for_session(
        &self,
        session: &session::Info,
    ) -> Option<ResolvedSessionDetailsProject> {
        let opened = self.list();
        let stored: Vec<StoredProjectAdapter> = self
            .sync
            .data()
            .project
            .iter()
            .map(StoredProjectAdapter::from_project)
            .collect();
        resolve_session_details_project(session, &opened, &stored)
    }

    pub fn recently_closed(&self) -> Vec<EnrichedProject> {
        let known: HashSet<String> = self
            .sync
            .data()
            .project
            .iter()
            .map(|project| path_key(&project.worktree))
            .collect();

        self.projects
            .recently_closed()
            .into_iter()
            .filter(|worktree| known.contains(&path_key(worktree)))
            .take(RECENTLY_CLOSED_DISPLAY_LIMIT)
            .map(|worktree| {
                self.resolve(&ProjectEntry {
                    worktree,
                    expanded: false,
                })
            })
            .collect()
    }

    pub fn open(&self, directory: &str) {
        self.projects.open(directory);
    }

    pub fn close(&self, directory: &str) {
        self.projects.close(directory);
    }

    pub fn remove(&self, directory: &str) {
        self.projects.remove(directory);
    }

    pub fn expand(&self, directory: &str) {
        self.projects.expand(directory);
    }

    pub fn collapse(&self, directory: &str) {
        self.projects.collapse(directory);
    }

    pub fn move_project(&self, directory: &str, to_index: usize) {
        self.projects.move_project(directory, to_index);
    }

    pub fn last(&self) -> Option<String> {
        self.projects.last()
    }

    pub fn touch(&self, directory: &str) {
        self.projects.touch(directory);
    }
}

/// Desktop data facade owned by each [`ServerCtx`].
#[derive(Clone)]
pub struct ServerDesktopData {
    mutations: Arc<Mutex<SessionMutations>>,
    timeline_detail: TimelineDetailFn,
}

impl ServerDesktopData {
    pub fn initial_message_limit(&self) -> usize {
        initial_message_limit(&(self.timeline_detail)())
    }

    pub fn mutations(&self) -> &Arc<Mutex<SessionMutations>> {
        &self.mutations
    }
}

struct NoopServerSyncApi;

impl ServerSyncApi for NoopServerSyncApi {
    fn location_get(
        &self,
        directory: Option<&str>,
    ) -> BoxFuture<Result<BootstrapLocationOutput, RetryError>> {
        let dir = directory.unwrap_or_default().to_owned();
        Box::pin(async move {
            Ok(BootstrapLocationOutput {
                directory: dir.clone(),
                project: BootstrapLocationProject {
                    id: String::new(),
                    directory: dir,
                    canonical: None,
                },
            })
        })
    }

    fn lsp_status(&self, _directory: &str) -> BoxFuture<Result<Vec<LspStatus>, RetryError>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn project_list(&self) -> BoxFuture<Result<Vec<ProjectInfoInput>, RetryError>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn worktree_list(&self, _project_id: &str) -> BoxFuture<Result<Vec<WorktreeDirectory>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn worktree_refresh(&self, _project_id: &str) -> BoxFuture<Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    fn config_update(&self, _patch: Value) -> BoxFuture<Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    fn mcp_connect(&self, _directory: &str, _server: &str) -> BoxFuture<Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    fn mcp_disconnect(&self, _directory: &str, _server: &str) -> BoxFuture<Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    fn mcp_list(&self, _directory: &str) -> BoxFuture<Result<Vec<McpServerListItem>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn integration_get(
        &self,
        _directory: &str,
        _integration_id: &str,
    ) -> BoxFuture<Result<Option<IntegrationInfo>, String>> {
        Box::pin(async { Ok(None) })
    }

    fn integration_oauth_connect(
        &self,
        _directory: &str,
        _integration_id: &str,
        _method_id: &str,
    ) -> BoxFuture<Result<OAuthConnectAttempt, String>> {
        Box::pin(async { Err("No OAuth integration configured".to_owned()) })
    }
}

struct ServerCtxInner {
    data: ServerDesktopData,
    sdk: Arc<ServerSDK>,
    sync: ServerSync,
    handoff: Arc<Mutex<SessionHandoffState>>,
    is_local: bool,
    projects: ServerCtxProjects,
    notification: Arc<ServerNotificationState>,
    catalog_unsub: Mutex<Option<UnsubscribeFn>>,
    disposed: Mutex<bool>,
}

/// Live per-server controller matching `ServerCtx` in `packages/app/src/runtime/server/runtime.tsx`.
#[derive(Clone)]
pub struct ServerCtx {
    inner: Arc<ServerCtxInner>,
}

impl ServerCtx {
    pub fn data(&self) -> &ServerDesktopData {
        &self.inner.data
    }

    pub fn sdk(&self) -> &Arc<ServerSDK> {
        &self.inner.sdk
    }

    pub fn sync(&self) -> &ServerSync {
        &self.inner.sync
    }

    pub fn handoff(&self) -> &Arc<Mutex<SessionHandoffState>> {
        &self.inner.handoff
    }

    pub fn is_local(&self) -> bool {
        self.inner.is_local
    }

    pub fn projects(&self) -> &ServerCtxProjects {
        &self.inner.projects
    }

    pub fn notification(&self) -> &Arc<ServerNotificationState> {
        &self.inner.notification
    }

    pub fn is_disposed(&self) -> bool {
        *self.inner.disposed.lock().unwrap()
    }

    pub fn dispose(&self) {
        {
            let mut disposed = self.inner.disposed.lock().unwrap();
            if *disposed {
                return;
            }
            *disposed = true;
        }
        if let Some(unsub) = self.inner.catalog_unsub.lock().unwrap().take() {
            unsub();
        }
        {
            let mut handoff = self.inner.handoff.lock().unwrap();
            let current = std::mem::replace(&mut *handoff, SessionHandoffState::Disposed);
            *handoff = transition_session_handoff(current, SessionHandoffEvent::Disposed).state;
        }
        self.inner.notification.dispose();
        self.inner.sync.dispose();
        self.inner.sdk.dispose();
    }
}

impl ServerController for ServerCtx {
    type Data = ServerDesktopData;

    fn data(&self) -> &Self::Data {
        &self.inner.data
    }

    fn same_controller(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }
}

/// Configuration for creating a [`GlobalRuntime`] (`GlobalProvider`).
pub struct GlobalRuntimeConfig {
    /// Required owner id matching `if (!owner) throw new Error("Global provider requires a Solid owner")`.
    pub owner_id: Option<u64>,
    pub servers: Arc<ServersRegistry>,
    pub language: LanguageContext,
    pub timeline_detail: Option<TimelineDetailFn>,
    pub platform_kind: PlatformKind,
    pub window_id: Option<String>,
    pub version: Option<String>,
    pub storage: Option<Arc<dyn KvStorage>>,
    pub fetch: Option<TransportFetchFn>,
    pub initial_models: Option<ModelState>,
    pub on_toast: Option<RuntimeToastFn>,
    pub api_factory: Option<ServerSyncApiFactory>,
    pub data_factory: Option<ServerSyncDataFactory>,
    pub persist_factory: Option<ChildPersistenceFactory>,
    pub now: Option<ClockFn>,
}

struct GlobalRuntimeState {
    health: HashMap<ServerConnectionKey, ServerHealth>,
    ctxs: HashMap<ServerConnectionKey, ServerCtx>,
    credentials: HashMap<ServerConnectionKey, String>,
}

struct GlobalRuntimeInner {
    owner_id: u64,
    servers: Arc<ServersRegistry>,
    language: LanguageContext,
    timeline_detail: TimelineDetailFn,
    platform_kind: PlatformKind,
    window_id: Option<String>,
    version: Option<String>,
    storage: Option<Arc<dyn KvStorage>>,
    fetch: Option<TransportFetchFn>,
    models: GlobalModels,
    notification_coordinator: NotificationCoordinator,
    on_toast: RuntimeToastFn,
    api_factory: ServerSyncApiFactory,
    data_factory: ServerSyncDataFactory,
    persist_factory: Option<ChildPersistenceFactory>,
    now: ClockFn,
    state: Mutex<GlobalRuntimeState>,
}

/// Global server runtime context returned by `GlobalProvider` / `useGlobal`.
#[derive(Clone)]
pub struct GlobalRuntime {
    inner: Arc<GlobalRuntimeInner>,
}

impl GlobalRuntime {
    pub fn new(config: GlobalRuntimeConfig) -> Result<Self> {
        let Some(owner_id) = config.owner_id else {
            bail!("Global provider requires a Solid owner");
        };

        let default_detail = TIMELINE_PRESETS[1].value;
        let timeline_detail = config
            .timeline_detail
            .unwrap_or_else(|| Arc::new(move || default_detail));
        let on_toast = config.on_toast.unwrap_or_else(|| Arc::new(|_| {}));
        let api_factory = config
            .api_factory
            .unwrap_or_else(|| Arc::new(|_, _| Arc::new(NoopServerSyncApi)));
        let data_factory = config
            .data_factory
            .unwrap_or_else(|| Arc::new(|_, _| Arc::new(NoopServerSyncData)));
        let now = config.now.unwrap_or_else(|| Arc::new(system_now_ms));

        let runtime = Self {
            inner: Arc::new(GlobalRuntimeInner {
                owner_id,
                servers: config.servers,
                language: config.language,
                timeline_detail,
                platform_kind: config.platform_kind,
                window_id: config.window_id,
                version: config.version,
                storage: config.storage,
                fetch: config.fetch,
                models: create_global_models(config.initial_models),
                notification_coordinator: create_notification_coordinator(),
                on_toast,
                api_factory,
                data_factory,
                persist_factory: config.persist_factory,
                now,
                state: Mutex::new(GlobalRuntimeState {
                    health: HashMap::new(),
                    ctxs: HashMap::new(),
                    credentials: HashMap::new(),
                }),
            }),
        };

        runtime.reconcile();
        Ok(runtime)
    }

    pub fn servers_list(&self) -> Vec<ServerConnectionAny> {
        self.inner.servers.list()
    }

    pub fn models(&self) -> &GlobalModels {
        &self.inner.models
    }

    pub fn notification_coordinator(&self) -> &NotificationCoordinator {
        &self.inner.notification_coordinator
    }

    pub fn set_health(&self, key: ServerConnectionKey, health: ServerHealth) {
        self.inner
            .state
            .lock()
            .unwrap()
            .health
            .insert(key, health);
        self.reconcile();
    }

    pub fn health_snapshot(&self) -> HashMap<ServerConnectionKey, ServerHealth> {
        self.inner.state.lock().unwrap().health.clone()
    }

    fn build_server_controller(&self, conn: ServerConnectionAny) -> ServerCtx {
        let conn_key = ServerConnection::key(&conn);
        let scope = self.inner.servers.scope(&conn_key);
        let projects = self.inner.servers.projects_for_server(&conn_key);
        let sdk = Arc::new(create_server_sdk_context(CreateServerSdkInput {
            server: conn.clone(),
            scope: scope.clone(),
            platform_kind: self.inner.platform_kind,
            window_id: self.inner.window_id.clone(),
            version: self.inner.version.clone(),
            storage: self.inner.storage.clone(),
            fetch: self.inner.fetch.clone(),
            media_fetcher: None,
            object_url_store: None,
            reconnect: None,
            on_resync: None,
        }));

        let (sync_sdk, _) = ServerSyncSdk::from_sdk(&sdk);
        let api = (self.inner.api_factory)(&conn, &scope);
        let sync_data = (self.inner.data_factory)(&conn, &scope);
        let location_source: Arc<dyn LocationDataSource> = Arc::new(NoopServerSyncData);
        let persist = self
            .inner
            .persist_factory
            .as_ref()
            .map(|factory| factory(&conn, &scope));

        let toast_cb = Arc::clone(&self.inner.on_toast);
        let sync = create_server_sync_context_inner(CreateServerSyncInput {
            owner_id: Some(self.inner.owner_id),
            server_sdk: sync_sdk,
            api,
            data: sync_data,
            location_source: Some(location_source),
            language: self.inner.language.clone(),
            persist,
            query_client: None,
            show_toast: Some(Arc::new(move |toast: SyncToast| {
                let variant = match toast.variant {
                    SyncToastVariant::Default => RuntimeToastVariant::Default,
                    SyncToastVariant::Error => RuntimeToastVariant::Error,
                };
                toast_cb(RuntimeToast {
                    variant,
                    title: toast.title,
                    description: toast.description,
                });
            })),
            open_external: None,
            now: Some(Arc::clone(&self.inner.now)),
        })
        .expect("GlobalRuntime always provides a valid owner_id");

        let catalog_unsub = announce_catalog_updates(
            &sdk,
            self.inner.language.clone(),
            Arc::clone(&self.inner.on_toast),
            Some(Arc::clone(&self.inner.now)),
        );

        let lang_for_notif = self.inner.language.clone();
        let notification = Arc::new(create_server_notification_state(ServerNotificationInput {
            key: conn_key,
            coordinator: self.inner.notification_coordinator.clone(),
            settings: NotificationSettings::default(),
            lookup_session: Box::new(|_| None),
            open_tabs: Box::new(Vec::new),
            current_pathname: Box::new(|| None),
            translate: Box::new(move |key| lang_for_notif.t(key, None)),
            notify: Box::new(|_, _| Box::pin(async {})),
            play_sound: Box::new(|_| Box::pin(async {})),
            agent_sound_id: None,
            error_sound_id: None,
        }));

        let data = ServerDesktopData {
            mutations: Arc::new(Mutex::new(create_desktop_data())),
            timeline_detail: Arc::clone(&self.inner.timeline_detail),
        };
        let handoff = Arc::new(Mutex::new(create_session_handoff_state(false)));
        let is_local = is_local_connection(&conn);
        let ctx_projects = ServerCtxProjects {
            projects,
            sync: sync.clone(),
        };

        ServerCtx {
            inner: Arc::new(ServerCtxInner {
                data,
                sdk,
                sync,
                handoff,
                is_local,
                projects: ctx_projects,
                notification,
                catalog_unsub: Mutex::new(Some(catalog_unsub)),
                disposed: Mutex::new(false),
            }),
        }
    }

    pub fn dispose_server_ctx(&self, key: &ServerConnectionKey) {
        let removed = {
            let mut state = self.inner.state.lock().unwrap();
            state.credentials.remove(key);
            state.ctxs.remove(key)
        };
        if let Some(ctx) = removed {
            ctx.dispose();
        }
    }

    /// Ensures a live controller exists for `input`, replacing it when the listed connection's
    /// HTTP credentials changed.
    pub fn ensure_server_ctx(&self, input: &ServerConnectionAny) -> ServerCtx {
        let key = ServerConnection::key(input);
        let conn = self
            .inner
            .servers
            .list()
            .into_iter()
            .find(|item| ServerConnection::key(item) == key)
            .unwrap_or_else(|| input.clone());
        let next_creds = server_credentials(&conn);

        let stale = {
            let mut state = self.inner.state.lock().unwrap();
            if let Some(existing) = state.ctxs.get(&key)
                && state.credentials.get(&key).map(String::as_str) == Some(next_creds.as_str())
            {
                return existing.clone();
            }
            state.credentials.remove(&key);
            state.ctxs.remove(&key)
        };

        if let Some(previous) = stale {
            previous.dispose();
        }

        let created = self.build_server_controller(conn);
        let mut state = self.inner.state.lock().unwrap();
        state.ctxs.insert(key.clone(), created.clone());
        state.credentials.insert(key, next_creds);
        created
    }

    /// Reconciles active controllers against the current server list and health table:
    /// starts controllers for listed authorized servers and disposes unlisted or unauthorized ones.
    pub fn reconcile(&self) {
        let listed = self.inner.servers.list();
        let listed_keys: HashSet<ServerConnectionKey> =
            listed.iter().map(ServerConnection::key).collect();

        for conn in &listed {
            let key = ServerConnection::key(conn);
            let unauthorized = self
                .inner
                .state
                .lock()
                .unwrap()
                .health
                .get(&key)
                .and_then(|h| h.unauthorized)
                .unwrap_or(false);
            if unauthorized {
                continue;
            }
            let _ = self.ensure_server_ctx(conn);
        }

        let to_dispose: Vec<ServerConnectionKey> = {
            let state = self.inner.state.lock().unwrap();
            state
                .ctxs
                .keys()
                .filter(|key| {
                    let unauthorized = state
                        .health
                        .get(*key)
                        .and_then(|h| h.unauthorized)
                        .unwrap_or(false);
                    unauthorized || !listed_keys.contains(*key)
                })
                .cloned()
                .collect()
        };

        for key in to_dispose {
            self.dispose_server_ctx(&key);
        }
    }

    /// The live controller of a server, or `None` while unlisted or rejecting credentials.
    pub fn server_ctx(&self, key: &ServerConnectionKey) -> Option<ServerCtx> {
        let conn = self
            .inner
            .servers
            .list()
            .into_iter()
            .find(|item| ServerConnection::key(item) == *key)?;
        let unauthorized = self
            .inner
            .state
            .lock()
            .unwrap()
            .health
            .get(key)
            .and_then(|h| h.unauthorized)
            .unwrap_or(false);
        if unauthorized {
            return None;
        }
        Some(self.ensure_server_ctx(&conn))
    }

    pub fn active_controller_count(&self) -> usize {
        self.inner.state.lock().unwrap().ctxs.len()
    }

    pub fn dispose(&self) {
        let ctxs: Vec<ServerCtx> = {
            let mut state = self.inner.state.lock().unwrap();
            state.credentials.clear();
            state.ctxs.drain().map(|(_, ctx)| ctx).collect()
        };
        for ctx in ctxs {
            ctx.dispose();
        }
    }
}

impl GlobalServerSource for GlobalRuntime {
    type Ctx = ServerCtx;

    fn health(&self, key: &ServerConnectionKey) -> Option<ServerHealth> {
        self.inner.state.lock().unwrap().health.get(key).cloned()
    }

    fn ensure_server_ctx(&self, conn: &ServerConnectionAny) -> Self::Ctx {
        GlobalRuntime::ensure_server_ctx(self, conn)
    }

    fn server_ctx(&self, key: &ServerConnectionKey) -> Option<Self::Ctx> {
        GlobalRuntime::server_ctx(self, key)
    }
}

/// Builds the `SimpleContext` container for `"Global"` (`GlobalProvider`).
pub fn create_global_simple_context() -> SimpleContext<Result<GlobalRuntime>, GlobalRuntimeConfig> {
    create_simple_context(GLOBAL_CONTEXT_NAME, None, GlobalRuntime::new)
}

pub type GlobalProvider = SimpleContext<Result<GlobalRuntime>, GlobalRuntimeConfig>;

/// Reads the global runtime context (`useGlobal`).
pub fn use_global(context: Option<&GlobalRuntime>) -> Result<&GlobalRuntime> {
    match context {
        Some(value) => Ok(value),
        None => bail!("{GLOBAL_CONTEXT_NAME} context must be used within a context provider"),
    }
}

/// Resolves a server controller from the global runtime (`useServerCtx`).
pub fn use_server_ctx(
    global: &GlobalRuntime,
    server: Option<&ServerConnectionAny>,
) -> Option<ServerCtx> {
    server.map(|conn| global.ensure_server_ctx(conn))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::current::ServerProvider;
    use crate::runtime::server::persistence::{
        ProjectIconMeta, ProjectMeta, ServerHttp, ServerHttpBase,
    };
    use crate::runtime::server::registry::{
        ServerExtension, ServerSidecar, ServersRegistryOptions, create_servers_registry,
    };
    use crate::schema::location;
    use crate::schema::money::USD;
    use crate::schema::project;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session_id::SessionID;
    use crate::schema::token_usage;
    use serde_json::json;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn http_server(url: &str, password: Option<&str>) -> ServerHttp {
        ServerHttp {
            kind: "http".to_owned(),
            http: ServerHttpBase {
                url: url.to_owned(),
                password: password.map(str::to_owned),
            },
            display_name: None,
            label: None,
        }
    }

    fn http_conn(url: &str, password: Option<&str>) -> ServerConnectionAny {
        ServerConnectionAny::Http(http_server(url, password))
    }

    fn make_session(id: &str, project_id: &str, directory: &str) -> session::Info {
        session::Info {
            id: serde_json::from_value::<SessionID>(json!(id)).unwrap(),
            parent_id: None,
            fork: None,
            project_id: project::ID::new(project_id),
            agent: None,
            model: None,
            cost: USD::ZERO,
            tokens: token_usage::Info::default(),
            outcome: None,
            time: session::Time {
                created: DateTimeUtcFromMillis(1),
                updated: DateTimeUtcFromMillis(2),
                idle: None,
                viewed: None,
                archived: None,
            },
            title: Some("Session".to_owned()),
            share: None,
            location: location::Ref {
                directory: AbsolutePath::new(directory),
                workspace_id: None,
            },
            subpath: None,
            metadata: None,
            permissions: None,
            revert: None,
        }
    }

    fn make_config(
        servers: Arc<ServersRegistry>,
        toasts: Arc<Mutex<Vec<RuntimeToast>>>,
        clock: Arc<AtomicU64>,
    ) -> GlobalRuntimeConfig {
        let language = LanguageContext::default();
        language.insert_messages([
            (
                "provider.catalog.updated.title",
                "{{provider}} catalog updated",
            ),
            (
                "provider.catalog.updated.description",
                "+{{added}} / -{{removed}}",
            ),
            (
                "provider.catalog.updated.renamed",
                "+{{added}} / -{{removed}} / ~{{renamed}}",
            ),
        ]);
        GlobalRuntimeConfig {
            owner_id: Some(1),
            servers,
            language,
            timeline_detail: None,
            platform_kind: PlatformKind::Web,
            window_id: None,
            version: None,
            storage: None,
            fetch: None,
            initial_models: None,
            on_toast: Some(Arc::new(move |toast| {
                toasts.lock().unwrap().push(toast);
            })),
            api_factory: None,
            data_factory: None,
            persist_factory: None,
            now: Some(Arc::new(move || clock.load(Ordering::SeqCst))),
        }
    }

    #[test]
    fn requires_owner_and_exposes_simple_context_error_outside_provider() {
        let servers = Arc::new(create_servers_registry(ServersRegistryOptions::default()));
        let mut cfg = make_config(
            servers,
            Arc::new(Mutex::new(Vec::new())),
            Arc::new(AtomicU64::new(1000)),
        );
        cfg.owner_id = None;

        let err = GlobalRuntime::new(cfg).err().unwrap();
        assert_eq!(err.to_string(), "Global provider requires a Solid owner");

        assert_eq!(
            use_global(None).err().unwrap().to_string(),
            "Global context must be used within a context provider"
        );
    }

    #[test]
    fn recreates_controller_when_http_credentials_change_and_disposes_when_unauthorized_or_removed()
    {
        let servers = Arc::new(create_servers_registry(ServersRegistryOptions::default()));
        servers.add(http_server("https://remote.example", Some("pw1")));
        let key = ServerConnectionKey::make("https://remote.example");

        let runtime = Arc::new(
            GlobalRuntime::new(make_config(
                Arc::clone(&servers),
                Arc::new(Mutex::new(Vec::new())),
                Arc::new(AtomicU64::new(1000)),
            ))
            .unwrap(),
        );

        let first = runtime.server_ctx(&key).expect("initial controller");
        assert!(!first.is_local());

        // Calling with an older copy of the connection still uses latest listed credentials.
        let stale_copy = http_conn("https://remote.example", Some("old-copy"));
        assert!(first.same_controller(&runtime.ensure_server_ctx(&stale_copy)));
        assert!(use_server_ctx(&runtime, Some(&stale_copy))
            .unwrap()
            .same_controller(&first));
        assert!(use_server_ctx(&runtime, None).is_none());

        // Updating saved password replaces controller and disposes the previous one.
        servers.add(http_server("https://remote.example", Some("pw2")));
        let second = runtime.ensure_server_ctx(&stale_copy);
        assert!(!first.same_controller(&second));
        assert!(first.is_disposed());
        assert!(!second.is_disposed());

        // Integrate directly with `current::ServerProvider` to verify trait alignment!
        runtime.set_health(
            key.clone(),
            ServerHealth {
                healthy: true,
                ..Default::default()
            },
        );
        let mut provider = ServerProvider::new(
            http_conn("https://remote.example", Some("pw2")),
            Arc::clone(&runtime),
        );
        assert!(provider.ctx().same_controller(&second));

        // Unauthorized disposes controller and returns None from server_ctx.
        runtime.set_health(
            key.clone(),
            ServerHealth {
                healthy: false,
                unauthorized: Some(true),
                ..Default::default()
            },
        );
        assert!(second.is_disposed());
        assert!(runtime.server_ctx(&key).is_none());
        // Provider keeps previous controller until healthy again.
        assert!(!provider.refresh());

        // Health recovers -> new controller created and ServerProvider remounts.
        runtime.set_health(
            key.clone(),
            ServerHealth {
                healthy: true,
                ..Default::default()
            },
        );
        assert!(provider.refresh());
        let third = runtime.server_ctx(&key).expect("recreated controller");
        assert!(provider.ctx().same_controller(&third));
        assert!(!third.same_controller(&second));

        // Removing server from registry disposes its controller on reconcile.
        servers.remove(&key);
        runtime.reconcile();
        assert!(third.is_disposed());
        assert_eq!(runtime.active_controller_count(), 0);
    }

    #[test]
    fn global_models_show_updates_existing_and_appends_unique_entries() {
        let models = create_global_models(Some(ModelState {
            user: vec![UserModelEntry {
                provider_id: "anthropic".to_owned(),
                model_id: "claude".to_owned(),
                visibility: ModelVisibility::Hide,
                favorite: Some(true),
            }],
            recent: vec![ModelRefEntry {
                provider_id: "anthropic".to_owned(),
                model_id: "claude".to_owned(),
            }],
            favorite: Vec::new(),
            variant: Default::default(),
        }));

        models.show(&[
            ModelRefEntry {
                provider_id: "anthropic".to_owned(),
                model_id: "claude".to_owned(),
            },
            ModelRefEntry {
                provider_id: "openai".to_owned(),
                model_id: "gpt-5".to_owned(),
            },
            ModelRefEntry {
                provider_id: "openai".to_owned(),
                model_id: "gpt-5".to_owned(),
            },
        ]);

        let snapshot = models.store();
        assert_eq!(snapshot.user.len(), 2);
        assert_eq!(snapshot.user[0].visibility, ModelVisibility::Show);
        assert_eq!(snapshot.user[0].favorite, Some(true));
        assert_eq!(snapshot.user[1].provider_id, "openai");
        assert_eq!(snapshot.user[1].model_id, "gpt-5");
        assert_eq!(snapshot.user[1].visibility, ModelVisibility::Show);
        assert_eq!(models.recent().len(), 1);
    }

    #[test]
    fn announces_catalog_updates_with_60s_dedup_and_renamed_variant() {
        let servers = Arc::new(create_servers_registry(ServersRegistryOptions {
            servers: vec![ServerConnectionAny::Sidecar(ServerSidecar {
                variant: "base".to_owned(),
                http: ServerHttpBase {
                    url: "http://127.0.0.1:4096".to_owned(),
                    password: None,
                },
                display_name: None,
                label: None,
            })],
            ..Default::default()
        }));
        let toasts = Arc::new(Mutex::new(Vec::new()));
        let clock = Arc::new(AtomicU64::new(100_000));

        let runtime = GlobalRuntime::new(make_config(
            servers,
            Arc::clone(&toasts),
            Arc::clone(&clock),
        ))
        .unwrap();
        let ctx = runtime
            .server_ctx(&ServerConnectionKey::make("sidecar"))
            .unwrap();
        assert!(ctx.is_local());

        let publish = |added: usize, removed: usize, renamed: usize| {
            ctx.sdk().publish_event(Arc::new(OpenCodeEvent {
                id: "ev".to_owned(),
                created: None,
                r#type: "provider.catalog.updated".to_owned(),
                location: None,
                data: json!({
                    "providerID": "openai",
                    "name": "OpenAI",
                    "added": added,
                    "removed": removed,
                    "renamed": renamed,
                }),
            }));
        };

        // No-op update is ignored.
        publish(0, 0, 0);
        assert!(toasts.lock().unwrap().is_empty());

        // First real update emits toast.
        publish(2, 1, 0);
        assert_eq!(toasts.lock().unwrap().len(), 1);
        assert_eq!(toasts.lock().unwrap()[0].title, "OpenAI catalog updated");
        assert_eq!(toasts.lock().unwrap()[0].description, "+2 / -1");

        // Duplicate within 60s window is suppressed.
        clock.store(159_999, Ordering::SeqCst);
        publish(2, 1, 0);
        assert_eq!(toasts.lock().unwrap().len(), 1);

        // After 60s window, emits again.
        clock.store(160_000, Ordering::SeqCst);
        publish(2, 1, 0);
        assert_eq!(toasts.lock().unwrap().len(), 2);

        // Renamed > 0 uses renamed message key.
        publish(1, 0, 3);
        assert_eq!(toasts.lock().unwrap().len(), 3);
        assert_eq!(toasts.lock().unwrap()[2].description, "+1 / -0 / ~3");

        runtime.dispose();
    }

    #[test]
    fn enriches_projects_with_child_meta_icon_override_and_filters_recently_closed() {
        let servers = Arc::new(create_servers_registry(ServersRegistryOptions {
            servers: vec![http_conn("http://localhost:4096", None)],
            ..Default::default()
        }));
        let runtime = GlobalRuntime::new(make_config(
            Arc::clone(&servers),
            Arc::new(Mutex::new(Vec::new())),
            Arc::new(AtomicU64::new(1000)),
        ))
        .unwrap();

        let key = ServerConnectionKey::make("http://localhost:4096");
        let ctx = runtime.server_ctx(&key).unwrap();
        assert!(ctx.is_local());

        ctx.sync().set(|store| {
            store.project.push(Project {
                id: "proj_1".to_owned(),
                worktree: "/repo/a".to_owned(),
                name: Some("Repo A".to_owned()),
                sandboxes: vec!["/repo/a-wt".to_owned()],
                ..Default::default()
            });
            store.project.push(Project {
                id: "global".to_owned(),
                worktree: "/repo/global".to_owned(),
                ..Default::default()
            });
        });

        // Open /repo/a and override its per-workspace icon.
        ctx.projects().open("/repo/a");
        ctx.sync()
            .project()
            .icon("/repo/a", Some("data:image/png;base64,abc".to_owned()))
            .unwrap();

        // Open /repo/global and apply child projectMeta (applied because metadata.id == "global").
        ctx.projects().open("/repo/global");
        ctx.sync()
            .project()
            .meta(
                "/repo/global",
                ProjectMeta {
                    name: Some("Local Override".to_owned()),
                    icon: Some(ProjectIconMeta {
                        override_icon: None,
                        color: Some("blue".to_owned()),
                    }),
                    commands: None,
                },
            )
            .unwrap();

        let list = ctx.projects().list();
        assert_eq!(list.len(), 2);
        let global_entry = list.iter().find(|p| p.worktree == "/repo/global").unwrap();
        assert_eq!(global_entry.name.as_deref(), Some("Local Override"));
        assert_eq!(
            global_entry.icon.as_ref().and_then(|i| i.color.as_deref()),
            Some("blue")
        );

        let a_entry = list.iter().find(|p| p.worktree == "/repo/a").unwrap();
        assert_eq!(a_entry.id.as_deref(), Some("proj_1"));
        assert_eq!(
            a_entry.icon.as_ref().and_then(|i| i.r#override.as_deref()),
            Some("data:image/png;base64,abc")
        );

        // for_session and details_for_session resolve against opened + synced projects.
        let sess = make_session("ses_1", "proj_1", "/repo/a-wt");
        let resolved = ctx.projects().for_session(&sess).unwrap();
        assert_eq!(resolved.worktree, "/repo/a");
        assert!(resolved.expanded);
        let details = ctx.projects().details_for_session(&sess).unwrap();
        assert_eq!(details.worktree, "/repo/a");

        // Closing known vs unknown projects filters recently_closed to known projects only.
        ctx.projects().open("/repo/unknown");
        ctx.projects().close("/repo/unknown");
        ctx.projects().close("/repo/a");
        let closed = ctx.projects().recently_closed();
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].worktree, "/repo/a");
        assert!(!closed[0].expanded);

        // Verify local vs remote helpers and initial_message_limit.
        let ext = ServerConnectionAny::Extension(ServerExtension {
            key: "wsl:Ubuntu".to_owned(),
            extension: "wsl".to_owned(),
            state: "ready".to_owned(),
            connecting: false,
            authentication_required: false,
            managed: false,
            http: ServerHttpBase {
                url: "http://127.0.0.1:4097".to_owned(),
                password: None,
            },
            display_name: None,
            label: None,
        });
        assert!(!is_local_connection(&ext));
        assert_eq!(server_credentials(&ext), "");
        assert_eq!(initial_message_limit(&TIMELINE_PRESETS[2].value), 40);
        assert_eq!(initial_message_limit(&TIMELINE_PRESETS[1].value), 20);
        assert_eq!(ctx.data().initial_message_limit(), 20);

        runtime.dispose();
    }
}
