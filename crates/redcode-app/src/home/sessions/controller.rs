//! 1:1 port of `packages/app/src/home/sessions/controller.tsx`.
//!
//! Headless Home sessions index, rename, scoped listing, day grouping, VCS location sync,
//! top-session prefetching, command palette registration, archive/restore, export, delete
//! dialog services, pinning, and session-status projection (Rule 6: no DOM/JSX; Rule 8: English-only).

use crate::home::drilldown::HomeDrilldown;
use crate::home::model::HomeController;
pub use crate::home::scroll::HomeSessionGroup;
use crate::home::sessions::archive::{
    ArchiveHomeSessionInput, HomeSessionRef, archive_home_session,
};
pub use crate::home::sessions::records::HomeSessionRecord;
use crate::home::sessions::records::{
    BuildHomeSessionRecordsInput, HomeSessionLocation, LocalProject, build_home_session_records,
    home_project_for_session, home_session_location,
};
use crate::home::sessions::search::HomeSessionSearchSource;
pub use crate::home::sessions::search::{OpenSessionOptions, home_session_search_key};
use crate::home::sessions::{
    ArchivedFilter, HOME_SESSION_INDEX_LIMIT, HOME_SESSION_LIMIT, HomeSessionListInput,
    SessionsPageResponse, load_home_session_index, merge_home_session_index, retain_home_sessions,
};
use crate::runtime::i18n::language::LanguageContext;
use crate::runtime::platform::platform::PlatformKind;
use crate::runtime::react::language::{SharedLanguage, shared_language};
use crate::runtime::react::source::{ReactiveSharedSource, shared_source};
use crate::runtime::server::client::ServerConnectionStatus;
use crate::runtime::server::registry::{
    ServerConnection, ServerConnectionAny, ServerConnectionKey,
};
use crate::runtime::server::runtime::{EnrichedProject, ServerCtx};
use crate::schema::location;
use crate::schema::session::Info as SessionInfo;
use crate::session::commands::export::{
    SessionExportData, SessionFilenameInput, session_export_filename,
};
use crate::session::requests::session_request_tree::session_tree_ids;
use crate::session::title::{session_label, session_title};
use crate::shell::commands::command::{CommandController, CommandOption};
use crate::shell::commands::palette::CommandPaletteEntry;
use crate::shell::layout::helpers::error_message;
use crate::shell::layout::project_avatar_state::{
    SessionAvatarDataSource, SessionAvatarNotificationSource, SessionTabAvatarContext,
    use_session_tab_avatar_state,
};
use crate::shell::navigation::model::{NavigationDay, PinnedSession, group_by_day_with_offset};
use crate::shell::notifications::toast::{AppToastOptions, ToastVariant};
use crate::shell::state::layout::LayoutController;
use crate::shell::tabs::tabs::{DraftTab, SessionTab, TabsController, session_has_open_tab};
use crate::shell::titlebar::session_events::{
    SessionTabsRemovedDetail, notify_session_tabs_removed,
};
use crate::ui::context::i18n::{UiI18nParamValue, UiI18nParams};
use crate::workspaces::path_key::path_key;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub const HOME_SESSION_INDEX_STALE_TIME_MS: i64 = 30_000;
pub const HOME_SESSION_PREFETCH_COUNT: usize = 2;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type ConnAccessorFn = Arc<dyn Fn() -> Option<ServerConnectionAny> + Send + Sync>;
pub type CtxAccessorFn = Arc<dyn Fn() -> Option<ServerCtx> + Send + Sync>;
pub type BoolAccessorFn = Arc<dyn Fn() -> bool + Send + Sync>;
pub type VoidCallbackFn = Arc<dyn Fn() + Send + Sync>;
pub type ClockFn = Arc<dyn Fn() -> i64 + Send + Sync>;
pub type ToastCallbackFn = Arc<dyn Fn(AppToastOptions) + Send + Sync>;
pub type SessionTabsRemovedCallbackFn =
    Arc<dyn Fn(&'static str, SessionTabsRemovedDetail) + Send + Sync>;
pub type PaletteSessionSelectFn = Arc<dyn Fn(&CommandPaletteEntry) + Send + Sync>;
pub type HomeDialogCallbackFn = Arc<dyn Fn(HomeSessionsDialogRequest) + Send + Sync>;

fn system_now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn enriched_to_local_project(project: &EnrichedProject) -> LocalProject {
    LocalProject {
        id: project.id.clone(),
        name: project.name.clone(),
        worktree: project.worktree.clone(),
        sandboxes: project.sandboxes.clone(),
        expanded: project.expanded,
    }
}

/// Scope selector used by the Home scoped session query (`{ project, worktree } | { directory }`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum HomeSessionScope {
    Project {
        project: String,
        worktree: Option<String>,
    },
    Directory(String),
}

/// Parameters sent to `sdk.api.session.list` for a scoped project/directory fetch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopedSessionListInput {
    pub scope: HomeSessionScope,
    pub limit: usize,
    pub order: &'static str,
    pub parent_id: Option<String>,
    pub archived: ArchivedFilter,
}

/// Server SDK and local data operations consumed by [`HomeSessionIndex`], [`SessionRename`],
/// and [`HomeSessionsController`].
pub trait HomeSessionsBackend: Send + Sync {
    fn list_index(
        &self,
        server: &ServerConnectionKey,
        input: HomeSessionListInput,
    ) -> BoxFuture<Result<SessionsPageResponse, Value>>;

    fn list_scoped(
        &self,
        server: &ServerConnectionKey,
        input: ScopedSessionListInput,
    ) -> BoxFuture<Result<Vec<SessionInfo>, Value>>;

    fn known_sessions(&self, server: &ServerConnectionKey) -> Vec<SessionInfo>;

    fn get_known_session(
        &self,
        server: &ServerConnectionKey,
        session_id: &str,
    ) -> Option<SessionInfo>;

    fn remember_session(&self, server: &ServerConnectionKey, session: SessionInfo);

    fn invalidate_session(&self, server: &ServerConnectionKey, session_id: &str);

    fn sync_session(
        &self,
        server: &ServerConnectionKey,
        session_id: &str,
    ) -> BoxFuture<Result<(), Value>>;

    fn sync_session_messages(
        &self,
        server: &ServerConnectionKey,
        session_id: &str,
    ) -> BoxFuture<Result<(), Value>>;

    fn get_session(
        &self,
        server: &ServerConnectionKey,
        session_id: &str,
    ) -> BoxFuture<Result<SessionInfo, Value>>;

    fn update_session_title(
        &self,
        server: &ServerConnectionKey,
        session_id: &str,
        title: &str,
    ) -> BoxFuture<Result<(), Value>>;

    fn remove_session(
        &self,
        server: &ServerConnectionKey,
        session_id: &str,
    ) -> BoxFuture<Result<(), Value>>;

    fn archive_session(
        &self,
        server: &ServerConnectionKey,
        session_id: &str,
        archived: bool,
    ) -> BoxFuture<Result<(), Value>>;

    fn vcs_branch(&self, server: &ServerConnectionKey, loc: &location::Ref) -> Option<String>;

    fn sync_vcs(
        &self,
        server: &ServerConnectionKey,
        loc: &location::Ref,
    ) -> BoxFuture<Result<(), Value>>;

    fn export_session(
        &self,
        server: &ServerConnectionKey,
        session_id: &str,
    ) -> BoxFuture<Result<SessionExportData, Value>>;

    fn save_export(
        &self,
        filename: &str,
        data: &SessionExportData,
    ) -> BoxFuture<Result<bool, Value>>;
}

/// Cache entry mirroring TanStack Query state for one Home sessions query key.
#[derive(Clone, Debug)]
struct CachedSessionsEntry {
    data: Option<Vec<SessionInfo>>,
    pending: bool,
    fetched_at: Option<i64>,
    stale: bool,
}

impl Default for CachedSessionsEntry {
    fn default() -> Self {
        Self {
            data: None,
            pending: true,
            fetched_at: None,
            stale: true,
        }
    }
}

#[derive(Default)]
struct HomeSessionQueryCacheInner {
    index: HashMap<(ServerConnectionKey, bool), CachedSessionsEntry>,
    scoped: HashMap<(ServerConnectionKey, HomeSessionScope, ArchivedFilter), CachedSessionsEntry>,
    invalidations: HashMap<ServerConnectionKey, u64>,
}

/// Shared query cache mirroring `useQueryClient()` for `["home-sessions", conn, ...]`.
#[derive(Clone, Default)]
pub struct HomeSessionQueryCache {
    inner: Arc<Mutex<HomeSessionQueryCacheInner>>,
}

impl HomeSessionQueryCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn index_is_pending(&self, server: &ServerConnectionKey, archived: bool) -> bool {
        self.inner
            .lock()
            .unwrap()
            .index
            .get(&(server.clone(), archived))
            .is_none_or(|entry| entry.pending)
    }

    pub fn index_data(&self, server: &ServerConnectionKey, archived: bool) -> Vec<SessionInfo> {
        let guard = self.inner.lock().unwrap();
        let Some(entry) = guard.index.get(&(server.clone(), archived)) else {
            return Vec::new();
        };
        if entry.pending {
            Vec::new()
        } else {
            entry.data.clone().unwrap_or_default()
        }
    }

    pub fn set_index_data(
        &self,
        server: &ServerConnectionKey,
        archived: bool,
        sessions: Vec<SessionInfo>,
        fetched_at: i64,
    ) {
        let mut guard = self.inner.lock().unwrap();
        guard.index.insert(
            (server.clone(), archived),
            CachedSessionsEntry {
                data: Some(sessions),
                pending: false,
                fetched_at: Some(fetched_at),
                stale: false,
            },
        );
    }

    pub fn set_index_pending(&self, server: &ServerConnectionKey, archived: bool, pending: bool) {
        let mut guard = self.inner.lock().unwrap();
        let entry = guard.index.entry((server.clone(), archived)).or_default();
        entry.pending = pending;
    }

    /// Mirrors `queryClient.setQueryData<SessionInfo[]>(["home-sessions", conn], updater)`.
    pub fn update_index_data(
        &self,
        server: &ServerConnectionKey,
        archived: bool,
        updater: impl FnOnce(&mut Vec<SessionInfo>),
    ) {
        let mut guard = self.inner.lock().unwrap();
        if let Some(entry) = guard.index.get_mut(&(server.clone(), archived))
            && let Some(list) = entry.data.as_mut()
        {
            updater(list);
        }
    }

    pub fn index_is_stale(&self, server: &ServerConnectionKey, archived: bool, now_ms: i64) -> bool {
        let guard = self.inner.lock().unwrap();
        let Some(entry) = guard.index.get(&(server.clone(), archived)) else {
            return true;
        };
        entry.stale
            || entry
                .fetched_at
                .is_none_or(|ts| now_ms - ts >= HOME_SESSION_INDEX_STALE_TIME_MS)
    }

    pub fn scoped_data(
        &self,
        server: &ServerConnectionKey,
        scope: &HomeSessionScope,
        archived: ArchivedFilter,
    ) -> Vec<SessionInfo> {
        let guard = self.inner.lock().unwrap();
        guard
            .scoped
            .get(&(server.clone(), scope.clone(), archived))
            .and_then(|entry| (!entry.pending).then(|| entry.data.clone()).flatten())
            .unwrap_or_default()
    }

    pub fn set_scoped_data(
        &self,
        server: &ServerConnectionKey,
        scope: HomeSessionScope,
        archived: ArchivedFilter,
        sessions: Vec<SessionInfo>,
        fetched_at: i64,
    ) {
        let mut guard = self.inner.lock().unwrap();
        guard.scoped.insert(
            (server.clone(), scope, archived),
            CachedSessionsEntry {
                data: Some(sessions),
                pending: false,
                fetched_at: Some(fetched_at),
                stale: false,
            },
        );
    }

    /// Prefix invalidation mirroring `queryClient.invalidateQueries({ queryKey: ["home-sessions", conn] })`.
    pub fn invalidate_server(&self, server: &ServerConnectionKey) {
        let mut guard = self.inner.lock().unwrap();
        for ((key, _), entry) in guard.index.iter_mut() {
            if key == server {
                entry.stale = true;
            }
        }
        for ((key, _, _), entry) in guard.scoped.iter_mut() {
            if key == server {
                entry.stale = true;
            }
        }
        *guard.invalidations.entry(server.clone()).or_insert(0) += 1;
    }

    pub fn invalidation_count(&self, server: &ServerConnectionKey) -> u64 {
        self.inner
            .lock()
            .unwrap()
            .invalidations
            .get(server)
            .copied()
            .unwrap_or(0)
    }
}

/// Dependencies for [`create_home_session_index`].
#[derive(Clone)]
pub struct CreateHomeSessionIndexInput {
    pub conn: ConnAccessorFn,
    pub ctx: CtxAccessorFn,
    pub archived: Option<BoolAccessorFn>,
    pub backend: Arc<dyn HomeSessionsBackend>,
    pub cache: HomeSessionQueryCache,
    pub now: Option<ClockFn>,
}

/// Query key mirroring `["home-sessions", conn]` / `["home-sessions", conn, "archived"]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeSessionIndexQueryKey {
    pub server: Option<ServerConnectionKey>,
    pub archived: bool,
}

/// The root sessions of one server, newest first per directory (`createHomeSessionIndex`).
#[derive(Clone)]
pub struct HomeSessionIndex {
    conn: ConnAccessorFn,
    ctx: CtxAccessorFn,
    archived: BoolAccessorFn,
    backend: Arc<dyn HomeSessionsBackend>,
    cache: HomeSessionQueryCache,
    now: ClockFn,
}

impl HomeSessionIndex {
    pub fn query_key(&self) -> HomeSessionIndexQueryKey {
        HomeSessionIndexQueryKey {
            server: (self.conn)().map(|c| ServerConnection::key(&c)),
            archived: (self.archived)(),
        }
    }

    pub fn enabled(&self) -> bool {
        (self.ctx)()
            .is_some_and(|ctx| ctx.sdk().connection().status == ServerConnectionStatus::Connected)
    }

    pub fn loading(&self) -> bool {
        let Some(conn) = (self.conn)() else {
            return true;
        };
        let key = ServerConnection::key(&conn);
        self.cache.index_is_pending(&key, (self.archived)())
    }

    /// Executes the index query if connected (`loadHomeSessionIndex`), populating the shared cache.
    pub async fn fetch(&self) -> Result<Vec<SessionInfo>, Value> {
        let Some(conn) = (self.conn)() else {
            return Ok(Vec::new());
        };
        if !self.enabled() {
            return Ok(Vec::new());
        }
        let server_key = ServerConnection::key(&conn);
        let archived = (self.archived)();
        let backend = Arc::clone(&self.backend);
        let key_for_list = server_key.clone();
        let error_slot: Arc<Mutex<Option<Value>>> = Arc::new(Mutex::new(None));
        let error_capture = Arc::clone(&error_slot);

        let loaded = load_home_session_index(
            move |input| {
                let backend = Arc::clone(&backend);
                let key = key_for_list.clone();
                let err_out = Arc::clone(&error_capture);
                async move {
                    match backend.list_index(&key, input).await {
                        Ok(page) => page,
                        Err(err) => {
                            *err_out.lock().unwrap() = Some(err);
                            SessionsPageResponse::default()
                        }
                    }
                }
            },
            archived,
        )
        .await;

        if let Some(err) = error_slot.lock().unwrap().take() {
            self.cache.set_index_pending(&server_key, archived, false);
            return Err(err);
        }

        self.cache
            .set_index_data(&server_key, archived, loaded.clone(), (self.now)());
        Ok(loaded)
    }

    /// Computes retained root sessions merging cached fetched index with client-known sessions
    /// and optimistic removals (`data.session.apply`).
    pub fn sessions(&self) -> Vec<SessionInfo> {
        let (Some(conn), Some(ctx)) = ((self.conn)(), (self.ctx)()) else {
            return Vec::new();
        };
        let key = ServerConnection::key(&conn);
        let archived = (self.archived)();
        let fetched = self.cache.index_data(&key, archived);
        let known = self.backend.known_sessions(&key);
        let merged = merge_home_session_index(&fetched, &known, archived);
        let applied = ctx.data().mutations().lock().unwrap().apply(&merged);
        retain_home_sessions(applied, HOME_SESSION_LIMIT, (self.now)())
    }
}

/// Creates a [`HomeSessionIndex`] mirroring `createHomeSessionIndex`.
pub fn create_home_session_index(input: CreateHomeSessionIndexInput) -> HomeSessionIndex {
    HomeSessionIndex {
        conn: input.conn,
        ctx: input.ctx,
        archived: input.archived.unwrap_or_else(|| Arc::new(|| false)),
        backend: input.backend,
        cache: input.cache,
        now: input.now.unwrap_or_else(|| Arc::new(system_now_ms)),
    }
}

/// Dependencies for [`use_session_rename`].
#[derive(Clone)]
pub struct SessionRenameInput {
    pub language: LanguageContext,
    pub backend: Arc<dyn HomeSessionsBackend>,
    pub cache: HomeSessionQueryCache,
    pub on_toast: Option<ToastCallbackFn>,
}

/// Session rename action mirroring `useSessionRename()`.
#[derive(Clone)]
pub struct SessionRename {
    language: LanguageContext,
    backend: Arc<dyn HomeSessionsBackend>,
    cache: HomeSessionQueryCache,
    on_toast: Option<ToastCallbackFn>,
}

impl SessionRename {
    pub async fn rename(
        &self,
        conn: &ServerConnectionAny,
        session: &SessionInfo,
        title: &str,
    ) -> bool {
        let next = title.trim();
        let current_label = session_label(
            session.title.as_deref(),
            session.parent_id.as_ref().map(|p| p.as_str()),
        );
        if next.is_empty() || next == current_label {
            return true;
        }

        let key = ServerConnection::key(conn);
        match self
            .backend
            .update_session_title(&key, session.id.as_str(), next)
            .await
        {
            Ok(()) => {
                let mut updated = self
                    .backend
                    .get_known_session(&key, session.id.as_str())
                    .unwrap_or_else(|| session.clone());
                updated.title = Some(next.to_owned());
                self.backend.remember_session(&key, updated);
                // Rename advances time.updated server-side; re-sync the canonical record for ordering.
                self.backend.invalidate_session(&key, session.id.as_str());
                let _ = self.backend.sync_session(&key, session.id.as_str()).await;
                self.cache.update_index_data(&key, false, |current| {
                    for item in current.iter_mut() {
                        if item.id == session.id {
                            item.title = Some(next.to_owned());
                        }
                    }
                });
                true
            }
            Err(cause) => {
                let title = self.language.t("common.requestFailed", None);
                let description = error_message(&cause, &title);
                if let Some(ref on_toast) = self.on_toast {
                    on_toast(AppToastOptions {
                        title: Some(title),
                        description: Some(description),
                        ..AppToastOptions::default()
                    });
                }
                false
            }
        }
    }
}

/// Builds a [`SessionRename`] mirroring `useSessionRename`.
pub fn use_session_rename(input: SessionRenameInput) -> SessionRename {
    SessionRename {
        language: input.language,
        backend: input.backend,
        cache: input.cache,
        on_toast: input.on_toast,
    }
}

/// Headless dialog launch payload emitted by [`HomeSessionsController`].
#[derive(Clone)]
#[allow(clippy::large_enum_variant)]
pub enum HomeSessionsDialogRequest {
    CommandPalette {
        server: ServerConnectionAny,
        on_select_session: PaletteSessionSelectFn,
    },
    DeleteSession {
        server: ServerConnectionKey,
        session: SessionInfo,
    },
}

/// Snapshot exposed by [`DeleteHomeSessionDialogServices::snapshot`].
#[derive(Clone)]
pub struct DeleteHomeSessionSnapshot {
    pub language: SharedLanguage,
    pub open: bool,
    pub name: String,
}

/// Headless services mirroring `DeleteDialog` in `home/sessions/controller.tsx`.
#[derive(Clone)]
pub struct DeleteHomeSessionDialogServices {
    pub snapshot: ReactiveSharedSource<DeleteHomeSessionSnapshot>,
    controller: HomeSessionsController,
    server: ServerConnectionKey,
    session: SessionInfo,
    close_dialog: VoidCallbackFn,
}

impl DeleteHomeSessionDialogServices {
    pub async fn confirm(&self) -> bool {
        let removed = self.controller.remove(&self.server, &self.session).await;
        (self.close_dialog)();
        self.snapshot.refresh();
        removed
    }

    pub fn close(&self) {
        (self.close_dialog)();
        self.snapshot.refresh();
    }
}

/// Groups session records into `Today` / `Yesterday` / `This week` / `Older` buckets
/// (mirrors `groupSessions` in `home/sessions/controller.tsx`).
pub fn group_sessions(
    records: &[HomeSessionRecord],
    language: &LanguageContext,
    now_ms: i64,
    tz_offset_ms: i64,
) -> Vec<HomeSessionGroup> {
    let groups = group_by_day_with_offset(
        records,
        |record| record.session.time.updated.0,
        now_ms,
        tz_offset_ms,
    );
    let lone_older = groups.len() == 1;
    groups
        .into_iter()
        .map(|group| {
            let title = match group.id {
                NavigationDay::Today => language.t("home.sessions.group.today", None),
                NavigationDay::Yesterday => language.t("home.sessions.group.yesterday", None),
                NavigationDay::Week => language.t("home.sessions.group.week", None),
                // A lone "Older" group reads as the whole recent list.
                NavigationDay::Older => language.t(
                    if lone_older {
                        "sidebar.project.recentSessions"
                    } else {
                        "home.sessions.group.older"
                    },
                    None,
                ),
            };
            HomeSessionGroup {
                id: group.id,
                title,
                sessions: group.items,
            }
        })
        .collect()
}

/// Dependencies for [`create_home_sessions_controller`].
pub struct CreateHomeSessionsControllerInput {
    pub home: HomeController,
    pub dashboard: HomeDrilldown,
    pub layout: Arc<Mutex<LayoutController>>,
    pub tabs: Arc<Mutex<TabsController>>,
    pub command: Arc<Mutex<CommandController>>,
    pub language: LanguageContext,
    pub platform: PlatformKind,
    pub backend: Arc<dyn HomeSessionsBackend>,
    pub cache: Option<HomeSessionQueryCache>,
    pub on_dialog: Option<HomeDialogCallbackFn>,
    pub on_toast: Option<ToastCallbackFn>,
    pub on_tabs_removed: Option<SessionTabsRemovedCallbackFn>,
    pub now: Option<ClockFn>,
    pub tz_offset_ms: Option<i64>,
}

struct HomeSessionsControllerState {
    archived: bool,
    prefetched: HashSet<String>,
    registration_id: Option<u64>,
}

/// Headless Home sessions controller mirroring `createHomeSessionsController` /
/// `HomeSessionsController` in `home/sessions/controller.tsx`.
#[derive(Clone)]
pub struct HomeSessionsController {
    home: HomeController,
    dashboard: HomeDrilldown,
    layout: Arc<Mutex<LayoutController>>,
    tabs: Arc<Mutex<TabsController>>,
    command: Arc<Mutex<CommandController>>,
    language: LanguageContext,
    platform: PlatformKind,
    backend: Arc<dyn HomeSessionsBackend>,
    cache: HomeSessionQueryCache,
    index: HomeSessionIndex,
    rename_action: SessionRename,
    on_dialog: Option<HomeDialogCallbackFn>,
    on_toast: Option<ToastCallbackFn>,
    on_tabs_removed: Option<SessionTabsRemovedCallbackFn>,
    now: ClockFn,
    tz_offset_ms: i64,
    state: Arc<Mutex<HomeSessionsControllerState>>,
}

impl HomeSessionsController {
    pub fn language(&self) -> &LanguageContext {
        &self.language
    }

    pub fn dashboard(&self) -> &HomeDrilldown {
        &self.dashboard
    }

    pub fn index(&self) -> &HomeSessionIndex {
        &self.index
    }

    pub fn cache(&self) -> &HomeSessionQueryCache {
        &self.cache
    }

    pub fn is_desktop(&self) -> bool {
        self.platform == PlatformKind::Desktop
    }

    pub fn archived(&self) -> bool {
        self.state.lock().unwrap().archived
    }

    pub fn toggle_archived(&self) -> bool {
        let mut state = self.state.lock().unwrap();
        state.archived = !state.archived;
        state.archived
    }

    fn current_scope(&self) -> Option<(HomeSessionScope, ArchivedFilter)> {
        let directory = self.home.selection_value().directory?;
        if directory.is_empty() {
            return None;
        }
        let id = self.home.selected_project().and_then(|project| project.id);
        let scope = match id.filter(|id| id != "global") {
            Some(project) => HomeSessionScope::Project {
                project,
                worktree: self.dashboard.worktree(),
            },
            None => HomeSessionScope::Directory(directory),
        };
        let archived_mode = if self.archived() {
            ArchivedFilter::Only
        } else {
            ArchivedFilter::Exclude
        };
        Some((scope, archived_mode))
    }

    /// Fetches the scoped query for the currently selected project/directory when connected.
    pub async fn fetch_scoped(&self) -> Result<Vec<SessionInfo>, Value> {
        let Some((scope, archived_mode)) = self.current_scope() else {
            return Ok(Vec::new());
        };
        let (Some(conn), Some(ctx)) = (self.home.focused_server(), self.home.focused_server_ctx())
        else {
            return Ok(Vec::new());
        };
        if ctx.sdk().connection().status != ServerConnectionStatus::Connected {
            return Ok(Vec::new());
        }
        let server_key = ServerConnection::key(&conn);
        let rows = self
            .backend
            .list_scoped(
                &server_key,
                ScopedSessionListInput {
                    scope: scope.clone(),
                    limit: HOME_SESSION_INDEX_LIMIT,
                    order: "desc",
                    parent_id: None,
                    archived: archived_mode,
                },
            )
            .await?;
        self.cache
            .set_scoped_data(&server_key, scope, archived_mode, rows.clone(), (self.now)());
        Ok(rows)
    }

    pub fn indexed_sessions(&self) -> Vec<SessionInfo> {
        let (Some(conn), Some(ctx)) = (self.home.focused_server(), self.home.focused_server_ctx())
        else {
            return Vec::new();
        };
        let key = ServerConnection::key(&conn);
        let mut combined = self.index.sessions();
        if let Some((scope, archived_mode)) = self.current_scope() {
            combined.extend(self.cache.scoped_data(&key, &scope, archived_mode));
        }
        let known = self.backend.known_sessions(&key);
        let merged = merge_home_session_index(&combined, &known, self.archived());
        let applied = ctx.data().mutations().lock().unwrap().apply(&merged);
        retain_home_sessions(applied, HOME_SESSION_LIMIT, (self.now)())
    }

    fn build_records_from(&self, sessions: &[SessionInfo]) -> Vec<HomeSessionRecord> {
        let projects: Vec<LocalProject> = self
            .home
            .projects()
            .iter()
            .map(enriched_to_local_project)
            .collect();
        let ctx = self.home.focused_server_ctx();
        build_home_session_records(BuildHomeSessionRecordsInput {
            sessions,
            project_directories: None,
            projects: &projects,
            resolve_project: Some(|session: &SessionInfo| {
                ctx.as_ref()
                    .and_then(|c| c.projects().for_session(session))
                    .map(|p| enriched_to_local_project(&p))
            }),
        })
    }

    pub fn all_records(&self) -> Vec<HomeSessionRecord> {
        let matched: Vec<SessionInfo> = self
            .indexed_sessions()
            .into_iter()
            .filter(|session| self.dashboard.matches(session))
            .collect();
        self.build_records_from(&matched)
    }

    pub fn search_records(&self) -> Vec<HomeSessionRecord> {
        if self.dashboard.filter().is_some() {
            let filtered = self.dashboard.sessions();
            self.build_records_from(&filtered)
        } else {
            self.all_records()
        }
    }

    pub fn records(&self) -> Vec<HomeSessionRecord> {
        if self.dashboard.filter().is_some() {
            self.search_records()
        } else {
            self.all_records()
                .into_iter()
                .take(HOME_SESSION_LIMIT)
                .collect()
        }
    }

    pub fn groups(&self) -> Vec<HomeSessionGroup> {
        group_sessions(
            &self.records(),
            &self.language,
            (self.now)(),
            self.tz_offset_ms,
        )
    }

    pub fn loading(&self) -> bool {
        if self.dashboard.filter().is_some() {
            self.dashboard.pending()
        } else {
            self.index.loading()
        }
    }

    // --- location.* ---

    pub fn location(&self, record: &HomeSessionRecord) -> HomeSessionLocation {
        let branch = self.home.focused_server().and_then(|conn| {
            let key = ServerConnection::key(&conn);
            self.backend.vcs_branch(&key, &record.session.location)
        });
        home_session_location(record.session.location.directory.as_str(), branch.as_deref())
    }

    pub async fn sync_locations(&self, record: Option<&HomeSessionRecord>) {
        if !self.is_desktop() {
            return;
        }
        let (Some(conn), Some(_ctx)) = (self.home.focused_server(), self.home.focused_server_ctx())
        else {
            return;
        };
        let key = ServerConnection::key(&conn);
        if let Some(record) = record {
            let _ = self.backend.sync_vcs(&key, &record.session.location).await;
            return;
        }

        let mut order: Vec<String> = Vec::new();
        let mut locations: HashMap<String, location::Ref> = HashMap::new();
        for item in self.records() {
            let loc_key = path_key(item.session.location.directory.as_str());
            if !locations.contains_key(&loc_key) {
                order.push(loc_key.clone());
            }
            locations.insert(loc_key, item.session.location);
        }
        for loc_key in order {
            if let Some(loc) = locations.remove(&loc_key) {
                let _ = self.backend.sync_vcs(&key, &loc).await;
            }
        }
    }

    /// Prefetches the top 2 visible sessions once per `(server, sessionID)` pair
    /// (mirrors the prefetch `createEffect` in `controller.tsx`).
    pub async fn prefetch_top_sessions(&self) -> Vec<String> {
        let (Some(conn), Some(_ctx)) = (self.home.focused_server(), self.home.focused_server_ctx())
        else {
            return Vec::new();
        };
        let server_key = ServerConnection::key(&conn);
        let records = self.records();
        let to_sync: Vec<String> = {
            let mut state = self.state.lock().unwrap();
            let mut batch = Vec::new();
            for record in records.into_iter().take(HOME_SESSION_PREFETCH_COUNT) {
                let cache_key = format!("{server_key}\0{}", record.session.id.as_str());
                if state.prefetched.insert(cache_key) {
                    batch.push(record.session.id.as_str().to_owned());
                }
            }
            batch
        };
        for id in &to_sync {
            let _ = self.backend.sync_session(&server_key, id).await;
        }
        to_sync
    }

    // --- session.* ---

    pub fn show_project_name(&self) -> bool {
        self.home.selected_project().is_none()
    }

    pub fn server(&self) -> Option<ServerConnectionKey> {
        self.home.selection_value().server
    }

    pub fn can_create(&self) -> bool {
        self.home.new_session_project().is_some()
    }

    pub fn create(&self) -> Option<DraftTab> {
        self.home.open_new_session()
    }

    pub async fn lookup(&self, session_id: &str) -> Result<Option<HomeSessionRecord>, Value> {
        if self.dashboard.filter().is_some() {
            return Ok(self
                .search_records()
                .into_iter()
                .find(|record| record.session.id.as_str() == session_id));
        }
        let (Some(conn), Some(_ctx)) = (self.home.focused_server(), self.home.focused_server_ctx())
        else {
            return Ok(None);
        };
        let server_key = ServerConnection::key(&conn);
        let result = self.backend.get_session(&server_key, session_id).await?;
        if !self.dashboard.matches(&result) {
            return Ok(None);
        }
        if result.time.archived.is_some() != self.archived() {
            return Ok(None);
        }
        Ok(self.build_records_from(&[result]).into_iter().next())
    }

    pub fn open(&self, session: &SessionInfo, options: OpenSessionOptions) {
        let local_projects: Vec<LocalProject> = self
            .home
            .projects()
            .iter()
            .map(enriched_to_local_project)
            .collect();
        let project = home_project_for_session(session, &local_projects);
        let (Some(conn), Some(ctx)) = (self.home.focused_server(), self.home.focused_server_ctx())
        else {
            return;
        };
        let conn_key = ServerConnection::key(&conn);
        let directory = project
            .map(|p| p.worktree.as_str())
            .unwrap_or(session.location.directory.as_str());

        if !options.background {
            let backend = Arc::clone(&self.backend);
            let key_clone = conn_key.clone();
            let id_clone = session.id.as_str().to_owned();
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                handle.spawn(async move {
                    let _ = backend.sync_session_messages(&key_clone, &id_clone).await;
                });
            }
        }

        {
            let mut tabs = self.tabs.lock().unwrap();
            let tab = tabs.add_session_tab(SessionTab {
                server: conn_key.clone(),
                session_id: session.id.as_str().to_owned(),
                route_session_id: None,
                route_parent_id: None,
            });
            if !options.background {
                tabs.select(&tab);
            }
        }
        self.backend.remember_session(&conn_key, session.clone());
        ctx.projects().open(directory);
        if !options.background {
            ctx.projects().touch(directory);
        }
    }

    pub async fn archive(&self, session: &SessionInfo) {
        let (Some(conn), Some(_ctx)) = (self.home.focused_server(), self.home.focused_server_ctx())
        else {
            return;
        };
        let conn_key = ServerConnection::key(&conn);
        let restore = session.time.archived.is_some();

        let report_failure = |cause: Value| {
            let title = self.language.t("common.requestFailed", None);
            let description = error_message(&cause, &title);
            if let Some(ref on_toast) = self.on_toast {
                on_toast(AppToastOptions {
                    title: Some(title),
                    description: Some(description),
                    ..AppToastOptions::default()
                });
            }
        };

        if restore {
            match self
                .backend
                .archive_session(&conn_key, session.id.as_str(), false)
                .await
            {
                Ok(()) => self.cache.invalidate_server(&conn_key),
                Err(cause) => report_failure(cause),
            }
            return;
        }

        let backend = Arc::clone(&self.backend);
        let cache = self.cache.clone();
        let key_for_update = conn_key.clone();
        let on_removed = self.on_tabs_removed.clone();

        archive_home_session(ArchiveHomeSessionInput {
            server: conn_key,
            session: HomeSessionRef {
                id: session.id.as_str().to_owned(),
                directory: session.location.directory.0.clone(),
            },
            archive: move |session_id| async move {
                backend.archive_session(&key_for_update, &session_id, true).await?;
                cache.invalidate_server(&key_for_update);
                Ok::<(), Value>(())
            },
            remove: || {},
            dispatch: move |event, detail| {
                if let Some(ref cb) = on_removed {
                    cb(event, detail);
                }
            },
            on_error: Some(report_failure),
        })
        .await;
    }

    pub async fn rename(
        &self,
        server: &ServerConnectionKey,
        session: &SessionInfo,
        title: &str,
    ) -> bool {
        let Some(conn) = self
            .home
            .server_list()
            .into_iter()
            .find(|item| ServerConnection::key(item) == *server)
        else {
            return false;
        };
        let _ctx = self.home.server_context(&conn);
        self.rename_action.rename(&conn, session, title).await
    }

    pub async fn export(&self, server: &ServerConnectionKey, session: &SessionInfo) -> bool {
        let Some(conn) = self
            .home
            .server_list()
            .into_iter()
            .find(|item| ServerConnection::key(item) == *server)
        else {
            return false;
        };
        let _ctx = self.home.server_context(&conn);

        let data = match self
            .backend
            .export_session(server, session.id.as_str())
            .await
        {
            Ok(data) => data,
            Err(cause) => {
                self.emit_export_error(&cause);
                return false;
            }
        };

        let filename = session_export_filename(SessionFilenameInput {
            id: data.info.id.as_str(),
            title: data.info.title.as_deref(),
            slug: None,
        });

        match self.backend.save_export(&filename, &data).await {
            Ok(false) => false,
            Ok(true) => {
                let mut params = UiI18nParams::new();
                params.insert("filename".to_owned(), UiI18nParamValue::String(filename));
                if let Some(ref on_toast) = self.on_toast {
                    on_toast(AppToastOptions {
                        variant: Some(ToastVariant::Success),
                        icon: Some("circle-check".to_owned()),
                        title: Some(self.language.t("toast.session.export.success.title", None)),
                        description: Some(
                            self.language
                                .t("toast.session.export.success.description", Some(&params)),
                        ),
                        ..AppToastOptions::default()
                    });
                }
                true
            }
            Err(cause) => {
                self.emit_export_error(&cause);
                false
            }
        }
    }

    fn emit_export_error(&self, cause: &Value) {
        let fallback = self
            .language
            .t("toast.session.export.failed.description", None);
        let description = cause
            .get("message")
            .and_then(Value::as_str)
            .filter(|m| !m.is_empty())
            .map(str::to_owned)
            .unwrap_or(fallback);
        if let Some(ref on_toast) = self.on_toast {
            on_toast(AppToastOptions {
                variant: Some(ToastVariant::Error),
                title: Some(self.language.t("toast.session.export.failed.title", None)),
                description: Some(description),
                ..AppToastOptions::default()
            });
        }
    }

    pub async fn remove(&self, server: &ServerConnectionKey, session: &SessionInfo) -> bool {
        let Some(conn) = self
            .home
            .server_list()
            .into_iter()
            .find(|item| ServerConnection::key(item) == *server)
        else {
            return false;
        };
        let _ctx = self.home.server_context(&conn);
        let ids = session_tree_ids(
            &self.backend.known_sessions(server),
            Some(session.id.as_str()),
        );

        let result = match self
            .backend
            .remove_session(server, session.id.as_str())
            .await
        {
            Ok(()) => {
                let detail = SessionTabsRemovedDetail {
                    server: ServerConnection::key(&conn),
                    directory: session.location.directory.0.clone(),
                    session_ids: ids,
                };
                notify_session_tabs_removed(detail, |event, payload| {
                    if let Some(ref cb) = self.on_tabs_removed {
                        cb(event, payload);
                    }
                });
                true
            }
            Err(cause) => {
                let title = self.language.t("session.delete.failed.title", None);
                let description = error_message(&cause, &title);
                if let Some(ref on_toast) = self.on_toast {
                    on_toast(AppToastOptions {
                        title: Some(title),
                        description: Some(description),
                        ..AppToastOptions::default()
                    });
                }
                false
            }
        };

        self.cache.invalidate_server(server);
        result
    }

    pub fn pinned(&self, session: &SessionInfo) -> bool {
        let Some(server) = self.server() else {
            return false;
        };
        self.layout
            .lock()
            .unwrap()
            .is_pinned(server.as_str(), session.id.as_str())
    }

    pub fn toggle_pin(&self, session: &SessionInfo) {
        let Some(server) = self.server() else {
            return;
        };
        self.layout.lock().unwrap().toggle_pinned(PinnedSession {
            server: server.to_string(),
            session: session.id.as_str().to_owned(),
        });
    }

    pub fn show_delete(&self, server: ServerConnectionKey, session: SessionInfo) {
        if let Some(ref on_dialog) = self.on_dialog {
            on_dialog(HomeSessionsDialogRequest::DeleteSession { server, session });
        }
    }

    /// Creates headless delete-confirmation dialog services mirroring `DeleteDialog`.
    pub fn create_delete_dialog(
        &self,
        server: ServerConnectionKey,
        session: SessionInfo,
        open: BoolAccessorFn,
        close: VoidCallbackFn,
    ) -> DeleteHomeSessionDialogServices {
        let language = self.language.clone();
        let title_opt = session.title.clone();
        let snapshot = shared_source(move || {
            let name = session_title(title_opt.as_deref())
                .map(str::to_owned)
                .unwrap_or_else(|| language.t("command.session.new", None));
            DeleteHomeSessionSnapshot {
                language: shared_language(&language),
                open: open(),
                name,
            }
        });

        DeleteHomeSessionDialogServices {
            snapshot,
            controller: self.clone(),
            server,
            session,
            close_dialog: close,
        }
    }

    // --- tab.* ---

    pub fn tab_is_open(&self, record: &HomeSessionRecord) -> bool {
        let Some(server) = self.server() else {
            return false;
        };
        session_has_open_tab(self.tabs.lock().unwrap().store(), &server, &record.session)
    }

    /// Unregisters `"home.palette"` from the command controller (`onCleanup`).
    pub fn dispose(&self) {
        let reg_id = self.state.lock().unwrap().registration_id.take();
        if let Some(id) = reg_id {
            self.command.lock().unwrap().unregister(id);
        }
    }
}

impl HomeSessionSearchSource for HomeSessionsController {
    fn loading(&self) -> bool {
        HomeSessionsController::loading(self)
    }

    fn search_records(&self) -> Vec<HomeSessionRecord> {
        HomeSessionsController::search_records(self)
    }

    fn lookup(&self, session_id: &str) -> BoxFuture<Result<Option<HomeSessionRecord>, String>> {
        let this = self.clone();
        let id = session_id.to_owned();
        Box::pin(async move {
            this.lookup(&id)
                .await
                .map_err(|cause| error_message(&cause, "Request failed"))
        })
    }

    fn open(&self, session: &SessionInfo, options: OpenSessionOptions) {
        HomeSessionsController::open(self, session, options);
    }
}

/// Constructs a [`HomeSessionsController`] mirroring `createHomeSessionsController`.
pub fn create_home_sessions_controller(
    input: CreateHomeSessionsControllerInput,
) -> HomeSessionsController {
    let cache = input.cache.unwrap_or_default();
    let now: ClockFn = input.now.unwrap_or_else(|| Arc::new(system_now_ms));
    let state = Arc::new(Mutex::new(HomeSessionsControllerState {
        archived: false,
        prefetched: HashSet::new(),
        registration_id: None,
    }));

    let index_home_conn = input.home.clone();
    let index_home_ctx = input.home.clone();
    let index_archived_state = Arc::clone(&state);
    let index = create_home_session_index(CreateHomeSessionIndexInput {
        conn: Arc::new(move || index_home_conn.focused_server()),
        ctx: Arc::new(move || index_home_ctx.focused_server_ctx()),
        archived: Some(Arc::new(move || index_archived_state.lock().unwrap().archived)),
        backend: Arc::clone(&input.backend),
        cache: cache.clone(),
        now: Some(Arc::clone(&now)),
    });

    let rename_action = use_session_rename(SessionRenameInput {
        language: input.language.clone(),
        backend: Arc::clone(&input.backend),
        cache: cache.clone(),
        on_toast: input.on_toast.clone(),
    });

    let controller = HomeSessionsController {
        home: input.home,
        dashboard: input.dashboard,
        layout: input.layout,
        tabs: input.tabs,
        command: Arc::clone(&input.command),
        language: input.language,
        platform: input.platform,
        backend: input.backend,
        cache,
        index,
        rename_action,
        on_dialog: input.on_dialog,
        on_toast: input.on_toast,
        on_tabs_removed: input.on_tabs_removed,
        now,
        tz_offset_ms: input.tz_offset_ms.unwrap_or(0),
        state,
    };

    let cmd_ctrl = controller.clone();
    let reg_id = input.command.lock().unwrap().register(
        Some("home.palette".to_owned()),
        Arc::new(move || {
            let select_ctrl = cmd_ctrl.clone();
            vec![CommandOption {
                id: "command.palette".to_owned(),
                title: cmd_ctrl.language.t("command.palette", None),
                hidden: Some(true),
                on_select: Some(Arc::new(move |_, _| {
                    let (Some(conn), Some(ctx)) = (
                        select_ctrl.home.focused_server(),
                        select_ctrl.home.focused_server_ctx(),
                    ) else {
                        return;
                    };
                    let Some(ref on_dialog) = select_ctrl.on_dialog else {
                        return;
                    };
                    let tabs = Arc::clone(&select_ctrl.tabs);
                    let on_select_session: PaletteSessionSelectFn =
                        Arc::new(move |entry: &CommandPaletteEntry| {
                            let (Some(session_id), Some(entry_dir), Some(server)) = (
                                entry.session_id.as_deref().filter(|s| !s.is_empty()),
                                entry.directory.as_deref().filter(|s| !s.is_empty()),
                                entry.server.clone(),
                            ) else {
                                return;
                            };
                            let directory = entry
                                .project
                                .as_ref()
                                .map(|project| project.worktree.as_str())
                                .unwrap_or(entry_dir);
                            ctx.projects().open(directory);
                            ctx.projects().touch(directory);
                            let mut tabs_guard = tabs.lock().unwrap();
                            let tab = tabs_guard.add_session_tab(SessionTab {
                                server,
                                session_id: session_id.to_owned(),
                                route_session_id: None,
                                route_parent_id: None,
                            });
                            tabs_guard.select(&tab);
                        });
                    on_dialog(HomeSessionsDialogRequest::CommandPalette {
                        server: conn,
                        on_select_session,
                    });
                })),
                ..CommandOption::default()
            }]
        }),
    );

    controller.state.lock().unwrap().registration_id = Some(reg_id);
    controller
}

/// Projected row status mirroring `HomeSessionStatusController` in `home/sessions/controller.tsx`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HomeSessionStatusState {
    pub unread: bool,
    pub loading: bool,
    pub open: bool,
}

/// Computes the headless status tuple for a Home session row (`HomeSessionStatusController`).
pub fn home_session_status_state<D, N>(
    ctx: Option<SessionTabAvatarContext<'_, D, N>>,
    auto_approve_permissions: bool,
    record: &HomeSessionRecord,
    is_open_tab: impl FnOnce(&HomeSessionRecord) -> bool,
) -> HomeSessionStatusState
where
    D: SessionAvatarDataSource + ?Sized,
    N: SessionAvatarNotificationSource + ?Sized,
{
    let avatar = use_session_tab_avatar_state(
        ctx,
        auto_approve_permissions,
        record.session.id.as_str(),
        true,
    );
    HomeSessionStatusState {
        unread: avatar.unread,
        loading: avatar.loading,
        open: is_open_tab(record),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::drilldown::{
        AttentionResponse, CreateHomeDrilldownInput, HomeDrilldownApi, HomeDrilldownFilter,
        ModelSessionsPage, ModelSessionsParams, SessionStatsParams, SessionStatsReport,
        create_home_drilldown,
    };
    use crate::home::model::{CreateHomeControllerInput, HomeSessionEffects, create_home_controller};
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase};
    use crate::runtime::server::registry::{ServersRegistryOptions, create_servers_registry};
    use crate::runtime::server::runtime::{GlobalRuntime, GlobalRuntimeConfig};
    use crate::schema::money::USD;
    use crate::schema::project;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session::Time;
    use crate::schema::session_id::SessionID;
    use crate::schema::token_usage;
    use crate::shell::commands::command::CommandSource;
    use crate::shell::commands::palette::CommandPaletteEntryType;
    use crate::shell::state::layout::{HomeProjectSelection, initial_layout};
    use crate::shell::titlebar::session_events::SESSION_TABS_REMOVED_EVENT;
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn http_server(url: &str) -> ServerConnectionAny {
        ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_owned(),
            http: ServerHttpBase {
                url: url.to_owned(),
                password: None,
            },
            display_name: None,
            label: None,
        })
    }

    fn make_session(
        id: &str,
        dir: &str,
        title: Option<&str>,
        updated: i64,
        parent: Option<&str>,
        archived: Option<i64>,
    ) -> SessionInfo {
        let parse_id = |s: &str| serde_json::from_value::<SessionID>(json!(s)).unwrap();
        SessionInfo {
            id: parse_id(id),
            parent_id: parent.map(parse_id),
            fork: None,
            project_id: project::ID::new("prj_1"),
            agent: None,
            model: None,
            cost: USD::ZERO,
            tokens: token_usage::Info::default(),
            outcome: None,
            time: Time {
                created: DateTimeUtcFromMillis(updated - 1000),
                updated: DateTimeUtcFromMillis(updated),
                idle: None,
                viewed: None,
                archived: archived.map(DateTimeUtcFromMillis),
            },
            title: title.map(str::to_owned),
            share: None,
            location: location::Ref {
                directory: AbsolutePath::new(dir),
                workspace_id: None,
            },
            subpath: None,
            metadata: None,
            permissions: None,
            revert: None,
        }
    }

    fn test_language() -> LanguageContext {
        let lang = LanguageContext::default();
        lang.insert_messages([
            ("common.requestFailed", "Request failed"),
            ("common.close", "Close"),
            ("command.palette", "Command palette"),
            ("command.session.new", "New session"),
            ("home.sessions.group.today", "Today"),
            ("home.sessions.group.yesterday", "Yesterday"),
            ("home.sessions.group.week", "This week"),
            ("home.sessions.group.older", "Older"),
            ("sidebar.project.recentSessions", "Recent sessions"),
            ("session.delete.failed.title", "Delete failed"),
            ("toast.session.export.success.title", "Exported"),
            ("toast.session.export.success.description", "Saved {{filename}}"),
            ("toast.session.export.failed.title", "Export failed"),
            ("toast.session.export.failed.description", "Could not export"),
        ]);
        lang
    }

    #[derive(Default)]
    struct StubDrilldownApi {
        active: Mutex<BTreeMap<String, Value>>,
        cached: Mutex<HashMap<String, SessionInfo>>,
    }

    impl HomeDrilldownApi for StubDrilldownApi {
        fn session_stats(
            &self,
            _params: SessionStatsParams,
        ) -> BoxFuture<Result<SessionStatsReport, String>> {
            Box::pin(async { Ok(SessionStatsReport::default()) })
        }

        fn session_active(&self) -> BoxFuture<Result<BTreeMap<String, Value>, String>> {
            let map = self.active.lock().unwrap().clone();
            Box::pin(async move { Ok(map) })
        }

        fn server_attention(&self) -> BoxFuture<Result<AttentionResponse, String>> {
            Box::pin(async { Ok(AttentionResponse::default()) })
        }

        fn session_get(&self, session_id: &str) -> BoxFuture<Result<SessionInfo, String>> {
            let found = self.cached.lock().unwrap().get(session_id).cloned();
            Box::pin(async move { found.ok_or_else(|| "not found".to_owned()) })
        }

        fn session_model_sessions(
            &self,
            _params: ModelSessionsParams,
        ) -> BoxFuture<Result<ModelSessionsPage, String>> {
            Box::pin(async { Ok(ModelSessionsPage::default()) })
        }

        fn cached_session(&self, session_id: &str) -> Option<SessionInfo> {
            self.cached.lock().unwrap().get(session_id).cloned()
        }

        fn vcs_branch(&self, _directory: &str) -> Option<String> {
            None
        }
    }

    #[derive(Default)]
    struct StubBackend {
        index_sessions: Mutex<Vec<SessionInfo>>,
        scoped_sessions: Mutex<Vec<SessionInfo>>,
        known: Mutex<Vec<SessionInfo>>,
        remote_get: Mutex<HashMap<String, SessionInfo>>,
        branches: Mutex<HashMap<String, String>>,
        synced_sessions: Mutex<Vec<String>>,
        synced_messages: Mutex<Vec<String>>,
        synced_vcs: Mutex<Vec<String>>,
        invalidated_sessions: Mutex<Vec<String>>,
        archived_calls: Mutex<Vec<(String, bool)>>,
        removed_calls: Mutex<Vec<String>>,
        rename_error: Mutex<Option<Value>>,
        remove_error: Mutex<Option<Value>>,
        archive_error: Mutex<Option<Value>>,
        export_saved: Mutex<bool>,
        export_error: Mutex<Option<Value>>,
    }

    impl HomeSessionsBackend for StubBackend {
        fn list_index(
            &self,
            _server: &ServerConnectionKey,
            _input: HomeSessionListInput,
        ) -> BoxFuture<Result<SessionsPageResponse, Value>> {
            let data = self.index_sessions.lock().unwrap().clone();
            Box::pin(async move {
                Ok(SessionsPageResponse {
                    data,
                    next_cursor: None,
                })
            })
        }

        fn list_scoped(
            &self,
            _server: &ServerConnectionKey,
            _input: ScopedSessionListInput,
        ) -> BoxFuture<Result<Vec<SessionInfo>, Value>> {
            let data = self.scoped_sessions.lock().unwrap().clone();
            Box::pin(async move { Ok(data) })
        }

        fn known_sessions(&self, _server: &ServerConnectionKey) -> Vec<SessionInfo> {
            self.known.lock().unwrap().clone()
        }

        fn get_known_session(
            &self,
            _server: &ServerConnectionKey,
            session_id: &str,
        ) -> Option<SessionInfo> {
            self.known
                .lock()
                .unwrap()
                .iter()
                .find(|s| s.id.as_str() == session_id)
                .cloned()
        }

        fn remember_session(&self, _server: &ServerConnectionKey, session: SessionInfo) {
            let mut known = self.known.lock().unwrap();
            if let Some(existing) = known.iter_mut().find(|s| s.id == session.id) {
                *existing = session;
            } else {
                known.push(session);
            }
        }

        fn invalidate_session(&self, _server: &ServerConnectionKey, session_id: &str) {
            self.invalidated_sessions
                .lock()
                .unwrap()
                .push(session_id.to_owned());
        }

        fn sync_session(
            &self,
            _server: &ServerConnectionKey,
            session_id: &str,
        ) -> BoxFuture<Result<(), Value>> {
            self.synced_sessions
                .lock()
                .unwrap()
                .push(session_id.to_owned());
            Box::pin(async { Ok(()) })
        }

        fn sync_session_messages(
            &self,
            _server: &ServerConnectionKey,
            session_id: &str,
        ) -> BoxFuture<Result<(), Value>> {
            self.synced_messages
                .lock()
                .unwrap()
                .push(session_id.to_owned());
            Box::pin(async { Ok(()) })
        }

        fn get_session(
            &self,
            _server: &ServerConnectionKey,
            session_id: &str,
        ) -> BoxFuture<Result<SessionInfo, Value>> {
            let found = self.remote_get.lock().unwrap().get(session_id).cloned();
            Box::pin(async move { found.ok_or_else(|| json!({ "message": "not found" })) })
        }

        fn update_session_title(
            &self,
            _server: &ServerConnectionKey,
            _session_id: &str,
            _title: &str,
        ) -> BoxFuture<Result<(), Value>> {
            let err = self.rename_error.lock().unwrap().clone();
            Box::pin(async move {
                match err {
                    Some(e) => Err(e),
                    None => Ok(()),
                }
            })
        }

        fn remove_session(
            &self,
            _server: &ServerConnectionKey,
            session_id: &str,
        ) -> BoxFuture<Result<(), Value>> {
            let err = self.remove_error.lock().unwrap().clone();
            let id = session_id.to_owned();
            if err.is_none() {
                self.removed_calls.lock().unwrap().push(id);
            }
            Box::pin(async move {
                match err {
                    Some(e) => Err(e),
                    None => Ok(()),
                }
            })
        }

        fn archive_session(
            &self,
            _server: &ServerConnectionKey,
            session_id: &str,
            archived: bool,
        ) -> BoxFuture<Result<(), Value>> {
            let err = self.archive_error.lock().unwrap().clone();
            let id = session_id.to_owned();
            if err.is_none() {
                self.archived_calls.lock().unwrap().push((id, archived));
            }
            Box::pin(async move {
                match err {
                    Some(e) => Err(e),
                    None => Ok(()),
                }
            })
        }

        fn vcs_branch(&self, _server: &ServerConnectionKey, loc: &location::Ref) -> Option<String> {
            self.branches.lock().unwrap().get(loc.directory.as_str()).cloned()
        }

        fn sync_vcs(
            &self,
            _server: &ServerConnectionKey,
            loc: &location::Ref,
        ) -> BoxFuture<Result<(), Value>> {
            self.synced_vcs
                .lock()
                .unwrap()
                .push(loc.directory.0.clone());
            Box::pin(async { Ok(()) })
        }

        fn export_session(
            &self,
            _server: &ServerConnectionKey,
            session_id: &str,
        ) -> BoxFuture<Result<SessionExportData, Value>> {
            let err = self.export_error.lock().unwrap().clone();
            let info = self
                .get_known_session(&ServerConnectionKey::make("local"), session_id)
                .unwrap_or_else(|| make_session(session_id, "/repo", Some("Export Me"), 10, None, None));
            Box::pin(async move {
                if let Some(e) = err {
                    return Err(e);
                }
                Ok(SessionExportData {
                    info,
                    messages: Vec::new(),
                })
            })
        }

        fn save_export(
            &self,
            _filename: &str,
            _data: &SessionExportData,
        ) -> BoxFuture<Result<bool, Value>> {
            let saved = *self.export_saved.lock().unwrap();
            Box::pin(async move { Ok(saved) })
        }
    }

    struct TestHarness {
        controller: HomeSessionsController,
        home: HomeController,
        dashboard: HomeDrilldown,
        backend: Arc<StubBackend>,
        tabs: Arc<Mutex<TabsController>>,
        command: Arc<Mutex<CommandController>>,
        toasts: Arc<Mutex<Vec<AppToastOptions>>>,
        removed_events: Arc<Mutex<Vec<(&'static str, SessionTabsRemovedDetail)>>>,
        dialogs: Arc<Mutex<Vec<HomeSessionsDialogRequest>>>,
        server: ServerConnectionAny,
        server_key: ServerConnectionKey,
    }

    fn setup_harness(platform: PlatformKind, now_ms: i64) -> TestHarness {
        let server = http_server("http://127.0.0.1:4096");
        let server_key = ServerConnection::key(&server);
        let servers = Arc::new(create_servers_registry(ServersRegistryOptions {
            canonical_local_server: None,
            servers: vec![server.clone()],
            initial_state: Default::default(),
            hydrated: true,
        }));
        let global = GlobalRuntime::new(GlobalRuntimeConfig {
            owner_id: Some(1),
            servers: Arc::clone(&servers),
            language: test_language(),
            timeline_detail: None,
            platform_kind: platform,
            window_id: None,
            version: None,
            storage: None,
            fetch: None,
            initial_models: None,
            on_toast: None,
            api_factory: None,
            data_factory: None,
            persist_factory: None,
            now: None,
        })
        .unwrap();

        let ctx = global.ensure_server_ctx(&server);
        ctx.sdk()
            .set_connection_state(ServerConnectionStatus::Connected, 0, None);
        ctx.projects().open("/repo/alpha");

        let mut layout_state = initial_layout(Some(server_key.clone()));
        layout_state.home.selection = HomeProjectSelection {
            server: Some(server_key.clone()),
            directory: None,
        };
        let layout = Arc::new(Mutex::new(LayoutController::new(layout_state)));
        let tabs = Arc::new(Mutex::new(TabsController::new()));
        let home = create_home_controller(CreateHomeControllerInput {
            layout: Arc::clone(&layout),
            global,
            servers,
            tabs: Arc::clone(&tabs),
            effects: HomeSessionEffects::default(),
        });

        let drilldown_api = Arc::new(StubDrilldownApi::default());
        let dashboard = create_home_drilldown(CreateHomeDrilldownInput {
            home: home.clone(),
            api: drilldown_api,
            timezone: Some("UTC".to_owned()),
            tz_offset_minutes: Some(0),
            now: Some(Arc::new(move || now_ms)),
        });

        let backend = Arc::new(StubBackend::default());
        *backend.export_saved.lock().unwrap() = true;
        let command = Arc::new(Mutex::new(CommandController::new()));
        let toasts = Arc::new(Mutex::new(Vec::<AppToastOptions>::new()));
        let removed_events = Arc::new(Mutex::new(Vec::new()));
        let dialogs = Arc::new(Mutex::new(Vec::new()));

        let toast_cb = Arc::clone(&toasts);
        let removed_cb = Arc::clone(&removed_events);
        let dialog_cb = Arc::clone(&dialogs);

        let controller = create_home_sessions_controller(CreateHomeSessionsControllerInput {
            home: home.clone(),
            dashboard: dashboard.clone(),
            layout,
            tabs: Arc::clone(&tabs),
            command: Arc::clone(&command),
            language: test_language(),
            platform,
            backend: backend.clone(),
            cache: None,
            on_dialog: Some(Arc::new(move |req| {
                dialog_cb.lock().unwrap().push(req);
            })),
            on_toast: Some(Arc::new(move |toast| {
                toast_cb.lock().unwrap().push(toast);
            })),
            on_tabs_removed: Some(Arc::new(move |event, detail| {
                removed_cb.lock().unwrap().push((event, detail));
            })),
            now: Some(Arc::new(move || now_ms)),
            tz_offset_ms: Some(0),
        });

        TestHarness {
            controller,
            home,
            dashboard,
            backend,
            tabs,
            command,
            toasts,
            removed_events,
            dialogs,
            server,
            server_key,
        }
    }

    #[tokio::test]
    async fn fetches_index_groups_by_day_prefetches_top_two_and_syncs_vcs() {
        let day_ms: i64 = 86_400_000;
        let now = 20_000 * day_ms + 12 * 3_600_000;
        let h = setup_harness(PlatformKind::Desktop, now);

        let s_today = make_session("ses_1", "/repo/alpha", Some("Today work"), now - 10_000, None, None);
        let s_yday = make_session("ses_2", "/repo/alpha", Some("Yesterday work"), now - day_ms, None, None);
        let s_old = make_session("ses_3", "/repo/beta", Some("Old work"), now - 20 * day_ms, None, None);
        *h.backend.index_sessions.lock().unwrap() =
            vec![s_today.clone(), s_yday.clone(), s_old.clone()];
        h.backend
            .branches
            .lock()
            .unwrap()
            .insert("/repo/alpha".to_owned(), "main".to_owned());

        assert!(h.controller.loading());
        h.controller.index().fetch().await.unwrap();
        assert!(!h.controller.loading());

        let groups = h.controller.groups();
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0].id, NavigationDay::Today);
        assert_eq!(groups[0].title, "Today");
        assert_eq!(groups[1].id, NavigationDay::Yesterday);
        assert_eq!(groups[1].title, "Yesterday");
        assert_eq!(groups[2].id, NavigationDay::Older);
        assert_eq!(groups[2].title, "Older");

        // A lone Older group reads as "Recent sessions".
        let lone_only = vec![h.controller.records()[2].clone()];
        let lone_groups = group_sessions(&lone_only, h.controller.language(), now, 0);
        assert_eq!(lone_groups.len(), 1);
        assert_eq!(lone_groups[0].id, NavigationDay::Older);
        assert_eq!(lone_groups[0].title, "Recent sessions");

        // Location combines worktree filename and VCS branch.
        let loc = h.controller.location(&h.controller.records()[0]);
        assert_eq!(loc.worktree, "alpha");
        assert_eq!(loc.branch.as_deref(), Some("main"));

        // sync_locations deduplicates directories on desktop.
        h.controller.sync_locations(None).await;
        assert_eq!(
            *h.backend.synced_vcs.lock().unwrap(),
            vec!["/repo/alpha", "/repo/beta"]
        );

        // Prefetch only syncs the first 2 records once.
        let first_batch = h.controller.prefetch_top_sessions().await;
        assert_eq!(first_batch, vec!["ses_1", "ses_2"]);
        assert_eq!(
            *h.backend.synced_sessions.lock().unwrap(),
            vec!["ses_1", "ses_2"]
        );
        let second_batch = h.controller.prefetch_top_sessions().await;
        assert!(second_batch.is_empty());

        // Selecting a project enables scoped fetching and updates show_project_name / can_create.
        assert!(h.controller.show_project_name());
        assert!(h.controller.can_create());
        h.home.set_selection(HomeProjectSelection {
            server: Some(h.server_key.clone()),
            directory: Some("/repo/alpha".to_owned()),
        });
        assert!(!h.controller.show_project_name());
        let scoped_session = make_session(
            "ses_scoped",
            "/repo/alpha",
            Some("Scoped"),
            now - 5_000,
            None,
            None,
        );
        *h.backend.scoped_sessions.lock().unwrap() = vec![scoped_session];
        let scoped_rows = h.controller.fetch_scoped().await.unwrap();
        assert_eq!(scoped_rows.len(), 1);
        assert!(
            h.controller
                .records()
                .iter()
                .any(|r| r.session.id.as_str() == "ses_scoped")
        );
    }

    #[tokio::test]
    async fn renames_updates_cache_and_handles_noop_and_failure_toasts() {
        let now = 20_000 * 86_400_000;
        let h = setup_harness(PlatformKind::Desktop, now);
        let session = make_session("ses_1", "/repo/alpha", Some("Original"), now, None, None);
        *h.backend.index_sessions.lock().unwrap() = vec![session.clone()];
        *h.backend.known.lock().unwrap() = vec![session.clone()];
        h.controller.index().fetch().await.unwrap();

        // Blank or unchanged title is a successful no-op.
        assert!(h.controller.rename(&h.server_key, &session, "   ").await);
        assert!(h.controller.rename(&h.server_key, &session, "Original").await);
        assert!(h.backend.invalidated_sessions.lock().unwrap().is_empty());

        // Valid rename updates known cache, invalidates+syncs, and patches query cache.
        assert!(
            h.controller
                .rename(&h.server_key, &session, "  Renamed  ")
                .await
        );
        assert_eq!(
            h.backend
                .get_known_session(&h.server_key, "ses_1")
                .and_then(|s| s.title)
                .as_deref(),
            Some("Renamed")
        );
        assert_eq!(
            h.controller.cache().index_data(&h.server_key, false)[0]
                .title
                .as_deref(),
            Some("Renamed")
        );
        assert_eq!(*h.backend.invalidated_sessions.lock().unwrap(), vec!["ses_1"]);

        // Error surfaces a toast and returns false.
        *h.backend.rename_error.lock().unwrap() = Some(json!({ "message": "conflict" }));
        assert!(!h.controller.rename(&h.server_key, &session, "Other").await);
        let toasts = h.toasts.lock().unwrap();
        assert_eq!(toasts.len(), 1);
        assert_eq!(toasts[0].title.as_deref(), Some("Request failed"));
        assert_eq!(toasts[0].description.as_deref(), Some("conflict"));
    }

    #[tokio::test]
    async fn removes_session_tree_notifies_tabs_archives_and_restores_and_exports() {
        let now = 20_000 * 86_400_000;
        let h = setup_harness(PlatformKind::Desktop, now);
        let root = make_session("ses_root", "/repo/alpha", Some("Root Session"), now, None, None);
        let child = make_session(
            "ses_child",
            "/repo/alpha",
            Some("Child"),
            now,
            Some("ses_root"),
            None,
        );
        let archived = make_session(
            "ses_arch",
            "/repo/alpha",
            Some("Archived"),
            now,
            None,
            Some(now - 500),
        );
        *h.backend.known.lock().unwrap() = vec![root.clone(), child, archived.clone()];

        // Archive dispatches session-tabs-removed and invalidates query cache.
        h.controller.archive(&root).await;
        assert_eq!(
            *h.backend.archived_calls.lock().unwrap(),
            vec![("ses_root".to_owned(), true)]
        );
        assert_eq!(h.removed_events.lock().unwrap().len(), 1);
        assert_eq!(h.controller.cache().invalidation_count(&h.server_key), 1);

        // Restore does NOT dispatch session-tabs-removed, only archives(false) + invalidates.
        h.controller.archive(&archived).await;
        assert_eq!(h.removed_events.lock().unwrap().len(), 1);
        assert_eq!(h.controller.cache().invalidation_count(&h.server_key), 2);

        // Export saves and emits success toast; cancelling emits no toast.
        assert!(h.controller.export(&h.server_key, &root).await);
        assert_eq!(h.toasts.lock().unwrap().len(), 1);
        assert_eq!(
            h.toasts.lock().unwrap()[0].description.as_deref(),
            Some("Saved root-session.json")
        );

        *h.backend.export_saved.lock().unwrap() = false;
        assert!(!h.controller.export(&h.server_key, &root).await);
        assert_eq!(h.toasts.lock().unwrap().len(), 1);

        // Delete dialog confirms removal, notifies full session tree IDs, and closes dialog.
        let open_flag = Arc::new(AtomicBool::new(true));
        let open_read = Arc::clone(&open_flag);
        let open_close = Arc::clone(&open_flag);
        let delete_dialog = h.controller.create_delete_dialog(
            h.server_key.clone(),
            root.clone(),
            Arc::new(move || open_read.load(Ordering::SeqCst)),
            Arc::new(move || open_close.store(false, Ordering::SeqCst)),
        );
        assert_eq!(delete_dialog.snapshot.get_snapshot().name, "Root Session");
        assert!(delete_dialog.confirm().await);
        assert!(!delete_dialog.snapshot.get_snapshot().open);

        let removed = h.removed_events.lock().unwrap();
        assert_eq!(removed.len(), 2);
        assert_eq!(removed[1].0, SESSION_TABS_REMOVED_EVENT);
        assert_eq!(removed[1].1.session_ids, vec!["ses_root", "ses_child"]);
        assert_eq!(*h.backend.removed_calls.lock().unwrap(), vec!["ses_root"]);
        assert_eq!(h.controller.cache().invalidation_count(&h.server_key), 3);
    }

    #[tokio::test]
    async fn opens_tabs_pins_looks_up_and_wires_home_palette_command() {
        let now = 20_000 * 86_400_000;
        let h = setup_harness(PlatformKind::Desktop, now);
        let s1 = make_session("ses_open", "/repo/alpha", Some("Open me"), now, None, None);
        let s_arch = make_session(
            "ses_archived",
            "/repo/alpha",
            Some("Old"),
            now,
            None,
            Some(now),
        );
        h.backend
            .remote_get
            .lock()
            .unwrap()
            .insert("ses_open".to_owned(), s1.clone());
        h.backend
            .remote_get
            .lock()
            .unwrap()
            .insert("ses_archived".to_owned(), s_arch.clone());

        // Lookup respects archived filter.
        assert!(h.controller.lookup("ses_open").await.unwrap().is_some());
        assert!(h.controller.lookup("ses_archived").await.unwrap().is_none());
        h.controller.toggle_archived();
        assert!(h.controller.lookup("ses_archived").await.unwrap().is_some());
        h.controller.toggle_archived();

        // Pinning toggles on layout controller.
        assert!(!h.controller.pinned(&s1));
        h.controller.toggle_pin(&s1);
        assert!(h.controller.pinned(&s1));

        // Open background adds tab without selecting; foreground selects and touches project.
        let rec = h.controller.lookup("ses_open").await.unwrap().unwrap();
        assert!(!h.controller.tab_is_open(&rec));
        h.controller.open(&s1, OpenSessionOptions { background: true });
        assert!(h.controller.tab_is_open(&rec));
        assert!(h.tabs.lock().unwrap().last_navigated().is_none());
        h.controller
            .open(&s1, OpenSessionOptions { background: false });
        tokio::task::yield_now().await;
        assert!(h.tabs.lock().unwrap().last_navigated().is_some());
        assert_eq!(
            *h.backend.synced_messages.lock().unwrap(),
            vec!["ses_open"]
        );

        // Command palette command triggers HomeSessionsDialogRequest::CommandPalette and opens selected session.
        assert!(h.command.lock().unwrap().trigger(
            "command.palette",
            Some(CommandSource::Palette),
            None
        ));
        let req = h.dialogs.lock().unwrap().pop().expect("palette dialog emitted");
        match req {
            HomeSessionsDialogRequest::CommandPalette {
                server,
                on_select_session,
            } => {
                assert_eq!(server, h.server);
                on_select_session(&CommandPaletteEntry {
                    id: "session:ses_pal".to_owned(),
                    entry_type: CommandPaletteEntryType::Session,
                    title: "Palette Session".to_owned(),
                    description: None,
                    keybind: None,
                    category: "Session".to_owned(),
                    option: None,
                    path: None,
                    directory: Some("/repo/palette".to_owned()),
                    session_id: Some("ses_pal".to_owned()),
                    server: Some(h.server_key.clone()),
                    project: None,
                    archived: None,
                    updated: None,
                });
            }
            HomeSessionsDialogRequest::DeleteSession { .. } => panic!("unexpected dialog"),
        }
        assert!(
            h.tabs
                .lock()
                .unwrap()
                .store()
                .iter()
                .any(|t| matches!(t, crate::shell::tabs::tabs::Tab::Session(s) if s.session_id == "ses_pal"))
        );

        // Drilldown filter routes loading/records to dashboard.
        h.dashboard.select(Some(HomeDrilldownFilter::Running));
        assert!(h.controller.records().is_empty());

        // Dispose unregisters home.palette.
        h.controller.dispose();
        assert!(h.command.lock().unwrap().options().is_empty());
    }

    #[test]
    fn home_session_status_state_combines_avatar_and_open_tab_flag() {
        let s = make_session("ses_1", "/repo/alpha", Some("Test"), 10, None, None);
        let rec = HomeSessionRecord {
            session: s,
            project: LocalProject {
                id: Some("prj_1".to_owned()),
                name: Some("Alpha".to_owned()),
                worktree: "/repo/alpha".to_owned(),
                sandboxes: Vec::new(),
                expanded: true,
            },
            project_name: "Alpha".to_owned(),
        };

        struct DummyData;
        impl SessionAvatarDataSource for DummyData {
            fn session_list(&self) -> Vec<SessionInfo> {
                Vec::new()
            }
            fn session_family(&self, _: &str) -> Vec<String> {
                Vec::new()
            }
            fn session_get(&self, _: &str) -> Option<SessionInfo> {
                None
            }
            fn session_root(&self, _: &str) -> Option<String> {
                None
            }
            fn session_status(&self, _: &str) -> &str {
                "idle"
            }
            fn session_pending_list(
                &self,
                _: &str,
            ) -> Vec<crate::shell::layout::project_avatar_state::PendingInboxItem> {
                Vec::new()
            }
            fn session_permissions(&self, _: &str) -> Option<&[crate::schema::permission::Request]> {
                None
            }
            fn session_forms(&self, _: &str) -> Option<&[crate::schema::form::Info]> {
                None
            }
        }

        struct DummyNotif;
        impl SessionAvatarNotificationSource for DummyNotif {
            fn session_unseen_count(&self, _: &str) -> usize {
                0
            }
            fn session_unseen_has_error(&self, _: &str) -> bool {
                false
            }
        }

        let status = home_session_status_state::<DummyData, DummyNotif>(None, false, &rec, |_| true);
        assert_eq!(
            status,
            HomeSessionStatusState {
                unread: false,
                loading: false,
                open: true,
            }
        );
        assert_eq!(home_session_search_key(&rec), "/repo/alpha:ses_1");
    }
}
