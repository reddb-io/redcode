//! 1:1 port of `packages/app/src/runtime/extension/mounted-session.ts`.
//!
//! The routed session as extensions see it: one frozen object per routed session, a new one each
//! time the screen routes another session (or the same session moves directory/tab), and the
//! [`SessionScreen`] that owns the route-following files, comments, and composer.

use crate::composer::comments::{CommentFocus, CommentsContext, NewLineComment};
use crate::composer::persistence::{CommentUpdate, ComposerPersistence, ContextItem};
use crate::gui_extensions::sdk::core::OnceCleanup;
use crate::gui_extensions::sdk::host_apis::{
    BackgroundTask, Comment, CommentInput, CommentRef, CommentSlot, Comments, Composer,
    ComposerPart, ComposerPatch, FileNode, FileScrollOffset, FileSearchKind, FileSearchOptions,
    FileState, FileSyncOptions, FileTreeDirState, FileTreeExpandOptions, FileTreeSyncOptions,
    Files, FilesScroll, FilesSelection, FilesTree, HostFuture, LineRange, ListedProject,
    MountedSession, OpenCodeClient, Project, ProjectIcon, ServerData, ServerRef, SessionInfo,
    SessionRef, SessionScreen, VisitToken, WorktreeDirectory,
};
use crate::gui_extensions::sdk::{
    MountedSession as SdkMountedSession, SessionScreen as SdkSessionScreen,
};
use crate::runtime::extension::host_apis::{
    ExtensionAttachment, OwnerDispose, create_root, has_owner, on_cleanup,
};
use crate::runtime::server::client::ServerConnectionStatus;
use crate::runtime::server::health::ServerHealth;
use crate::runtime::server::registry::{
    ServerConnection, ServerConnectionAny, server_name,
};
use crate::schema::project as schema_project;
use crate::session::model::{SessionModel, SessionProject, session_in_workspace, session_project};
use crate::shell::layout::helpers::SessionProjectLike;
use crate::workspaces::path_key::path_key;
use crate::workspaces::paths::{WorktreeDirectory as PathWorktreeDirectory, WorkspaceProject};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Reactive accessor returning background tasks owned by the composer region.
pub type BackgroundTasksAccessor = Arc<dyn Fn() -> Vec<BackgroundTask> + Send + Sync>;

/// Sidebar project record queried for `MountedSession::listed_project`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListedProjectSource {
    pub worktree: String,
    pub sandboxes: Vec<String>,
    pub name: Option<String>,
    pub icon: Option<ProjectIcon>,
}

/// Workspace file model backend adapted into [`Files`] on [`SessionScreen`].
pub trait MountedFileBackend: Send + Sync {
    fn root(&self) -> &str;
    fn ready(&self) -> bool;
    fn normalize(&self, path: &str) -> String;
    fn absolute(&self, path: &str) -> bool;
    fn get(&self, path: &str) -> Option<FileState>;
    fn not_found(&self, path: &str) -> bool;
    fn load(&self, path: &str, options: Option<FileSyncOptions>) -> HostFuture<Result<(), String>>;
    fn exists(&self, path: &str) -> HostFuture<bool>;
    fn search_files(
        &self,
        query: &str,
        options: Option<FileSearchOptions>,
    ) -> HostFuture<Result<Vec<String>, String>>;
    fn search_files_and_directories(
        &self,
        query: &str,
        options: Option<FileSearchOptions>,
    ) -> HostFuture<Result<Vec<String>, String>>;
    fn selected_lines(&self, path: &str) -> Option<Option<LineRange>>;
    fn set_selected_lines(&self, path: &str, range: Option<LineRange>);
    fn scroll_top(&self, path: &str) -> Option<f64>;
    fn scroll_left(&self, path: &str) -> Option<f64>;
    fn set_scroll_top(&self, path: &str, top: f64);
    fn set_scroll_left(&self, path: &str, left: f64);
    fn tree_children(&self, path: &str) -> Vec<FileNode>;
    fn tree_state(&self, path: &str) -> Option<FileTreeDirState>;
    fn tree_list(&self, path: &str) -> HostFuture<Result<(), String>>;
    fn tree_refresh(&self, path: &str) -> HostFuture<Result<(), String>>;
    fn tree_expand(&self, path: &str, options: Option<FileTreeExpandOptions>);
    fn tree_collapse(&self, path: &str);
}

/// Current-server backend adapted into [`ServerRef`] and [`MountedSession`] reactive getters.
pub trait MountedServerBackend: Send + Sync {
    fn key(&self) -> String;
    fn conn(&self) -> ServerConnectionAny;
    fn url(&self) -> String;
    fn client(&self) -> Arc<dyn OpenCodeClient>;
    fn data(&self) -> Arc<dyn ServerData>;
    fn is_local(&self) -> bool;
    fn health(&self) -> Option<ServerHealth>;
    fn connection_status(&self) -> ServerConnectionStatus;
    fn session_get(&self, id: &str) -> Option<SessionInfo>;
    fn session_creating(&self, id: &str) -> bool;
    fn raw_projects(&self) -> Vec<schema_project::Info>;
    fn synced_projects(&self) -> Vec<Project>;
    fn listed_projects(&self) -> Vec<ListedProjectSource>;
    fn details_for_session(&self, info: &SessionInfo) -> Option<Project>;
}

/// Route fields read from [`SessionModel`] (`identity.sessionID`, `workspace.directory`, `layout.tabKey`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MountedSessionRoute {
    pub id: Option<String>,
    pub directory: String,
    pub tab: Option<String>,
}

impl From<&SessionModel> for MountedSessionRoute {
    fn from(model: &SessionModel) -> Self {
        Self {
            id: model.identity.session_id.clone(),
            directory: model.workspace.directory.clone(),
            tab: model.layout.tab_key.clone(),
        }
    }
}

/// Inputs required by [`create_mounted_session`].
pub struct MountedSessionInput {
    pub route: MountedSessionRoute,
    pub file: Arc<dyn MountedFileBackend>,
    pub comments: Arc<CommentsContext>,
    pub composer: ComposerPersistence,
    pub server: Arc<dyn MountedServerBackend>,
    pub attachment: ExtensionAttachment,
}

// ---------------------------------------------------------------------------
// Route-following Files / Comments / Composer adapters on SessionScreen
// ---------------------------------------------------------------------------

struct MountedFilesSelection {
    backend: Arc<dyn MountedFileBackend>,
}

impl FilesSelection for MountedFilesSelection {
    fn get(&self, path: &str) -> Option<Option<LineRange>> {
        self.backend.selected_lines(path)
    }

    fn set(&self, path: &str, range: Option<LineRange>) {
        self.backend.set_selected_lines(path, range);
    }
}

struct MountedFilesScroll {
    backend: Arc<dyn MountedFileBackend>,
}

impl FilesScroll for MountedFilesScroll {
    fn get(&self, path: &str) -> FileScrollOffset {
        FileScrollOffset {
            top: self.backend.scroll_top(path),
            left: self.backend.scroll_left(path),
        }
    }

    fn set(&self, path: &str, value: FileScrollOffset) {
        if let Some(top) = value.top {
            self.backend.set_scroll_top(path, top);
        }
        if let Some(left) = value.left {
            self.backend.set_scroll_left(path, left);
        }
    }
}

struct MountedFilesTree {
    backend: Arc<dyn MountedFileBackend>,
}

impl FilesTree for MountedFilesTree {
    fn list(&self, path: &str) -> Vec<FileNode> {
        self.backend.tree_children(path)
    }

    fn state(&self, path: &str) -> Option<FileTreeDirState> {
        self.backend.tree_state(path)
    }

    fn sync(&self, path: &str, options: Option<FileTreeSyncOptions>) -> HostFuture<Result<(), String>> {
        if options.is_some_and(|opts| opts.force) {
            self.backend.tree_refresh(path)
        } else {
            self.backend.tree_list(path)
        }
    }

    fn expand(&self, path: &str, options: Option<FileTreeExpandOptions>) {
        self.backend.tree_expand(path, options);
    }

    fn collapse(&self, path: &str) {
        self.backend.tree_collapse(path);
    }
}

struct MountedFilesAdapter {
    backend: Arc<dyn MountedFileBackend>,
    selection: MountedFilesSelection,
    scroll: MountedFilesScroll,
    tree: MountedFilesTree,
}

impl MountedFilesAdapter {
    fn new(backend: Arc<dyn MountedFileBackend>) -> Self {
        Self {
            selection: MountedFilesSelection {
                backend: Arc::clone(&backend),
            },
            scroll: MountedFilesScroll {
                backend: Arc::clone(&backend),
            },
            tree: MountedFilesTree {
                backend: Arc::clone(&backend),
            },
            backend,
        }
    }
}

impl Files for MountedFilesAdapter {
    fn root(&self) -> &str {
        self.backend.root()
    }

    fn ready(&self) -> bool {
        self.backend.ready()
    }

    fn resolve(&self, path: &str) -> String {
        self.backend.normalize(path)
    }

    fn absolute(&self, path: &str) -> bool {
        self.backend.absolute(path)
    }

    fn get(&self, path: &str) -> Option<FileState> {
        self.backend.get(path)
    }

    fn missing(&self, path: &str) -> bool {
        self.backend.not_found(path)
    }

    fn sync(&self, path: &str, options: Option<FileSyncOptions>) -> HostFuture<Result<(), String>> {
        self.backend.load(path, options)
    }

    fn exists(&self, path: &str) -> HostFuture<bool> {
        self.backend.exists(path)
    }

    fn search(
        &self,
        query: &str,
        options: Option<FileSearchOptions>,
    ) -> HostFuture<Result<Vec<String>, String>> {
        if options
            .as_ref()
            .is_some_and(|opts| opts.kind == FileSearchKind::Any)
        {
            self.backend.search_files_and_directories(query, options)
        } else {
            self.backend.search_files(query, options)
        }
    }

    fn selection(&self) -> &dyn FilesSelection {
        &self.selection
    }

    fn scroll(&self) -> &dyn FilesScroll {
        &self.scroll
    }

    fn tree(&self) -> &dyn FilesTree {
        &self.tree
    }
}

struct MountedCommentFocusSlot {
    comments: Arc<CommentsContext>,
}

impl CommentSlot for MountedCommentFocusSlot {
    fn current(&self) -> Option<CommentRef> {
        self.comments.focus().map(|f| CommentRef {
            file: f.file,
            id: f.id,
        })
    }

    fn set(&self, value: Option<CommentRef>) {
        self.comments.set_focus(value.map(|r| CommentFocus {
            file: r.file,
            id: r.id,
        }));
    }
}

struct MountedCommentActiveSlot {
    comments: Arc<CommentsContext>,
}

impl CommentSlot for MountedCommentActiveSlot {
    fn current(&self) -> Option<CommentRef> {
        self.comments.active().map(|f| CommentRef {
            file: f.file,
            id: f.id,
        })
    }

    fn set(&self, value: Option<CommentRef>) {
        self.comments.set_active(value.map(|r| CommentFocus {
            file: r.file,
            id: r.id,
        }));
    }
}

struct MountedCommentsAdapter {
    comments: Arc<CommentsContext>,
    focus: MountedCommentFocusSlot,
    active: MountedCommentActiveSlot,
}

impl MountedCommentsAdapter {
    fn new(comments: Arc<CommentsContext>) -> Self {
        Self {
            focus: MountedCommentFocusSlot {
                comments: Arc::clone(&comments),
            },
            active: MountedCommentActiveSlot {
                comments: Arc::clone(&comments),
            },
            comments,
        }
    }

    fn comment_file(&self, id: &str) -> Option<String> {
        self.comments
            .all()
            .into_iter()
            .find(|item| item.id == id)
            .map(|item| item.file)
    }
}

impl Comments for MountedCommentsAdapter {
    fn list(&self, file: Option<&str>) -> Vec<Comment> {
        match file.filter(|path| !path.is_empty()) {
            Some(path) => self.comments.list(path),
            None => self.comments.all(),
        }
    }

    fn add(&self, input: CommentInput) -> Comment {
        self.comments.add(NewLineComment {
            file: input.file,
            selection: input.selection,
            comment: input.comment,
        })
    }

    fn update(&self, id: &str, comment: &str) {
        if let Some(path) = self.comment_file(id) {
            self.comments.update(&path, id, comment);
        }
    }

    fn remove(&self, id: &str) {
        if let Some(path) = self.comment_file(id) {
            self.comments.remove(&path, id);
        }
    }

    fn focus(&self) -> &dyn CommentSlot {
        &self.focus
    }

    fn active(&self) -> &dyn CommentSlot {
        &self.active
    }
}

struct MountedComposerAdapter {
    composer: ComposerPersistence,
}

impl Composer for MountedComposerAdapter {
    fn attach(&self, part: ComposerPart) {
        let item = match part {
            ComposerPart::File(file) => ContextItem::File(file.into()),
            ComposerPart::Note(note) => ContextItem::Note(note),
        };
        self.composer.context_add(item);
    }

    fn update(&self, id: &str, patch: ComposerPatch) {
        self.composer.context_update_comment(
            id,
            CommentUpdate {
                comment: patch.comment,
                preview: patch.preview,
            },
        );
    }

    fn detach(&self, id: &str) {
        self.composer.context_remove_comment(id);
    }
}

// ---------------------------------------------------------------------------
// Project resolution helpers
// ---------------------------------------------------------------------------

struct SyncedProjectAdapter {
    id: String,
    name: Option<String>,
    worktree: String,
    sandboxes: Vec<String>,
    worktrees: Vec<PathWorktreeDirectory>,
}

impl From<&Project> for SyncedProjectAdapter {
    fn from(project: &Project) -> Self {
        Self {
            id: project.id.clone(),
            name: project.name.clone(),
            worktree: project.worktree.clone(),
            sandboxes: project.sandboxes.clone(),
            worktrees: project
                .worktrees
                .iter()
                .map(|wt| PathWorktreeDirectory {
                    directory: wt.directory.clone(),
                    strategy: None,
                })
                .collect(),
        }
    }
}

impl WorkspaceProject for SyncedProjectAdapter {
    fn worktree(&self) -> &str {
        &self.worktree
    }

    fn sandboxes(&self) -> &[String] {
        &self.sandboxes
    }

    fn worktrees(&self) -> &[PathWorktreeDirectory] {
        &self.worktrees
    }
}

impl SessionProjectLike for SyncedProjectAdapter {
    fn id(&self) -> Option<&str> {
        Some(self.id.as_str())
    }

    fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }
}

fn session_project_to_project(value: SessionProject) -> Project {
    Project {
        id: value.info.id.as_str().to_owned(),
        worktree: value.worktree,
        worktrees: value
            .worktrees
            .into_iter()
            .map(|wt| WorktreeDirectory {
                directory: wt.directory,
                branch: None,
            })
            .collect(),
        vcs: value.info.vcs.map(|v| v.as_str().to_owned()),
        name: value.info.name,
        sandboxes: value.info.sandboxes,
        time: None,
        extra: Default::default(),
    }
}

/// Builds a live [`ServerRef`] snapshot from [`MountedServerBackend`].
pub fn build_server_ref(server: &dyn MountedServerBackend) -> ServerRef {
    let key = server.key();
    let conn = server.conn();
    let computed_name = server_name(Some(&conn), false);
    let name = if computed_name.is_empty() {
        key.clone()
    } else {
        computed_name
    };
    let compatible = !server
        .health()
        .and_then(|h| h.incompatible)
        .unwrap_or(false);
    let connected = server.connection_status() == ServerConnectionStatus::Connected;

    ServerRef {
        id: key,
        name,
        url: server.url(),
        password: conn.http().password.clone(),
        client: server.client(),
        data: server.data(),
        local: server.is_local(),
        builtin: ServerConnection::builtin(&conn),
        compatible,
        connected,
    }
}

// ---------------------------------------------------------------------------
// MountedSessionView & MountedSessionController (`createMountedSession`)
// ---------------------------------------------------------------------------

static NEXT_OBJECT_ID: AtomicU64 = AtomicU64::new(1);

struct FrozenProjectMemo {
    project: Option<Project>,
    listed_project: Option<ListedProject>,
    local: bool,
}

struct MountedSessionViewInner {
    object_id: u64,
    key: String,
    id: String,
    directory: String,
    tab: String,
    visit: VisitToken,
    server: Arc<dyn MountedServerBackend>,
    current_object_id: Arc<AtomicU64>,
    background: Arc<Mutex<Option<BackgroundTasksAccessor>>>,
    /// When `Some`, the object's root has disposed so `project`, `listed_project`, and `local`
    /// stop updating and return their last memoized values.
    frozen_memos: Mutex<Option<FrozenProjectMemo>>,
}

/// One frozen routed-session object (`MountedSession` created per routed session).
///
/// While its root is active, `project`, `listed_project`, and `local` read live server state.
/// Once replaced by another routed session, those three memos freeze while `pending`, `location`,
/// and `server` keep reading this session's server data, and `background()` returns empty.
#[derive(Clone)]
pub struct MountedSessionView {
    inner: Arc<MountedSessionViewInner>,
}

impl MountedSessionView {
    pub fn object_id(&self) -> u64 {
        self.inner.object_id
    }

    pub fn key(&self) -> &str {
        &self.inner.key
    }

    pub fn id(&self) -> &str {
        &self.inner.id
    }

    pub fn tab(&self) -> &str {
        &self.inner.tab
    }

    pub fn visit(&self) -> VisitToken {
        self.inner.visit
    }

    pub fn directory(&self) -> &str {
        &self.inner.directory
    }

    pub fn server(&self) -> ServerRef {
        build_server_ref(self.inner.server.as_ref())
    }

    pub fn pending(&self) -> bool {
        self.inner.server.session_creating(&self.inner.id)
    }

    pub fn location(&self) -> Option<crate::schema::location::Ref> {
        self.inner
            .server
            .session_get(&self.inner.id)
            .map(|info| info.location)
    }

    fn compute_project(&self) -> Option<Project> {
        let info = self.inner.server.session_get(&self.inner.id);
        if let Some(ref value) = info
            && let Some(details) = self.inner.server.details_for_session(value)
        {
            return Some(details);
        }
        let raw = self.inner.server.raw_projects();
        session_project(&raw, info.as_ref(), &self.inner.directory).map(session_project_to_project)
    }

    fn compute_listed_project(&self) -> Option<ListedProject> {
        let key = path_key(&self.inner.directory);
        self.inner
            .server
            .listed_projects()
            .into_iter()
            .find(|item| {
                path_key(&item.worktree) == key
                    || item
                        .sandboxes
                        .iter()
                        .any(|sandbox| path_key(sandbox) == key)
            })
            .map(|item| ListedProject {
                worktree: item.worktree,
                name: item.name,
                icon: item.icon,
            })
    }

    fn compute_local(&self) -> bool {
        let info = self.inner.server.session_get(&self.inner.id);
        let synced: Vec<SyncedProjectAdapter> = self
            .inner
            .server
            .synced_projects()
            .iter()
            .map(SyncedProjectAdapter::from)
            .collect();
        !session_in_workspace(&synced, info.as_ref(), &self.inner.directory)
    }

    pub fn project(&self) -> Option<Project> {
        if let Some(ref frozen) = *self.inner.frozen_memos.lock().unwrap() {
            return frozen.project.clone();
        }
        self.compute_project()
    }

    pub fn listed_project(&self) -> Option<ListedProject> {
        if let Some(ref frozen) = *self.inner.frozen_memos.lock().unwrap() {
            return frozen.listed_project.clone();
        }
        self.compute_listed_project()
    }

    pub fn local(&self) -> bool {
        if let Some(ref frozen) = *self.inner.frozen_memos.lock().unwrap() {
            return frozen.local;
        }
        self.compute_local()
    }

    /// Background tasks of the routed session; empty once another session object is mounted.
    pub fn background(&self) -> Vec<BackgroundTask> {
        if self.inner.current_object_id.load(Ordering::SeqCst) != self.inner.object_id {
            return Vec::new();
        }
        let reader = self.inner.background.lock().unwrap().clone();
        reader.map_or_else(Vec::new, |tasks| tasks())
    }

    /// Captures a full SDK [`MountedSession`] snapshot from this view.
    pub fn snapshot(&self) -> MountedSession {
        MountedSession {
            session: SessionRef {
                key: self.inner.key.clone(),
                id: self.inner.id.clone(),
                tab: self.inner.tab.clone(),
                server: self.server(),
                pending: self.pending(),
                location: self.location(),
            },
            visit: self.inner.visit,
            project: self.project(),
            listed_project: self.listed_project(),
            directory: self.inner.directory.clone(),
            local: self.local(),
            background: self.background(),
        }
    }

    fn freeze_memos(&self) {
        let snapshot = FrozenProjectMemo {
            project: self.compute_project(),
            listed_project: self.compute_listed_project(),
            local: self.compute_local(),
        };
        *self.inner.frozen_memos.lock().unwrap() = Some(snapshot);
    }
}

struct MountedSessionState {
    current: MountedSessionView,
    root_dispose: Option<OwnerDispose>,
    mount_cleanup: Option<OnceCleanup>,
    screen_cleanup: Option<OnceCleanup>,
}

/// Controller returned by [`create_mounted_session`]: owns the constant [`SessionScreen`],
/// the current per-session [`MountedSessionView`], and [`Self::bind_background`].
#[derive(Clone)]
pub struct MountedSessionController {
    screen: SessionScreen,
    server: Arc<dyn MountedServerBackend>,
    attachment: ExtensionAttachment,
    current_object_id: Arc<AtomicU64>,
    background: Arc<Mutex<Option<BackgroundTasksAccessor>>>,
    state: Arc<Mutex<MountedSessionState>>,
}

impl MountedSessionController {
    /// Constant [`SessionScreen`] object while this screen is mounted.
    pub fn screen(&self) -> SessionScreen {
        self.screen.clone()
    }

    /// Currently mounted routed-session view (`view` accessor in `mounted-session.ts`).
    pub fn view(&self) -> MountedSessionView {
        self.state.lock().unwrap().current.clone()
    }

    /// Binds the composer region's background tasks accessor (`bindBackground`).
    pub fn bind_background(&self, tasks: BackgroundTasksAccessor) {
        *self.background.lock().unwrap() = Some(tasks);
    }

    /// Re-evaluates the mounted session memo against a new route snapshot.
    ///
    /// - A moment without an id (`None` or `""`) keeps the previous object.
    /// - Matching `(id, directory, tab)` keeps the previous object.
    /// - Moving the same `id` to a new directory or tab creates a new object with the same `visit`.
    /// - Routing a different `id` creates a new object with a fresh [`VisitToken`].
    pub fn update_route(&self, route: MountedSessionRoute) -> MountedSessionView {
        let id = route.id.unwrap_or_default();
        let directory = route.directory;
        let tab = route.tab.unwrap_or_default();

        let (previous_dispose, next_view) = {
            let mut state = self.state.lock().unwrap();
            let prev = &state.current;

            if id.is_empty() {
                return prev.clone();
            }
            if prev.id() == id && prev.directory() == directory && prev.tab() == tab {
                return prev.clone();
            }

            let visit = if prev.id() == id {
                prev.visit()
            } else {
                VisitToken::next()
            };

            let prev_dispose = state.root_dispose.take();
            let prev_mount = state.mount_cleanup.take();

            let (view, root_dispose) = create_root(|dispose| {
                let created = build_view(
                    id,
                    directory,
                    tab,
                    visit,
                    Arc::clone(&self.server),
                    Arc::clone(&self.current_object_id),
                    Arc::clone(&self.background),
                );
                let view_for_freeze = created.clone();
                on_cleanup(move || view_for_freeze.freeze_memos());
                (created, dispose)
            });

            self.current_object_id
                .store(view.object_id(), Ordering::SeqCst);
            let sdk_session = SdkMountedSession {
                key: view.key().to_owned(),
            };
            self.attachment.preload(&sdk_session);
            if let Some(unmount) = prev_mount {
                unmount.call();
            }
            let next_mount = self.attachment.mount(sdk_session);

            state.current = view.clone();
            state.root_dispose = Some(root_dispose);
            state.mount_cleanup = Some(next_mount);

            (prev_dispose, view)
        };

        if let Some(dispose) = previous_dispose {
            dispose.dispose();
        }

        next_view
    }

    /// Disposes the current session object's root and detaches from [`ExtensionAttachment`].
    pub fn dispose(&self) {
        let (root_dispose, mount_cleanup, screen_cleanup) = {
            let mut state = self.state.lock().unwrap();
            (
                state.root_dispose.take(),
                state.mount_cleanup.take(),
                state.screen_cleanup.take(),
            )
        };
        if let Some(dispose) = root_dispose {
            dispose.dispose();
        }
        if let Some(unmount) = mount_cleanup {
            unmount.call();
        }
        if let Some(unscreen) = screen_cleanup {
            unscreen.call();
        }
    }
}

fn build_view(
    id: String,
    directory: String,
    tab: String,
    visit: VisitToken,
    server: Arc<dyn MountedServerBackend>,
    current_object_id: Arc<AtomicU64>,
    background: Arc<Mutex<Option<BackgroundTasksAccessor>>>,
) -> MountedSessionView {
    let key = format!("{}\n{id}", server.key());
    let object_id = NEXT_OBJECT_ID.fetch_add(1, Ordering::SeqCst);
    MountedSessionView {
        inner: Arc::new(MountedSessionViewInner {
            object_id,
            key,
            id,
            directory,
            tab,
            visit,
            server,
            current_object_id,
            background,
            frozen_memos: Mutex::new(None),
        }),
    }
}

/// Creates the mounted session screen and per-session view controller (`createMountedSession`).
/// When called inside [`crate::runtime::extension::host_apis::create_root`], disposes with the owner.
pub fn create_mounted_session(input: MountedSessionInput) -> MountedSessionController {
    let screen = SessionScreen {
        file: Arc::new(MountedFilesAdapter::new(input.file)),
        comment: Arc::new(MountedCommentsAdapter::new(input.comments)),
        composer: Arc::new(MountedComposerAdapter {
            composer: input.composer,
        }),
    };

    let current_object_id = Arc::new(AtomicU64::new(0));
    let background = Arc::new(Mutex::new(None));

    let id = input.route.id.unwrap_or_default();
    let directory = input.route.directory;
    let tab = input.route.tab.unwrap_or_default();
    let visit = VisitToken::next();

    let (initial_view, root_dispose) = create_root(|dispose| {
        let created = build_view(
            id,
            directory,
            tab,
            visit,
            Arc::clone(&input.server),
            Arc::clone(&current_object_id),
            Arc::clone(&background),
        );
        let view_for_freeze = created.clone();
        on_cleanup(move || view_for_freeze.freeze_memos());
        (created, dispose)
    });

    current_object_id.store(initial_view.object_id(), Ordering::SeqCst);

    let sdk_session = SdkMountedSession {
        key: initial_view.key().to_owned(),
    };
    input.attachment.preload(&sdk_session);
    let screen_cleanup = input.attachment.set_screen(SdkSessionScreen {});
    let mount_cleanup = input.attachment.mount(sdk_session);

    let controller = MountedSessionController {
        screen,
        server: input.server,
        attachment: input.attachment,
        current_object_id,
        background,
        state: Arc::new(Mutex::new(MountedSessionState {
            current: initial_view,
            root_dispose: Some(root_dispose),
            mount_cleanup: Some(mount_cleanup),
            screen_cleanup: Some(screen_cleanup),
        })),
    };

    if has_owner() {
        let cleanup_ctrl = controller.clone();
        on_cleanup(move || cleanup_ctrl.dispose());
    }

    controller
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::persistence::{
        ComposerPersistenceProps, ComposerRouteContext,
    };
    use crate::gui_extensions::sdk::host_apis::{
        BackgroundTaskType, ComposerFile, EmptyServerData, StaticOpenCodeClient,
    };
    use crate::runtime::extension::host_apis::{create_extension_attachment, create_host_apis};
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase, ServerKey};
    use crate::runtime::server::scope::ServerScope;
    use crate::schema::location;
    use crate::schema::money::USD;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session_id::SessionID;
    use crate::schema::token_usage;
    use crate::shell::tabs::tabs::TabsController;
    use crate::workspaces::files::types::SelectedLineRange;
    use std::collections::HashMap;

    struct StubFileBackend {
        root: String,
        scroll_top: Mutex<HashMap<String, f64>>,
        scroll_left: Mutex<HashMap<String, f64>>,
        selection: Mutex<HashMap<String, Option<LineRange>>>,
        calls: Mutex<Vec<String>>,
    }

    impl StubFileBackend {
        fn new(root: &str) -> Arc<Self> {
            Arc::new(Self {
                root: root.to_owned(),
                scroll_top: Mutex::new(HashMap::new()),
                scroll_left: Mutex::new(HashMap::new()),
                selection: Mutex::new(HashMap::new()),
                calls: Mutex::new(Vec::new()),
            })
        }
    }

    impl MountedFileBackend for StubFileBackend {
        fn root(&self) -> &str {
            &self.root
        }
        fn ready(&self) -> bool {
            true
        }
        fn normalize(&self, path: &str) -> String {
            path.trim_start_matches("./").to_owned()
        }
        fn absolute(&self, path: &str) -> bool {
            path.starts_with('/')
        }
        fn get(&self, _path: &str) -> Option<FileState> {
            None
        }
        fn not_found(&self, _path: &str) -> bool {
            false
        }
        fn load(&self, path: &str, opts: Option<FileSyncOptions>) -> HostFuture<Result<(), String>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("load:{path}:{}", opts.is_some_and(|o| o.force)));
            Box::pin(async { Ok(()) })
        }
        fn exists(&self, _path: &str) -> HostFuture<bool> {
            Box::pin(async { true })
        }
        fn search_files(
            &self,
            query: &str,
            _opts: Option<FileSearchOptions>,
        ) -> HostFuture<Result<Vec<String>, String>> {
            let q = query.to_owned();
            Box::pin(async move { Ok(vec![format!("file:{q}")]) })
        }
        fn search_files_and_directories(
            &self,
            query: &str,
            _opts: Option<FileSearchOptions>,
        ) -> HostFuture<Result<Vec<String>, String>> {
            let q = query.to_owned();
            Box::pin(async move { Ok(vec![format!("any:{q}")]) })
        }
        fn selected_lines(&self, path: &str) -> Option<Option<LineRange>> {
            self.selection.lock().unwrap().get(path).cloned()
        }
        fn set_selected_lines(&self, path: &str, range: Option<LineRange>) {
            self.selection
                .lock()
                .unwrap()
                .insert(path.to_owned(), range);
        }
        fn scroll_top(&self, path: &str) -> Option<f64> {
            self.scroll_top.lock().unwrap().get(path).copied()
        }
        fn scroll_left(&self, path: &str) -> Option<f64> {
            self.scroll_left.lock().unwrap().get(path).copied()
        }
        fn set_scroll_top(&self, path: &str, top: f64) {
            self.scroll_top.lock().unwrap().insert(path.to_owned(), top);
        }
        fn set_scroll_left(&self, path: &str, left: f64) {
            self.scroll_left
                .lock()
                .unwrap()
                .insert(path.to_owned(), left);
        }
        fn tree_children(&self, _path: &str) -> Vec<FileNode> {
            Vec::new()
        }
        fn tree_state(&self, _path: &str) -> Option<FileTreeDirState> {
            None
        }
        fn tree_list(&self, path: &str) -> HostFuture<Result<(), String>> {
            self.calls.lock().unwrap().push(format!("tree_list:{path}"));
            Box::pin(async { Ok(()) })
        }
        fn tree_refresh(&self, path: &str) -> HostFuture<Result<(), String>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("tree_refresh:{path}"));
            Box::pin(async { Ok(()) })
        }
        fn tree_expand(&self, path: &str, _opts: Option<FileTreeExpandOptions>) {
            self.calls
                .lock()
                .unwrap()
                .push(format!("tree_expand:{path}"));
        }
        fn tree_collapse(&self, path: &str) {
            self.calls
                .lock()
                .unwrap()
                .push(format!("tree_collapse:{path}"));
        }
    }

    struct StubServerBackend {
        key: String,
        conn: ServerConnectionAny,
        sessions: Mutex<HashMap<String, SessionInfo>>,
        creating: Mutex<HashMap<String, bool>>,
        raw_projects: Mutex<Vec<schema_project::Info>>,
        synced_projects: Mutex<Vec<Project>>,
        listed_projects: Mutex<Vec<ListedProjectSource>>,
        details: Mutex<HashMap<String, Project>>,
        health: Mutex<Option<ServerHealth>>,
        status: Mutex<ServerConnectionStatus>,
    }

    impl StubServerBackend {
        fn new() -> Arc<Self> {
            let conn = ServerConnectionAny::Http(ServerHttp {
                kind: "http".to_owned(),
                http: ServerHttpBase {
                    url: "http://localhost:4096".to_owned(),
                    password: Some("secret".to_owned()),
                },
                display_name: Some("Local Dev".to_owned()),
                label: None,
            });
            Arc::new(Self {
                key: "http://localhost:4096".to_owned(),
                conn,
                sessions: Mutex::new(HashMap::new()),
                creating: Mutex::new(HashMap::new()),
                raw_projects: Mutex::new(Vec::new()),
                synced_projects: Mutex::new(Vec::new()),
                listed_projects: Mutex::new(Vec::new()),
                details: Mutex::new(HashMap::new()),
                health: Mutex::new(Some(ServerHealth {
                    healthy: true,
                    incompatible: Some(false),
                    ..Default::default()
                })),
                status: Mutex::new(ServerConnectionStatus::Connected),
            })
        }
    }

    impl MountedServerBackend for StubServerBackend {
        fn key(&self) -> String {
            self.key.clone()
        }
        fn conn(&self) -> ServerConnectionAny {
            self.conn.clone()
        }
        fn url(&self) -> String {
            "http://localhost:4096".to_owned()
        }
        fn client(&self) -> Arc<dyn OpenCodeClient> {
            Arc::new(StaticOpenCodeClient::new("http://localhost:4096"))
        }
        fn data(&self) -> Arc<dyn ServerData> {
            Arc::new(EmptyServerData)
        }
        fn is_local(&self) -> bool {
            true
        }
        fn health(&self) -> Option<ServerHealth> {
            self.health.lock().unwrap().clone()
        }
        fn connection_status(&self) -> ServerConnectionStatus {
            *self.status.lock().unwrap()
        }
        fn session_get(&self, id: &str) -> Option<SessionInfo> {
            self.sessions.lock().unwrap().get(id).cloned()
        }
        fn session_creating(&self, id: &str) -> bool {
            self.creating.lock().unwrap().get(id).copied().unwrap_or(false)
        }
        fn raw_projects(&self) -> Vec<schema_project::Info> {
            self.raw_projects.lock().unwrap().clone()
        }
        fn synced_projects(&self) -> Vec<Project> {
            self.synced_projects.lock().unwrap().clone()
        }
        fn listed_projects(&self) -> Vec<ListedProjectSource> {
            self.listed_projects.lock().unwrap().clone()
        }
        fn details_for_session(&self, info: &SessionInfo) -> Option<Project> {
            self.details.lock().unwrap().get(info.id.as_str()).cloned()
        }
    }

    fn make_session_info(id: &str, project_id: &str, directory: &str) -> SessionInfo {
        let sid: SessionID =
            serde_json::from_value(serde_json::Value::String(id.to_owned())).unwrap();
        SessionInfo {
            id: sid,
            parent_id: None,
            fork: None,
            project_id: schema_project::ID::new(project_id),
            agent: None,
            model: None,
            cost: USD::ZERO,
            tokens: token_usage::Info::default(),
            outcome: None,
            time: crate::schema::session::Time {
                created: DateTimeUtcFromMillis(0),
                updated: DateTimeUtcFromMillis(0),
                idle: None,
                viewed: None,
                archived: None,
            },
            title: None,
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

    #[tokio::test]
    async fn manages_session_identity_visits_background_ownership_and_screen_adapters() {
        let file = StubFileBackend::new("/repo");
        let comments = Arc::new(CommentsContext::new(ServerScope::local()));
        comments.set_route("/repo", Some("ses_a".to_owned()));
        let composer = ComposerPersistence::new(ComposerPersistenceProps {
            route: ComposerRouteContext {
                server_key_param: None,
                session_id: Some("ses_a".to_owned()),
                draft_id: None,
                directory: "/repo".to_owned(),
            },
            server: ServerKey::make("http://localhost:4096"),
            scope: ServerScope::local(),
            tabs: Arc::new(Mutex::new(TabsController::new())),
            host: None,
            on_cache_dispose: None,
        });
        let server = StubServerBackend::new();
        server.sessions.lock().unwrap().insert(
            "ses_a".to_owned(),
            make_session_info("ses_a", "prj_1", "/repo"),
        );
        server.listed_projects.lock().unwrap().push(ListedProjectSource {
            worktree: "/repo".to_owned(),
            sandboxes: vec!["/repo/.worktrees/wt1".to_owned()],
            name: Some("My Repo".to_owned()),
            icon: None,
        });
        server.synced_projects.lock().unwrap().push(Project {
            id: "prj_1".to_owned(),
            worktree: "/repo".to_owned(),
            sandboxes: vec!["/repo/.worktrees/wt1".to_owned()],
            name: Some("My Repo".to_owned()),
            ..Default::default()
        });
        server.raw_projects.lock().unwrap().push(schema_project::Info {
            id: schema_project::ID::new("prj_1"),
            canonical: AbsolutePath::new("/repo"),
            vcs: None,
            name: Some("Raw Repo".to_owned()),
            icon: None,
            commands: None,
            time: schema_project::Time::default(),
            sandboxes: Vec::new(),
        });

        let attachment = create_extension_attachment(create_host_apis(false));
        let (ctrl, dispose) = create_root(|dispose| {
            let ctrl = create_mounted_session(MountedSessionInput {
                route: MountedSessionRoute {
                    id: Some("ses_a".to_owned()),
                    directory: "/repo".to_owned(),
                    tab: Some("tab-1".to_owned()),
                },
                file: Arc::clone(&file) as Arc<dyn MountedFileBackend>,
                comments: Arc::clone(&comments),
                composer: composer.clone(),
                server: Arc::clone(&server) as Arc<dyn MountedServerBackend>,
                attachment: attachment.clone(),
            });
            (ctrl, dispose)
        });

        // Initial view & server ref properties.
        let view_a = ctrl.view();
        assert_eq!(view_a.key(), "http://localhost:4096\nses_a");
        assert_eq!(view_a.id(), "ses_a");
        assert_eq!(view_a.tab(), "tab-1");
        assert_eq!(view_a.directory(), "/repo");
        assert!(view_a.local());
        assert_eq!(
            view_a.listed_project().and_then(|p| p.name),
            Some("My Repo".to_owned())
        );
        assert_eq!(
            view_a.project().and_then(|p| p.name),
            Some("Raw Repo".to_owned())
        );

        let sref = view_a.server();
        assert_eq!(sref.name, "Local Dev");
        assert_eq!(sref.password.as_deref(), Some("secret"));
        assert!(sref.local);
        assert!(!sref.builtin);
        assert!(sref.compatible);
        assert!(sref.connected);

        // Attachment mounted both screen and session.
        assert_eq!(
            attachment.current().map(|s| s.key),
            Some("http://localhost:4096\nses_a".to_owned())
        );
        assert!(attachment.screen().is_some());

        // Background tasks show only on the currently mounted view.
        ctrl.bind_background(Arc::new(|| {
            vec![BackgroundTask {
                id: "bg-1".to_owned(),
                kind: BackgroundTaskType::Shell,
                label: "cargo test".to_owned(),
                agent: None,
            }]
        }));
        assert_eq!(view_a.background().len(), 1);

        // Moment without an id keeps previous view object.
        let kept_missing_id = ctrl.update_route(MountedSessionRoute {
            id: None,
            directory: "/repo".to_owned(),
            tab: Some("tab-1".to_owned()),
        });
        assert_eq!(kept_missing_id.object_id(), view_a.object_id());

        // Same (id, directory, tab) keeps exact same view object.
        let kept_same = ctrl.update_route(MountedSessionRoute {
            id: Some("ses_a".to_owned()),
            directory: "/repo".to_owned(),
            tab: Some("tab-1".to_owned()),
        });
        assert_eq!(kept_same.object_id(), view_a.object_id());

        // Moving same session to a worktree creates a new object with the SAME visit token.
        server.sessions.lock().unwrap().insert(
            "ses_a".to_owned(),
            make_session_info("ses_a", "prj_1", "/repo/.worktrees/wt1"),
        );
        let moved = ctrl.update_route(MountedSessionRoute {
            id: Some("ses_a".to_owned()),
            directory: "/repo/.worktrees/wt1".to_owned(),
            tab: Some("tab-1".to_owned()),
        });
        assert_ne!(moved.object_id(), view_a.object_id());
        assert_eq!(moved.visit(), view_a.visit());
        assert!(!moved.local());
        assert!(view_a.background().is_empty());
        assert_eq!(moved.background().len(), 1);
        assert_eq!(
            attachment.current().map(|s| s.key),
            Some("http://localhost:4096\nses_a".to_owned())
        );

        // Routing to a different session allocates a NEW visit token; subfolder has no listed_project.
        let view_b = ctrl.update_route(MountedSessionRoute {
            id: Some("ses_b".to_owned()),
            directory: "/repo/subfolder".to_owned(),
            tab: Some("tab-2".to_owned()),
        });
        assert_ne!(view_b.visit(), moved.visit());
        assert_eq!(view_b.listed_project(), None);

        // Screen adapters: files, comments, composer.
        let screen = ctrl.screen();
        assert_eq!(screen.file.root(), "/repo");
        assert_eq!(
            screen.file.search("foo", None).await.unwrap(),
            vec!["file:foo".to_owned()]
        );
        assert_eq!(
            screen
                .file
                .search(
                    "foo",
                    Some(FileSearchOptions {
                        kind: FileSearchKind::Any,
                        ..Default::default()
                    })
                )
                .await
                .unwrap(),
            vec!["any:foo".to_owned()]
        );

        screen.file.scroll().set(
            "a.ts",
            FileScrollOffset {
                top: Some(120.0),
                left: None,
            },
        );
        screen.file.scroll().set(
            "a.ts",
            FileScrollOffset {
                top: None,
                left: Some(16.0),
            },
        );
        assert_eq!(
            screen.file.scroll().get("a.ts"),
            FileScrollOffset {
                top: Some(120.0),
                left: Some(16.0),
            }
        );

        screen.file.tree().sync("src", None).await.unwrap();
        screen
            .file
            .tree()
            .sync("src", Some(FileTreeSyncOptions { force: true }))
            .await
            .unwrap();
        assert_eq!(
            *file.calls.lock().unwrap(),
            vec!["tree_list:src".to_owned(), "tree_refresh:src".to_owned()]
        );

        let added = screen.comment.add(CommentInput {
            file: "a.ts".to_owned(),
            selection: SelectedLineRange {
                start: 1.0,
                end: 3.0,
                side: None,
                end_side: None,
            },
            comment: "initial".to_owned(),
        });
        screen.comment.update(&added.id, "updated");
        assert_eq!(screen.comment.list(Some("a.ts"))[0].comment, "updated");
        screen.comment.remove(&added.id);
        assert!(screen.comment.list(None).is_empty());

        screen.composer.attach(ComposerPart::File(ComposerFile {
            path: "src/lib.rs".to_owned(),
            comment: Some("check".to_owned()),
            comment_id: Some("c-1".to_owned()),
            ..Default::default()
        }));
        screen.composer.update(
            "c-1",
            ComposerPatch {
                comment: Some("edited".to_owned()),
                preview: None,
            },
        );
        assert_eq!(composer.context_items().len(), 1);
        screen.composer.detach("c-1");
        assert!(composer.context_items().is_empty());

        // Root cleanup detaches screen and session.
        dispose.dispose();
        assert!(attachment.current().is_none());
        assert!(attachment.screen().is_none());
    }
}
