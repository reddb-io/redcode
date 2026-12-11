//! 1:1 port of `packages/gui-extensions/src/sdk/host-apis.ts`.
//!
//! Headless Rust contract definitions for all host APIs exposed to GUI extensions on `Context`:
//! servers, sessions, workspace files, line comments, composer attachments, session screen,
//! layout, storage, system/desktop services, locale, appearance, router, keybinds, review
//! contributions, workspace events, local links, dialogs, and embeds (Rule 6: no DOM/JSX).

pub use crate::composer::schema::{
    CommentOrigin, LineComment as Comment, LiveNote, NoteContextItem as ComposerNote,
};
use crate::composer::schema::FileContextItem;
pub use crate::gui_extensions::sdk::core::{
    Cleanup, OS, OnceCleanup, Os, Persisted, StoreFrom,
};
pub use crate::gui_extensions::sdk::{AbortSignal, CodecFn, ReviewHunk};
pub use crate::runtime::extension::embeds::{EmbedProps, Embeds};
pub use crate::runtime::extension::host_apis::{
    DockPlacement, OpenOptions, OpenTabPlacement, PanelState, ReviewActionPlacement, ScrollOffset,
    WorkspaceRemovedEvent, WorkspaceRemovedHandler,
};
pub use crate::runtime::i18n::language::Direction;
pub use crate::runtime::server::types::{
    FileContent, FileContentType, FileNode, FileNodeType, FilePatch, FilePatchHunk, Project,
    WorktreeDirectory,
};
pub use crate::schema::location::Ref as LocationRef;
pub use crate::schema::project::Icon as ProjectIcon;
pub use crate::schema::session::Info as SessionInfo;
pub use crate::shell::commands::command::KeyboardEvent;
pub use crate::ui::icons::catalog::IconName;
pub use crate::workspaces::files::types::{
    FileSelection, LineSide, SelectedLineRange as LineRange,
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;
use std::future::Future;
use std::ops::Deref;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Boxed `Send` future returned by async host API trait methods.
pub type HostFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

// ---------------------------------------------------------------------------
// Servers & Sessions
// ---------------------------------------------------------------------------

/// Headless server API client surface referenced by [`ServerRef::client`].
///
/// Mirrors `OpenCodeClient` from `@opencode/client/promise` without coupling the SDK contract
/// to a concrete HTTP transport implementation.
pub trait OpenCodeClient: fmt::Debug + Send + Sync {
    /// Base URL the client currently targets.
    fn base_url(&self) -> &str;
}

/// Minimal no-op [`OpenCodeClient`] implementation for offline tests and stubs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StaticOpenCodeClient {
    pub base_url: String,
}

impl StaticOpenCodeClient {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
        }
    }
}

impl OpenCodeClient for StaticOpenCodeClient {
    fn base_url(&self) -> &str {
        &self.base_url
    }
}

/// Reactive synced server data surface referenced by [`ServerRef::data`].
///
/// Mirrors `Data` from `@opencode/client/solid`.
pub trait ServerData: fmt::Debug + Send + Sync {
    /// Projects synced from this server.
    fn projects(&self) -> Vec<Project> {
        Vec::new()
    }

    /// Sessions synced from this server.
    fn sessions(&self) -> Vec<SessionInfo> {
        Vec::new()
    }
}

/// Empty [`ServerData`] snapshot for offline tests and unhydrated servers.
#[derive(Clone, Debug, Default)]
pub struct EmptyServerData;

impl ServerData for EmptyServerData {}

/// A server the app lists. One ref per id that follows the live connection: read `client`,
/// `data` and `url` from it each time, as a restarted or re-authenticated server gets a new
/// controller under the same id.
#[derive(Clone, Debug)]
pub struct ServerRef {
    /// Host key: `"sidecar"`, an http URL, or `${extension}:${id}` for servers an extension contributes.
    pub id: String,
    /// Display name; the id when the server has none.
    pub name: String,
    /// The server's base URL.
    pub url: String,
    /// The HTTP basic password the user configured; `None` when there is none.
    pub password: Option<String>,
    /// The server's API client.
    pub client: Arc<dyn OpenCodeClient>,
    /// The server's synced data (sessions, projects, ...). Reactive.
    pub data: Arc<dyn ServerData>,
    /// The built-in local server or a loopback http server.
    pub local: bool,
    /// The app's own server, the desktop sidecar.
    pub builtin: bool,
    /// The server's version works with this app; `false` after a health check found it incompatible.
    pub compatible: bool,
    /// The event connection to this server is up.
    pub connected: bool,
}

impl ServerRef {
    /// Display name, falling back to `id` when `name` is empty.
    pub fn display_name(&self) -> &str {
        if self.name.is_empty() {
            &self.id
        } else {
            &self.name
        }
    }
}

/// A session owned by an open shell tab, mounted or not.
#[derive(Clone, Debug)]
pub struct SessionRef {
    /// `${server id}\n${session id}`: unique across servers. Key per-session state by it.
    pub key: String,
    /// The session's id on its server.
    pub id: String,
    /// The key of the shell tab that owns the session.
    pub tab: String,
    /// The session's server.
    pub server: ServerRef,
    /// The server is still creating the session.
    pub pending: bool,
    /// Where the session runs. `None` until the server reports it, and again while it is unknown,
    /// e.g. after the server re-authenticates. Layout reads return nothing meanwhile; layout
    /// writes wait for it.
    pub location: Option<LocationRef>,
}

impl SessionRef {
    /// Builds the cross-server unique session key `${server_id}\n${session_id}`.
    pub fn make_key(server_id: &str, session_id: &str) -> String {
        format!("{server_id}\n{session_id}")
    }
}

// ---------------------------------------------------------------------------
// Workspace files
// ---------------------------------------------------------------------------

/// One file of the session's workspace as the file model holds it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileState {
    /// The workspace-relative path.
    pub path: String,
    /// The file's name.
    pub name: String,
    /// The content has loaded at least once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loaded: Option<bool>,
    /// A load is in flight.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loading: Option<bool>,
    /// The last load found no such file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_found: Option<bool>,
    /// The last load's error message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The loaded content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<FileContent>,
}

/// Load options for [`Files::sync`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileSyncOptions {
    /// Reloads even when the content has loaded. Defaults to `false`.
    #[serde(default)]
    pub force: bool,
}

/// What [`Files::search`] matches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileSearchKind {
    /// Files only.
    #[default]
    File,
    /// Files and directories.
    Any,
}

/// Search options for [`Files::search`].
#[derive(Clone, Debug, Default)]
pub struct FileSearchOptions {
    /// What to match. Defaults to [`FileSearchKind::File`].
    pub kind: FileSearchKind,
    /// The most results to return. Defaults to the server's limit.
    pub limit: Option<usize>,
    /// Aborts the search, which then rejects. A search that fails otherwise resolves with no results.
    pub signal: Option<AbortSignal>,
}

/// Stored per-file scroll offset (`Files.scroll`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FileScrollOffset {
    /// Vertical offset in CSS pixels; `None` when none is stored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<f64>,
    /// Horizontal offset in CSS pixels; `None` when none is stored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<f64>,
}

/// A directory's tree state (`Files.tree.state`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileTreeDirState {
    /// The directory is expanded.
    pub expanded: bool,
    /// Its entries have loaded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loaded: Option<bool>,
    /// A load is in flight.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loading: Option<bool>,
    /// The last load's error message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Load options for [`FilesTree::sync`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileTreeSyncOptions {
    /// Lists the directory again even when it has loaded. Defaults to `false`.
    #[serde(default)]
    pub force: bool,
}

/// Expand options for [`FilesTree::expand`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileTreeExpandOptions {
    /// `false` expands without loading its entries. Defaults to `true`.
    pub list: bool,
}

impl Default for FileTreeExpandOptions {
    fn default() -> Self {
        Self { list: true }
    }
}

/// The selected line range per file, kept with the session's view state (`Files.selection`).
pub trait FilesSelection: Send + Sync {
    /// The file's selected range:
    /// - `None`: nothing is stored (`undefined`).
    /// - `Some(None)`: the selection was cleared (`null`).
    /// - `Some(Some(range))`: active selected range.
    ///
    /// Reactive.
    fn get(&self, path: &str) -> Option<Option<LineRange>>;

    /// Selects a range, or clears the selection with `None` (`null`).
    fn set(&self, path: &str, range: Option<LineRange>);
}

/// The scroll offset per file, kept with the session's view state (`Files.scroll`).
pub trait FilesScroll: Send + Sync {
    /// The file's stored scroll offset.
    fn get(&self, path: &str) -> FileScrollOffset;

    /// Stores the file's scroll offset. An offset left as `None` keeps its stored value.
    fn set(&self, path: &str, value: FileScrollOffset);
}

/// The workspace file tree, loaded one directory at a time (`Files.tree`).
pub trait FilesTree: Send + Sync {
    /// The loaded entries of a directory; empty until `sync` loads it. Reactive.
    /// Pass `""` for the root directory.
    fn list(&self, path: &str) -> Vec<FileNode>;

    /// A directory's tree state; `None` before anything touched it. Reactive.
    fn state(&self, path: &str) -> Option<FileTreeDirState>;

    /// Loads a directory's entries, once unless forced.
    fn sync(&self, path: &str, options: Option<FileTreeSyncOptions>) -> HostFuture<Result<(), String>>;

    /// Expands a directory.
    fn expand(&self, path: &str, options: Option<FileTreeExpandOptions>);

    /// Collapses a directory.
    fn collapse(&self, path: &str);
}

/// The session screen's workspace files: content, view state and the file tree, of the routed session.
pub trait Files: Send + Sync {
    /// The workspace root directory.
    fn root(&self) -> &str;

    /// The per-file view state (selection, scroll) has loaded. Reactive.
    fn ready(&self) -> bool;

    /// Normalizes a path, URL or `file://` link to a workspace-relative path.
    /// A path outside the root stays absolute.
    fn resolve(&self, path: &str) -> String;

    /// Whether a normalized path is absolute, and so outside the workspace.
    fn absolute(&self, path: &str) -> bool;

    /// The file's state; `None` until `sync` first loads it. Reactive.
    fn get(&self, path: &str) -> Option<FileState>;

    /// The last load found no such file. Unlike `get`, it does not touch the content cache.
    fn missing(&self, path: &str) -> bool;

    /// Loads the file's content, once unless forced.
    fn sync(&self, path: &str, options: Option<FileSyncOptions>) -> HostFuture<Result<(), String>>;

    /// Whether a file exists, checked by listing its directory without reading the file.
    /// Returns `false` when the file is missing or its directory cannot be listed.
    fn exists(&self, path: &str) -> HostFuture<bool>;

    /// Searches the workspace by fuzzy path, returning matching workspace-relative paths best first.
    fn search(
        &self,
        query: &str,
        options: Option<FileSearchOptions>,
    ) -> HostFuture<Result<Vec<String>, String>>;

    /// The selected line range per file, kept with the session's view state.
    fn selection(&self) -> &dyn FilesSelection;

    /// The scroll offset per file, kept with the session's view state.
    fn scroll(&self) -> &dyn FilesScroll;

    /// The workspace file tree, loaded one directory at a time.
    fn tree(&self) -> &dyn FilesTree;
}

// ---------------------------------------------------------------------------
// Line comments
// ---------------------------------------------------------------------------

/// Input for [`Comments::add`]: a [`Comment`] without its `id` and `time`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommentInput {
    /// The workspace path of the file.
    pub file: String,
    /// The lines it is about.
    pub selection: LineRange,
    /// The comment text.
    pub comment: String,
}

/// Identifies a line comment by file and id (`Comments.focus` and `Comments.active`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CommentRef {
    /// The comment's file.
    pub file: String,
    /// The comment's id.
    pub id: String,
}

/// Reactive slot tracking a focused or active line comment.
pub trait CommentSlot: Send + Sync {
    /// The current comment reference, or `None`. Reactive.
    fn current(&self) -> Option<CommentRef>;

    /// Sets the comment reference, or clears it with `None`.
    fn set(&self, value: Option<CommentRef>);
}

/// The session screen's line comments, by file, of the routed session's next prompt.
pub trait Comments: Send + Sync {
    /// The comments on one file, or on every file when `file` is `None`. Reactive.
    fn list(&self, file: Option<&str>) -> Vec<Comment>;

    /// Adds a comment and focuses it. Returns the comment with its generated `id` and `time`.
    fn add(&self, input: CommentInput) -> Comment;

    /// Replaces a comment's text. An unknown id does nothing.
    fn update(&self, id: &str, comment: &str);

    /// Removes a comment. An unknown id does nothing.
    fn remove(&self, id: &str);

    /// The comment a view should reveal and edit, e.g. the one just added.
    fn focus(&self) -> &dyn CommentSlot;

    /// The comment views mark as current.
    fn active(&self) -> &dyn CommentSlot;
}

// ---------------------------------------------------------------------------
// Composer
// ---------------------------------------------------------------------------

/// A workspace file attached to the composer, with an optional line selection and comment.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComposerFile {
    /// The workspace path.
    pub path: String,
    /// The selected text, when only part of the file is attached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection: Option<FileSelection>,
    /// Text the chip previews.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
    /// The user's comment on the attachment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    /// The id that `Composer.update` and `detach` take.
    #[serde(rename = "commentID", default, skip_serializing_if = "Option::is_none")]
    pub comment_id: Option<String>,
    /// The view the comment was made in (`review` or `file`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment_origin: Option<CommentOrigin>,
}

impl From<ComposerFile> for FileContextItem {
    fn from(file: ComposerFile) -> Self {
        Self {
            path: file.path,
            selection: file.selection,
            comment: file.comment,
            comment_id: file.comment_id,
            comment_origin: file.comment_origin,
            preview: file.preview,
            name: None,
            description: None,
        }
    }
}

/// Union of parts accepted by [`Composer::attach`] (`ComposerFile | ComposerNote`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ComposerPart {
    File(ComposerFile),
    Note(ComposerNote),
}

/// Patch fields accepted by [`Composer::update`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposerPatch {
    /// The new comment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    /// The new preview, for a file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
}

/// The session screen's composer: the parts attached to the routed session's next prompt.
pub trait Composer: Send + Sync {
    /// Attaches a file or a note to the next prompt.
    fn attach(&self, part: ComposerPart);

    /// Changes an attached part. Files and notes alike; a note takes only `comment`.
    fn update(&self, id: &str, patch: ComposerPatch);

    /// Removes an attached part.
    fn detach(&self, id: &str);
}

// ---------------------------------------------------------------------------
// Mounted session, session screen & sessions
// ---------------------------------------------------------------------------

/// What runs in a [`BackgroundTask`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackgroundTaskType {
    /// A shell command.
    Shell,
    /// A subagent.
    Subagent,
}

/// Work the session moved to the background.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackgroundTask {
    /// The task's id.
    pub id: String,
    /// What runs (`shell` or `subagent`).
    #[serde(rename = "type")]
    pub kind: BackgroundTaskType,
    /// The task's display label.
    pub label: String,
    /// The subagent's name, for `subagent` tasks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}

/// Sidebar project summary on [`MountedSession::listed_project`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListedProject {
    /// The project's root directory.
    pub worktree: String,
    /// The user's local name for the project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The project's icon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<ProjectIcon>,
}

static NEXT_VISIT_ID: AtomicU64 = AtomicU64::new(1);

/// Identity token for one routing visit (`MountedSession.visit`: a new object each time a session
/// is routed, e.g. after Home and back; a move keeps it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VisitToken(pub u64);

impl VisitToken {
    /// Allocates a fresh unique routing visit token.
    pub fn next() -> Self {
        Self(NEXT_VISIT_ID.fetch_add(1, Ordering::SeqCst))
    }
}

/// A routed session on the session screen: its identity and data, and nothing that acts on
/// whichever session is routed. Slot inputs and panel renders receive it, and `Sessions.current`
/// returns it.
///
/// Dereferences to [`SessionRef`] (`MountedSession extends SessionRef`).
#[derive(Clone, Debug)]
pub struct MountedSession {
    /// Underlying session identity and server handle.
    pub session: SessionRef,
    /// This routing visit: a new token each time the session is routed; a move keeps it.
    pub visit: VisitToken,
    /// This session's project. `sandboxes` includes worktrees found on disk; `name` and `icon`
    /// carry the user's local overrides. Reactive.
    pub project: Option<Project>,
    /// The sidebar project whose worktree or a sandbox is this session's directory, with the
    /// user's local name and icon. `None` when no listed project is opened there. Reactive.
    pub listed_project: Option<ListedProject>,
    /// The session's workspace directory. When the session moves, the next object carries the new one.
    pub directory: String,
    /// The session runs in the project root rather than a worktree. Reactive.
    pub local: bool,
    /// Shell commands and subagents the session moved to the background; empty once another session is routed.
    pub background: Vec<BackgroundTask>,
}

impl Deref for MountedSession {
    type Target = SessionRef;

    fn deref(&self) -> &Self::Target {
        &self.session
    }
}

/// The session screen: the app's view that shows the routed session, and stays the same object
/// while it routes A, then B, then A again. Its files, comments and composer are the screen's
/// workspace models, and every action through them targets the session routed at that moment.
#[derive(Clone)]
pub struct SessionScreen {
    /// The routed workspace's files.
    pub file: Arc<dyn Files>,
    /// The line comments of the routed session's next prompt.
    pub comment: Arc<dyn Comments>,
    /// The routed session's composer.
    pub composer: Arc<dyn Composer>,
}

impl fmt::Debug for SessionScreen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionScreen")
            .field("file_root", &self.file.root())
            .finish_non_exhaustive()
    }
}

/// The session screen, while it routes the mounted session.
pub trait Screen: Send + Sync {
    /// The mounted session screen: the same object for as long as it stays mounted, whichever
    /// session it routes. Defined exactly when `Sessions.current()` is, after the screen's first
    /// render; `None` on Home, on a draft, while the route has left the mounted screen, and before
    /// the app interface mounts. Reactive.
    fn current(&self) -> Option<SessionScreen>;
}

/// The sessions of open shell tabs.
pub trait Sessions: Send + Sync {
    /// Sessions owned by open shell tabs. Empty until the app interface mounts. Reactive.
    fn list(&self) -> Vec<SessionRef>;

    /// The routed, mounted session: a new object each time a session is routed. `None` on Home,
    /// on a draft, and before the app interface mounts and during the screen's first render.
    /// Defined exactly when `Screen.current()` is, after that first render. Reactive.
    fn current(&self) -> Option<MountedSession>;

    /// Opens a session in a shell tab and routes to it, as picking it in the session list does,
    /// and adds its directory to the server's projects. Waits for the app interface to mount, then
    /// applies in call order with the other host writes. A server the app does not list opens
    /// nothing and records the error.
    fn open(&self, server: &str, session: &SessionInfo);
}

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------

/// The side region (`Layout.side`).
pub trait LayoutSide: Send + Sync {
    /// The side region is open; `false` before the app interface mounts. Reactive.
    fn opened(&self, session: &SessionRef) -> bool;

    /// Opens or closes the side region.
    fn toggle(&self, session: &SessionRef);
}

/// The inner sidebar preference every side panel shares (`Layout.sidebar`).
pub trait LayoutSidebar: Send + Sync {
    /// The inner sidebar is open; `true` until a session screen shows the preference. Reactive.
    fn opened(&self) -> bool;
}

/// The dock, where `dock` panels render (`Layout.dock`).
pub trait LayoutDock: Send + Sync {
    /// The dock is open; `false` before the app interface mounts. Reactive.
    fn opened(&self, session: &SessionRef) -> bool;

    /// Where the user placed the dock; [`DockPlacement::Side`] before the app interface mounts. Reactive.
    fn placement(&self) -> DockPlacement;
}

/// Scroll offsets the host stores per session and key (`Layout.scroll`).
pub trait LayoutScroll: Send + Sync {
    /// The stored offset; `None` when none is stored, the location is unknown, or the app
    /// interface is not mounted.
    fn get(&self, session: &SessionRef, key: &str) -> Option<ScrollOffset>;

    /// Stores an offset. Waits while the session's location is unknown.
    fn set(&self, session: &SessionRef, key: &str, value: ScrollOffset);
}

/// The session layout: side panel tabs, the dock, scroll offsets, and the settings and project
/// dialogs. Panel keys are `${extension}:${tab id}`. Nothing throws before the app interface
/// mounts: `ready()` is `false`, reads return documented defaults, and writes wait and apply in
/// call order once it mounts.
pub trait Layout: Send + Sync {
    /// Viewport under 768px. Reactive.
    fn narrow(&self) -> bool;

    /// Stored layout (tabs, scroll) has loaded; `false` before the app interface mounts. Reactive.
    fn ready(&self) -> bool;

    /// Opens a panel tab. Works for sessions that are not mounted.
    fn open(&self, key: &str, session: &SessionRef, options: Option<OpenOptions>);

    /// Removes a tab from the strip (closes the dock for a dock key) and calls its panel's `close`.
    fn close(&self, key: &str, session: &SessionRef);

    /// Closes a visible tab, else opens it. Closing the last panel the side region was opened for
    /// also closes the region.
    fn toggle(&self, key: &str, session: &SessionRef);

    /// Where a key stands. [`PanelState::Closed`] while the session's location is unknown and
    /// before the app interface mounts. Reactive.
    fn state(&self, key: &str, session: &SessionRef) -> PanelState;

    /// This extension's tab ids stored in the session's side strip, mounted or not. Empty while
    /// the session's location is unknown and before the app interface mounts. Reactive.
    fn stored(&self, session: &SessionRef) -> Vec<String>;

    /// The side region.
    fn side(&self) -> &dyn LayoutSide;

    /// The inner sidebar preference every side panel shares.
    fn sidebar(&self) -> &dyn LayoutSidebar;

    /// The dock, where `dock` panels render.
    fn dock(&self) -> &dyn LayoutDock;

    /// Scroll offsets the host stores per session and key.
    fn scroll(&self) -> &dyn LayoutScroll;

    /// Opens Settings (`page` defaults to `"general"` when `None`).
    fn settings(&self, page: Option<&str>);

    /// Opens a project on a server: a directory picker titled `title`, then a new draft.
    /// Waits until the server is listed.
    fn project(&self, server: &str, title: &str);
}

// ---------------------------------------------------------------------------
// Storage
// ---------------------------------------------------------------------------

/// Where [`Storage::store`] keeps a value.
/// - [`StorageScope::Global`]: one value for the app. The default.
/// - [`StorageScope::Server`]: one value per server, or per workspace directory on it.
/// - [`StorageScope::Session`]: one value per session.
#[derive(Clone, Debug, Default)]
pub enum StorageScope {
    /// One value for the app. The default.
    #[default]
    Global,
    /// One value per server, or per workspace directory on it.
    Server {
        /// The server's `ServerRef.id`.
        server: String,
        /// A workspace directory on that server; `None` for one value per server.
        directory: Option<String>,
    },
    /// One value per session.
    Session {
        /// The session.
        session: Box<SessionRef>,
    },
}

/// What [`Storage::store`] opens.
#[derive(Clone)]
pub struct StoreOptions<T = Value> {
    /// Decodes the stored JSON, as `StoreDeclaration.schema` does.
    pub schema: CodecFn,
    /// The value before anything is stored, and after `remove`.
    pub initial: T,
    /// Where the value lives. Defaults to [`StorageScope::Global`].
    pub scope: StorageScope,
    /// Imports an older host key of the same storage once, or the first of several that holds a value.
    pub from: Vec<StoreFrom>,
}

impl<T: fmt::Debug> fmt::Debug for StoreOptions<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoreOptions")
            .field("initial", &self.initial)
            .field("scope", &self.scope)
            .field("from", &self.from)
            .finish()
    }
}

/// Options for [`Storage::memory`].
#[derive(Clone, Debug)]
pub struct MemoryOptions<T = Value> {
    /// The value the first open creates.
    pub initial: T,
}

/// Options for [`Storage::remove`].
#[derive(Clone, Debug, Default)]
pub struct StorageRemoveOptions {
    /// The store's scope. Defaults to [`StorageScope::Global`].
    pub scope: StorageScope,
    /// The store's `from`.
    pub from: Vec<StoreFrom>,
}

/// Draft mutator passed to the setter returned by [`Storage::memory`].
pub type MemoryMutator<T = Value> = Box<dyn FnOnce(&mut T) + Send>;

/// Setter half of the tuple returned by [`Storage::memory`].
pub type MemorySetter<T = Value> = Arc<dyn Fn(MemoryMutator<T>) + Send + Sync>;

/// Pair `[Store<T>, setter]` returned by [`Storage::memory`].
pub type MemoryStore<T = Value> = (Arc<Mutex<T>>, MemorySetter<T>);

/// Window storage, in the extension's namespace (`extension.<id>.<key>`). Synced across windows.
/// On desktop it loads over IPC, so a value is `None` until it loads; on the web it is synchronous.
pub trait Storage: Send + Sync {
    /// Opens a durable, schema-decoded store for keys only known at runtime.
    fn store(
        &self,
        key: &str,
        options: StoreOptions<Value>,
    ) -> Box<dyn Persisted<Value> + Send + Sync>;

    /// Window-local state that survives extension reloads, but not a window reload.
    /// The first open of a key creates it; later opens return the same store and ignore `initial`.
    fn memory(&self, key: &str, options: MemoryOptions<Value>) -> MemoryStore<Value>;

    /// Deletes the value, so opening the key again reads its `initial`.
    fn remove(&self, key: &str, options: Option<StorageRemoveOptions>);
}

// ---------------------------------------------------------------------------
// System & Desktop
// ---------------------------------------------------------------------------

/// File payload passed to [`System::save`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveFileInput {
    /// The suggested file name.
    pub name: String,
    /// The file's content.
    pub content: String,
}

/// System services that work on every platform.
pub trait System: Send + Sync {
    /// Copies text to the clipboard.
    fn copy(&self, text: &str) -> HostFuture<Result<(), String>>;

    /// Saves a file: a save dialog on desktop, a download on the web.
    /// Resolves `false` when the user cancelled the desktop dialog; always `true` on the web.
    fn save(&self, file: SaveFileInput) -> HostFuture<Result<bool, String>>;

    /// Opens a URL in the system browser; desktop opens `file://` URLs with the default app.
    /// For links inside the app, use [`Links::open`].
    fn open_external(&self, url: &str);
}

/// Desktop-only abilities; `ctx.desktop` is `None` on the web.
pub trait Desktop: Send + Sync {
    /// The operating system.
    fn os(&self) -> Os;

    /// This window's id.
    fn window(&self) -> &str;

    /// The window's zoom factor; `1.0` is 100%.
    fn zoom(&self) -> f64;

    /// Opens a path with an app, or with the default app when `app` is `None`.
    fn launch(&self, path: &str, app: Option<&str>) -> HostFuture<Result<(), String>>;

    /// Keeps the window focused for automation and debugging.
    fn force_focus(&self, enabled: bool) -> HostFuture<Result<(), String>>;

    /// Shows a path in the system file manager. Returns `false` when it could not.
    fn reveal(&self, path: &str) -> HostFuture<Result<bool, String>>;

    /// Whether an app is installed.
    fn installed(&self, app: &str) -> HostFuture<Result<bool, String>>;
}

// ---------------------------------------------------------------------------
// Locale, Appearance, Router, Keybinds, Servers
// ---------------------------------------------------------------------------

/// The interface language and its writing direction.
pub trait Locale: Send + Sync {
    /// BCP 47 locale of the interface language, for formatting. Reactive.
    fn locale(&self) -> String;

    /// The writing direction (`ltr` or `rtl`). Reactive.
    fn direction(&self) -> Direction;

    /// Overrides the writing direction.
    fn set_direction(&self, direction: Direction);
}

/// Font role accepted by [`Appearance::font`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FontKind {
    /// The terminal and code font.
    #[default]
    Mono,
}

/// The user's appearance settings.
pub trait Appearance: Send + Sync {
    /// The CSS font family the user chose; the default mono font before the app interface mounts. Reactive.
    fn font(&self, kind: FontKind) -> String;
}

/// The app's route.
pub trait Router: Send + Sync {
    /// A route transition is in progress. Reactive.
    fn routing(&self) -> bool;

    /// The current route path with its query string; `""` before the app interface mounts. Reactive.
    fn path(&self) -> String;
}

/// The effective keybinds of published commands.
pub trait Keybinds: Send + Sync {
    /// Display parts of a published command's effective keybind, e.g. `["Ctrl", "`"]`.
    /// Empty when unbound. Reactive.
    fn keybind(&self, command: &str) -> Vec<String>;

    /// Display parts of a chord the app does not own, e.g. `"mod+shift+c"`.
    fn keys(&self, bind: &str) -> Vec<String>;

    /// Whether the event matches a published command's effective keybind.
    fn matches(&self, command: &str, event: &KeyboardEvent) -> bool;
}

/// The servers the app lists.
pub trait Servers: Send + Sync {
    /// Ids of the servers the app lists (`ServerRef.id`). Reactive.
    fn list(&self) -> Vec<String>;

    /// A listed server's ref, already authenticated for this window.
    /// Returns `None` while the app does not list the server, and before the app interface mounts. Reactive.
    fn get(&self, id: &str) -> Option<ServerRef>;
}

// ---------------------------------------------------------------------------
// Review contributions
// ---------------------------------------------------------------------------

/// The immutable input a review lens receives.
#[derive(Clone, Debug)]
pub struct ReviewLensInput {
    /// The session whose review is being projected.
    pub session: MountedSession,
    /// The owning session screen.
    pub screen: SessionScreen,
    /// The workspace-relative file path.
    pub file: String,
    /// The file's unified patch.
    pub patch: String,
    /// The hunk being considered; absent while the lens filters the whole file.
    pub hunk: Option<ReviewHunk>,
    /// Aborts when the contribution, its owner, or its extension goes away.
    pub signal: AbortSignal,
}

/// Narrowed input passed to [`ReviewLens::hunk`] (`ReviewLensInput & { readonly hunk: ReviewHunk }`).
#[derive(Clone, Debug)]
pub struct ReviewLensHunkInput {
    /// The session whose review is being projected.
    pub session: MountedSession,
    /// The owning session screen.
    pub screen: SessionScreen,
    /// The workspace-relative file path.
    pub file: String,
    /// The file's unified patch.
    pub patch: String,
    /// The hunk being considered.
    pub hunk: ReviewHunk,
    /// Aborts when the contribution, its owner, or its extension goes away.
    pub signal: AbortSignal,
}

/// Predicate deciding whether a file remains visible in Review.
pub type ReviewLensFilePredicate = Arc<dyn Fn(&ReviewLensInput) -> bool + Send + Sync>;

/// Predicate deciding whether one hunk remains in a visible file in Review.
pub type ReviewLensHunkPredicate = Arc<dyn Fn(&ReviewLensHunkInput) -> bool + Send + Sync>;

/// A plugin-provided filter for files and hunks in Review.
#[derive(Clone)]
pub struct ReviewLens {
    /// Stable id, unique within the extension.
    pub id: String,
    /// Human-readable label used in diagnostics.
    pub title: String,
    /// Decides whether a file remains visible. `None` keeps every file.
    pub file: Option<ReviewLensFilePredicate>,
    /// Decides whether one hunk remains in a visible file. `None` keeps every hunk.
    pub hunk: Option<ReviewLensHunkPredicate>,
}

impl fmt::Debug for ReviewLens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReviewLens")
            .field("id", &self.id)
            .field("title", &self.title)
            .field("has_file", &self.file.is_some())
            .field("has_hunk", &self.hunk.is_some())
            .finish()
    }
}

/// Severity used to style a review annotation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewAnnotationSeverity {
    #[default]
    Info,
    Warning,
    Error,
}

/// One lazy observation drawn at a changed line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewAnnotation {
    /// Stable id within the annotation source and file.
    pub id: String,
    /// One-based line number on the selected side.
    pub line: i64,
    /// Which side of the diff owns the line. Defaults to [`LineSide::Additions`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<LineSide>,
    /// Compact annotation title.
    pub title: String,
    /// Optional explanatory text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// Visual severity. Defaults to [`ReviewAnnotationSeverity::Info`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub severity: Option<ReviewAnnotationSeverity>,
}

impl ReviewAnnotation {
    /// Effective diff side (`additions` when omitted).
    pub fn effective_side(&self) -> LineSide {
        self.side.unwrap_or(LineSide::Additions)
    }

    /// Effective visual severity (`info` when omitted).
    pub fn effective_severity(&self) -> ReviewAnnotationSeverity {
        self.severity.unwrap_or(ReviewAnnotationSeverity::Info)
    }
}

/// Input for a lazy review annotation source.
#[derive(Clone, Debug)]
pub struct ReviewAnnotationInput {
    /// The session whose review is visible.
    pub session: MountedSession,
    /// The owning session screen.
    pub screen: SessionScreen,
    /// The visible workspace-relative file path.
    pub file: String,
    /// The visible file's unified patch.
    pub patch: String,
    /// Aborts when the file stops being visible or the contribution goes away.
    pub signal: AbortSignal,
}

/// Future returned by [`ReviewAnnotationSource::load`].
pub type ReviewAnnotationFuture = HostFuture<Result<Vec<ReviewAnnotation>, String>>;

/// Loader callback backing [`ReviewAnnotationSource`].
pub type ReviewAnnotationLoader =
    Arc<dyn Fn(ReviewAnnotationInput) -> ReviewAnnotationFuture + Send + Sync>;

/// A plugin-provided, lazy source of line observations.
#[derive(Clone)]
pub struct ReviewAnnotationSource {
    /// Stable id, unique within the extension.
    pub id: String,
    /// Human-readable source label used in diagnostics.
    pub title: String,
    /// Loads observations only for the visible file. The host truncates results to its per-file budget.
    pub load: ReviewAnnotationLoader,
}

impl ReviewAnnotationSource {
    /// Creates an annotation source from a synchronous loader function.
    pub fn sync(
        id: impl Into<String>,
        title: impl Into<String>,
        load: impl Fn(ReviewAnnotationInput) -> Vec<ReviewAnnotation> + Send + Sync + 'static,
    ) -> Self {
        let loader = Arc::new(load);
        Self {
            id: id.into(),
            title: title.into(),
            load: Arc::new(move |input| {
                let items = loader(input);
                Box::pin(async move { Ok(items) })
            }),
        }
    }

    /// Invokes the annotation loader.
    pub fn load(&self, input: ReviewAnnotationInput) -> ReviewAnnotationFuture {
        (self.load)(input)
    }
}

impl fmt::Debug for ReviewAnnotationSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReviewAnnotationSource")
            .field("id", &self.id)
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}

/// Context passed to a review action.
#[derive(Clone, Debug)]
pub struct ReviewActionInput {
    /// The session whose review owns the action.
    pub session: MountedSession,
    /// The owning session screen.
    pub screen: SessionScreen,
    /// The active workspace-relative file, when one is selected.
    pub file: Option<String>,
    /// The focused comment id for a comment action, when available.
    pub comment_id: Option<String>,
    /// Aborts when the action's contribution goes away.
    pub signal: AbortSignal,
}

/// Availability predicate for [`ReviewAction::when`].
pub type ReviewActionWhen = Arc<dyn Fn(&ReviewActionInput) -> bool + Send + Sync>;

/// Execution callback for [`ReviewAction::run`].
pub type ReviewActionRunner =
    Arc<dyn Fn(ReviewActionInput) -> HostFuture<Result<(), String>> + Send + Sync>;

/// A plugin-provided action in the review toolbar, file, comment, or change-request surface.
#[derive(Clone)]
pub struct ReviewAction {
    /// Stable id, unique within the extension.
    pub id: String,
    /// Button or menu label.
    pub title: String,
    /// Surface that hosts the action.
    pub placement: ReviewActionPlacement,
    /// Optional shared icon name.
    pub icon: Option<String>,
    /// Controls whether the action is available for the current context.
    /// `None` shows the action whenever its placement is visible.
    pub when: Option<ReviewActionWhen>,
    /// Runs the action. Rejections are reported without breaking Review.
    pub run: ReviewActionRunner,
}

impl ReviewAction {
    /// Evaluates [`Self::when`], defaulting to `true` when omitted.
    pub fn is_available(&self, input: &ReviewActionInput) -> bool {
        self.when.as_ref().is_none_or(|pred| pred(input))
    }

    /// Runs the action with `input`.
    pub fn run(&self, input: ReviewActionInput) -> HostFuture<Result<(), String>> {
        (self.run)(input)
    }
}

impl fmt::Debug for ReviewAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReviewAction")
            .field("id", &self.id)
            .field("title", &self.title)
            .field("placement", &self.placement)
            .field("icon", &self.icon)
            .field("has_when", &self.when.is_some())
            .finish_non_exhaustive()
    }
}

/// Registration API for plugin contributions to Review.
pub trait Review: Send + Sync {
    /// Adds a file/hunk lens. Withdrawn with the current owner, else with the extension.
    fn lens(&self, lens: ReviewLens) -> Cleanup;

    /// Adds a lazy line-annotation source. Withdrawn with the current owner, else with the extension.
    fn annotations(&self, source: ReviewAnnotationSource) -> Cleanup;

    /// Adds an action to a Review surface. Withdrawn with the current owner, else with the extension.
    fn action(&self, action: ReviewAction) -> Cleanup;
}

// ---------------------------------------------------------------------------
// Workspaces, Links & Dialogs
// ---------------------------------------------------------------------------

/// Event kinds supported by [`Workspaces::on`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkspaceEvent {
    /// The user removed a workspace directory from a server.
    Remove,
}

/// Workspace lifecycle events.
pub trait Workspaces: Send + Sync {
    /// Listens to an event. The listener is removed with the current owner, else with the extension.
    fn on(&self, event: WorkspaceEvent, handler: WorkspaceRemovedHandler) -> Cleanup;
}

/// A local link the app routes to a `LinkHandler`, e.g. a file path in a message.
///
/// Mirrors `Link` from `packages/gui-extensions/src/sdk/registries.ts`.
#[derive(Clone, Debug, Default)]
pub struct Link {
    /// The link target: a path, URL or `file://` link.
    pub href: String,
    /// The extension that produced the linked item, e.g. the origin of a composer comment.
    pub origin: Option<String>,
    /// The path is a known workspace file (e.g. a palette result), not a guess from text.
    pub exact: Option<bool>,
    /// Must not switch the narrow-screen view: the agent opened it or the user opened it from
    /// where they stay. Handlers pass it to `Layout.open`.
    pub background: Option<bool>,
    /// Workspace-relative directory the link was written in.
    pub base: Option<String>,
    /// The session the link belongs to.
    pub session: Option<SessionRef>,
}

/// Routes local links to the extensions that handle them.
pub trait Links: Send + Sync {
    /// Routes a local link to the `LinkHandler` with the highest priority that matches it.
    /// Returns `false` when no handler matches.
    fn open(&self, link: &Link) -> bool;

    /// Whether a link's target exists, so text that names it can be styled as a link.
    /// Returns `false` when no handler matches, the handler has no `exists`, or the target does not exist.
    fn exists(&self, link: &Link) -> HostFuture<bool>;
}

/// One dialog [`Dialogs::open`] opened.
pub trait DialogHandle: Send + Sync {
    /// Closes this dialog, wherever it is in the stack; another dialog stays open.
    /// Does nothing once the dialog closed.
    fn close(&self);
}

/// Idempotent [`DialogHandle`] backed by [`OnceCleanup`].
#[derive(Clone)]
pub struct OnceDialogHandle {
    cleanup: OnceCleanup,
}

impl OnceDialogHandle {
    pub fn new(on_close: impl FnOnce() + Send + 'static) -> Self {
        Self {
            cleanup: OnceCleanup::new(on_close),
        }
    }

    pub fn is_open(&self) -> bool {
        self.cleanup.is_active()
    }
}

impl DialogHandle for OnceDialogHandle {
    fn close(&self) {
        self.cleanup.call();
    }
}

/// Options for [`Dialogs::open`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogOpenOptions {
    /// Closes every open dialog first, the host's and other extensions' too. Defaults to `false`.
    #[serde(default)]
    pub replace: bool,
}

/// Headless dialog render callback receiving the dialog's handle (`(dialog: DialogHandle) => JSX.Element`).
pub type DialogRenderFn = Arc<dyn Fn(Arc<dyn DialogHandle>) + Send + Sync>;

/// Dialogs. The render runs with this extension's context. A dialog closes when the owner that
/// opened it ends, else when the extension goes away.
pub trait Dialogs: Send + Sync {
    /// Opens a dialog above the open ones, returning its handle.
    fn open(
        &self,
        render: DialogRenderFn,
        options: Option<DialogOpenOptions>,
    ) -> Arc<dyn DialogHandle>;

    /// Some dialog is open. Reactive.
    fn active(&self) -> bool;
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::money::USD;
    use crate::schema::project_id::ProjectID;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session::{Info as SessionInfoStruct, Time as SessionTime};
    use crate::schema::session_id::SessionID;
    use crate::schema::token_usage::Info as TokenUsageInfo;
    use serde_json::json;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, AtomicUsize};

    fn sample_server() -> ServerRef {
        ServerRef {
            id: "sidecar".to_owned(),
            name: String::new(),
            url: "http://127.0.0.1:4096".to_owned(),
            password: None,
            client: Arc::new(StaticOpenCodeClient::new("http://127.0.0.1:4096")),
            data: Arc::new(EmptyServerData),
            local: true,
            builtin: true,
            compatible: true,
            connected: true,
        }
    }

    fn sample_session() -> SessionRef {
        let server = sample_server();
        SessionRef {
            key: SessionRef::make_key(&server.id, "ses_1"),
            id: "ses_1".to_owned(),
            tab: "tab-1".to_owned(),
            server,
            pending: false,
            location: Some(LocationRef {
                directory: AbsolutePath::new("/repo"),
                workspace_id: None,
            }),
        }
    }

    struct MemoryFiles {
        root: String,
        selection: MemorySelection,
        scroll: MemoryScroll,
        tree: MemoryTree,
        files: Mutex<HashMap<String, FileState>>,
    }

    #[derive(Default)]
    struct MemorySelection {
        ranges: Mutex<HashMap<String, Option<LineRange>>>,
    }

    impl FilesSelection for MemorySelection {
        fn get(&self, path: &str) -> Option<Option<LineRange>> {
            self.ranges.lock().unwrap().get(path).copied()
        }

        fn set(&self, path: &str, range: Option<LineRange>) {
            self.ranges.lock().unwrap().insert(path.to_owned(), range);
        }
    }

    #[derive(Default)]
    struct MemoryScroll {
        offsets: Mutex<HashMap<String, FileScrollOffset>>,
    }

    impl FilesScroll for MemoryScroll {
        fn get(&self, path: &str) -> FileScrollOffset {
            self.offsets
                .lock()
                .unwrap()
                .get(path)
                .copied()
                .unwrap_or_default()
        }

        fn set(&self, path: &str, value: FileScrollOffset) {
            let mut map = self.offsets.lock().unwrap();
            let entry = map.entry(path.to_owned()).or_default();
            if value.top.is_some() {
                entry.top = value.top;
            }
            if value.left.is_some() {
                entry.left = value.left;
            }
        }
    }

    #[derive(Default)]
    struct MemoryTree {
        dirs: Mutex<HashMap<String, FileTreeDirState>>,
        entries: Mutex<HashMap<String, Vec<FileNode>>>,
    }

    impl FilesTree for MemoryTree {
        fn list(&self, path: &str) -> Vec<FileNode> {
            self.entries
                .lock()
                .unwrap()
                .get(path)
                .cloned()
                .unwrap_or_default()
        }

        fn state(&self, path: &str) -> Option<FileTreeDirState> {
            self.dirs.lock().unwrap().get(path).cloned()
        }

        fn sync(
            &self,
            path: &str,
            _options: Option<FileTreeSyncOptions>,
        ) -> HostFuture<Result<(), String>> {
            let mut dirs = self.dirs.lock().unwrap();
            let entry = dirs.entry(path.to_owned()).or_default();
            entry.loaded = Some(true);
            Box::pin(async { Ok(()) })
        }

        fn expand(&self, path: &str, options: Option<FileTreeExpandOptions>) {
            let opts = options.unwrap_or_default();
            let mut dirs = self.dirs.lock().unwrap();
            let entry = dirs.entry(path.to_owned()).or_default();
            entry.expanded = true;
            if opts.list {
                entry.loaded = Some(true);
            }
        }

        fn collapse(&self, path: &str) {
            let mut dirs = self.dirs.lock().unwrap();
            let entry = dirs.entry(path.to_owned()).or_default();
            entry.expanded = false;
        }
    }

    impl Files for MemoryFiles {
        fn root(&self) -> &str {
            &self.root
        }

        fn ready(&self) -> bool {
            true
        }

        fn resolve(&self, path: &str) -> String {
            path.strip_prefix(&format!("{}/", self.root))
                .unwrap_or(path)
                .to_owned()
        }

        fn absolute(&self, path: &str) -> bool {
            path.starts_with('/')
        }

        fn get(&self, path: &str) -> Option<FileState> {
            self.files.lock().unwrap().get(path).cloned()
        }

        fn missing(&self, path: &str) -> bool {
            self.files
                .lock()
                .unwrap()
                .get(path)
                .and_then(|f| f.not_found)
                .unwrap_or(false)
        }

        fn sync(
            &self,
            path: &str,
            _options: Option<FileSyncOptions>,
        ) -> HostFuture<Result<(), String>> {
            self.files.lock().unwrap().insert(
                path.to_owned(),
                FileState {
                    path: path.to_owned(),
                    name: path.rsplit('/').next().unwrap_or(path).to_owned(),
                    loaded: Some(true),
                    loading: Some(false),
                    not_found: Some(false),
                    error: None,
                    content: Some(FileContent {
                        kind: FileContentType::Text,
                        content: "hello".to_owned(),
                        diff: None,
                        patch: None,
                        encoding: None,
                        mime_type: Some("text/plain".to_owned()),
                        size: Some(5),
                    }),
                },
            );
            Box::pin(async { Ok(()) })
        }

        fn exists(&self, path: &str) -> HostFuture<bool> {
            let found = self.files.lock().unwrap().contains_key(path);
            Box::pin(async move { found })
        }

        fn search(
            &self,
            query: &str,
            options: Option<FileSearchOptions>,
        ) -> HostFuture<Result<Vec<String>, String>> {
            let opts = options.unwrap_or_default();
            if opts.signal.as_ref().is_some_and(AbortSignal::is_aborted) {
                return Box::pin(async { Err("aborted".to_owned()) });
            }
            let mut results: Vec<String> = self
                .files
                .lock()
                .unwrap()
                .keys()
                .filter(|k| k.contains(query))
                .cloned()
                .collect();
            results.sort();
            if let Some(limit) = opts.limit {
                results.truncate(limit);
            }
            Box::pin(async move { Ok(results) })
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

    #[derive(Default)]
    struct MemoryCommentSlot {
        current: Mutex<Option<CommentRef>>,
    }

    impl CommentSlot for MemoryCommentSlot {
        fn current(&self) -> Option<CommentRef> {
            self.current.lock().unwrap().clone()
        }

        fn set(&self, value: Option<CommentRef>) {
            *self.current.lock().unwrap() = value;
        }
    }

    #[derive(Default)]
    struct MemoryComments {
        items: Mutex<Vec<Comment>>,
        next_id: AtomicU64,
        focus: MemoryCommentSlot,
        active: MemoryCommentSlot,
    }

    impl Comments for MemoryComments {
        fn list(&self, file: Option<&str>) -> Vec<Comment> {
            let guard = self.items.lock().unwrap();
            match file {
                Some(f) => guard.iter().filter(|c| c.file == f).cloned().collect(),
                None => guard.clone(),
            }
        }

        fn add(&self, input: CommentInput) -> Comment {
            let seq = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
            let created = Comment {
                id: format!("c-{seq}"),
                time: 1_700_000_000_000.0,
                file: input.file.clone(),
                selection: input.selection,
                comment: input.comment,
            };
            self.items.lock().unwrap().push(created.clone());
            self.focus.set(Some(CommentRef {
                file: created.file.clone(),
                id: created.id.clone(),
            }));
            created
        }

        fn update(&self, id: &str, comment: &str) {
            if let Some(item) = self.items.lock().unwrap().iter_mut().find(|c| c.id == id) {
                item.comment = comment.to_owned();
            }
        }

        fn remove(&self, id: &str) {
            self.items.lock().unwrap().retain(|c| c.id != id);
        }

        fn focus(&self) -> &dyn CommentSlot {
            &self.focus
        }

        fn active(&self) -> &dyn CommentSlot {
            &self.active
        }
    }

    #[derive(Default)]
    struct MemoryComposer {
        parts: Mutex<Vec<ComposerPart>>,
    }

    impl Composer for MemoryComposer {
        fn attach(&self, part: ComposerPart) {
            self.parts.lock().unwrap().push(part);
        }

        fn update(&self, id: &str, patch: ComposerPatch) {
            for part in self.parts.lock().unwrap().iter_mut() {
                match part {
                    ComposerPart::File(file) if file.comment_id.as_deref() == Some(id) => {
                        if let Some(ref c) = patch.comment {
                            file.comment = Some(c.clone());
                        }
                        if let Some(ref p) = patch.preview {
                            file.preview = Some(p.clone());
                        }
                    }
                    ComposerPart::Note(note) if note.comment_id == id => {
                        if let Some(ref c) = patch.comment {
                            note.comment = c.clone();
                        }
                    }
                    _ => {}
                }
            }
        }

        fn detach(&self, id: &str) {
            self.parts.lock().unwrap().retain(|part| match part {
                ComposerPart::File(file) => file.comment_id.as_deref() != Some(id),
                ComposerPart::Note(note) => note.comment_id != id,
            });
        }
    }

    fn sample_screen() -> SessionScreen {
        SessionScreen {
            file: Arc::new(MemoryFiles {
                root: "/repo".to_owned(),
                selection: MemorySelection::default(),
                scroll: MemoryScroll::default(),
                tree: MemoryTree::default(),
                files: Mutex::new(HashMap::new()),
            }),
            comment: Arc::new(MemoryComments::default()),
            composer: Arc::new(MemoryComposer::default()),
        }
    }

    #[test]
    fn server_ref_and_mounted_session_identity_and_deref() {
        let server = sample_server();
        assert_eq!(server.display_name(), "sidecar");
        assert_eq!(server.client.base_url(), "http://127.0.0.1:4096");
        assert!(server.data.projects().is_empty());
        assert!(server.data.sessions().is_empty());

        let mut named = server.clone();
        named.name = "Local".to_owned();
        assert_eq!(named.display_name(), "Local");

        let v1 = VisitToken::next();
        let v2 = VisitToken::next();
        assert_ne!(v1, v2);

        let mounted = MountedSession {
            session: sample_session(),
            visit: v1,
            project: Some(Project {
                id: "proj_1".to_owned(),
                worktree: "/repo".to_owned(),
                ..Project::default()
            }),
            listed_project: Some(ListedProject {
                worktree: "/repo".to_owned(),
                name: Some("RedCode".to_owned()),
                icon: Some(ProjectIcon {
                    url: None,
                    r#override: Some("folder".to_owned()),
                    color: None,
                }),
            }),
            directory: "/repo".to_owned(),
            local: true,
            background: vec![BackgroundTask {
                id: "bg-1".to_owned(),
                kind: BackgroundTaskType::Subagent,
                label: "Code review".to_owned(),
                agent: Some("reviewer".to_owned()),
            }],
        };

        // Deref<Target = SessionRef>
        assert_eq!(mounted.key, "sidecar\nses_1");
        assert_eq!(mounted.id, "ses_1");
        assert_eq!(mounted.tab, "tab-1");
        assert!(!mounted.pending);
        assert_eq!(mounted.background[0].kind, BackgroundTaskType::Subagent);

        let bg_json = serde_json::to_value(&mounted.background[0]).unwrap();
        assert_eq!(
            bg_json,
            json!({
                "id": "bg-1",
                "type": "subagent",
                "label": "Code review",
                "agent": "reviewer"
            })
        );
    }

    #[tokio::test]
    async fn files_comments_and_composer_contracts_behave_1_to_1() {
        let composer = Arc::new(MemoryComposer::default());
        let screen = SessionScreen {
            file: Arc::new(MemoryFiles {
                root: "/repo".to_owned(),
                selection: MemorySelection::default(),
                scroll: MemoryScroll::default(),
                tree: MemoryTree::default(),
                files: Mutex::new(HashMap::new()),
            }),
            comment: Arc::new(MemoryComments::default()),
            composer: Arc::clone(&composer) as Arc<dyn Composer>,
        };

        assert_eq!(screen.file.root(), "/repo");
        assert!(screen.file.ready());
        assert_eq!(screen.file.resolve("/repo/src/lib.rs"), "src/lib.rs");
        assert!(screen.file.absolute("/etc/hosts"));
        assert!(!screen.file.absolute("src/lib.rs"));

        screen.file.sync("src/lib.rs", None).await.unwrap();
        assert!(screen.file.exists("src/lib.rs").await);
        assert!(!screen.file.missing("src/lib.rs"));
        let state = screen.file.get("src/lib.rs").expect("synced file state");
        assert_eq!(state.name, "lib.rs");
        assert_eq!(state.loaded, Some(true));

        let hits = screen
            .file
            .search("lib", Some(FileSearchOptions::default()))
            .await
            .unwrap();
        assert_eq!(hits, vec!["src/lib.rs"]);

        let aborted = AbortSignal::new();
        aborted.abort();
        let err = screen
            .file
            .search(
                "lib",
                Some(FileSearchOptions {
                    kind: FileSearchKind::Any,
                    limit: Some(10),
                    signal: Some(aborted),
                }),
            )
            .await
            .unwrap_err();
        assert_eq!(err, "aborted");

        // Selection distinguishes undefined (None), cleared/null (Some(None)), and range (Some(Some(_))).
        assert_eq!(screen.file.selection().get("src/lib.rs"), None);
        let range = LineRange {
            start: 10.0,
            end: 20.0,
            side: Some(LineSide::Additions),
            end_side: None,
        };
        screen.file.selection().set("src/lib.rs", Some(range));
        assert_eq!(screen.file.selection().get("src/lib.rs"), Some(Some(range)));
        screen.file.selection().set("src/lib.rs", None);
        assert_eq!(screen.file.selection().get("src/lib.rs"), Some(None));

        // Partial scroll updates preserve omitted axes.
        screen.file.scroll().set(
            "src/lib.rs",
            FileScrollOffset {
                top: Some(120.0),
                left: None,
            },
        );
        screen.file.scroll().set(
            "src/lib.rs",
            FileScrollOffset {
                top: None,
                left: Some(24.0),
            },
        );
        assert_eq!(
            screen.file.scroll().get("src/lib.rs"),
            FileScrollOffset {
                top: Some(120.0),
                left: Some(24.0),
            }
        );

        // Tree expand defaults to list=true; collapse keeps loaded state.
        assert!(FileTreeExpandOptions::default().list);
        screen.file.tree().expand("src", None);
        let dir_state = screen.file.tree().state("src").unwrap();
        assert!(dir_state.expanded);
        assert_eq!(dir_state.loaded, Some(true));
        screen.file.tree().collapse("src");
        assert!(!screen.file.tree().state("src").unwrap().expanded);

        // Comments add, focus, update, remove.
        let added = screen.comment.add(CommentInput {
            file: "src/lib.rs".to_owned(),
            selection: range,
            comment: "Check bounds".to_owned(),
        });
        assert_eq!(screen.comment.list(Some("src/lib.rs")).len(), 1);
        assert_eq!(
            screen.comment.focus().current(),
            Some(CommentRef {
                file: "src/lib.rs".to_owned(),
                id: added.id.clone(),
            })
        );
        screen.comment.update(&added.id, "Check overflow");
        assert_eq!(screen.comment.list(None)[0].comment, "Check overflow");
        screen.comment.remove(&added.id);
        assert!(screen.comment.list(None).is_empty());

        // Composer file + note tagged serialization & update/detach.
        let file_part = ComposerPart::File(ComposerFile {
            path: "src/lib.rs".to_owned(),
            selection: Some(FileSelection {
                start_line: 1.0,
                start_char: 0.0,
                end_line: 3.0,
                end_char: 5.0,
            }),
            preview: Some("fn main()".to_owned()),
            comment: Some("Explain".to_owned()),
            comment_id: Some("c1".to_owned()),
            comment_origin: Some(CommentOrigin::Review),
        });
        let file_json = serde_json::to_value(&file_part).unwrap();
        assert_eq!(file_json["type"], json!("file"));
        assert_eq!(file_json["commentID"], json!("c1"));
        assert_eq!(file_json["commentOrigin"], json!("review"));

        let note_part = ComposerPart::Note(ComposerNote {
            origin: "browser".to_owned(),
            label: "button#save".to_owned(),
            icon: "select-element".to_owned(),
            subject: "Save button".to_owned(),
            href: Some("tab-1".to_owned()),
            live: Some(LiveNote {
                subject: "Live save button".to_owned(),
                href: Some("tab-1#live".to_owned()),
            }),
            comment: "Align left".to_owned(),
            comment_id: "n1".to_owned(),
        });
        let note_json = serde_json::to_value(&note_part).unwrap();
        assert_eq!(note_json["type"], json!("note"));
        assert_eq!(note_json["commentID"], json!("n1"));

        let context_item: FileContextItem = match &file_part {
            ComposerPart::File(f) => f.clone().into(),
            ComposerPart::Note(_) => unreachable!(),
        };
        assert_eq!(context_item.path, "src/lib.rs");
        assert_eq!(context_item.comment_id.as_deref(), Some("c1"));

        screen.composer.attach(file_part);
        screen.composer.attach(note_part);
        screen.composer.update(
            "n1",
            ComposerPatch {
                comment: Some("Align right".to_owned()),
                preview: None,
            },
        );
        screen.composer.detach("c1");

        let remaining = composer.parts.lock().unwrap();
        assert_eq!(remaining.len(), 1);
        match &remaining[0] {
            ComposerPart::Note(note) => {
                assert_eq!(note.comment_id, "n1");
                assert_eq!(note.comment, "Align right");
            }
            ComposerPart::File(_) => panic!("expected note to remain after detaching c1"),
        }
    }

    #[tokio::test]
    async fn review_types_defaults_and_loaders() {
        let ann = ReviewAnnotation {
            id: "a1".to_owned(),
            line: 42,
            side: None,
            title: "Potential race".to_owned(),
            body: Some("Guard with mutex".to_owned()),
            severity: None,
        };
        assert_eq!(ann.effective_side(), LineSide::Additions);
        assert_eq!(ann.effective_severity(), ReviewAnnotationSeverity::Info);

        let ann_json = serde_json::to_value(&ann).unwrap();
        assert!(ann_json.get("side").is_none());
        assert!(ann_json.get("severity").is_none());
        assert_eq!(
            serde_json::from_value::<ReviewAnnotation>(ann_json).unwrap(),
            ann
        );

        let screen = sample_screen();
        let mounted = MountedSession {
            session: sample_session(),
            visit: VisitToken::next(),
            project: None,
            listed_project: None,
            directory: "/repo".to_owned(),
            local: true,
            background: Vec::new(),
        };

        let lens = ReviewLens {
            id: "rs-only".to_owned(),
            title: "Rust files only".to_owned(),
            file: Some(Arc::new(|input| input.file.ends_with(".rs"))),
            hunk: Some(Arc::new(|input| !input.hunk.lines.is_empty())),
        };
        let lens_input = ReviewLensInput {
            session: mounted.clone(),
            screen: screen.clone(),
            file: "src/app.rs".to_owned(),
            patch: "@@ -1 +1 @@\n+line".to_owned(),
            hunk: None,
            signal: AbortSignal::new(),
        };
        assert!((lens.file.as_ref().unwrap())(&lens_input));
        let hunk_input = ReviewLensHunkInput {
            session: mounted.clone(),
            screen: screen.clone(),
            file: "src/app.rs".to_owned(),
            patch: "@@ -1 +1 @@\n+line".to_owned(),
            hunk: ReviewHunk {
                header: "@@ -1 +1 @@".to_owned(),
                lines: vec!["+line".to_owned()],
            },
            signal: AbortSignal::new(),
        };
        assert!((lens.hunk.as_ref().unwrap())(&hunk_input));

        let source = ReviewAnnotationSource::sync("lint", "Lint", move |input| {
            vec![ReviewAnnotation {
                id: format!("hit:{}", input.file),
                line: 7,
                side: Some(LineSide::Deletions),
                title: "Removed check".to_owned(),
                body: None,
                severity: Some(ReviewAnnotationSeverity::Warning),
            }]
        });
        let loaded = source
            .load(ReviewAnnotationInput {
                session: mounted.clone(),
                screen: screen.clone(),
                file: "src/app.rs".to_owned(),
                patch: "@@ -1 +1 @@".to_owned(),
                signal: AbortSignal::new(),
            })
            .await
            .unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].effective_side(), LineSide::Deletions);
        assert_eq!(
            loaded[0].effective_severity(),
            ReviewAnnotationSeverity::Warning
        );

        let ran = Arc::new(AtomicBool::new(false));
        let ran_clone = Arc::clone(&ran);
        let action = ReviewAction {
            id: "approve".to_owned(),
            title: "Approve".to_owned(),
            placement: ReviewActionPlacement::Toolbar,
            icon: Some("check".to_owned()),
            when: None,
            run: Arc::new(move |_input| {
                ran_clone.store(true, Ordering::SeqCst);
                Box::pin(async { Ok(()) })
            }),
        };
        let action_input = ReviewActionInput {
            session: mounted,
            screen,
            file: Some("src/app.rs".to_owned()),
            comment_id: None,
            signal: AbortSignal::new(),
        };
        assert!(action.is_available(&action_input));
        action.run(action_input).await.unwrap();
        assert!(ran.load(Ordering::SeqCst));
    }

    #[test]
    fn storage_scope_dialog_handle_and_reexports_round_trip() {
        assert!(matches!(StorageScope::default(), StorageScope::Global));

        let session_scope = StorageScope::Session {
            session: Box::new(sample_session()),
        };
        assert!(matches!(session_scope, StorageScope::Session { .. }));

        let closed_count = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&closed_count);
        let handle = OnceDialogHandle::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        assert!(handle.is_open());
        handle.close();
        handle.close();
        assert!(!handle.is_open());
        assert_eq!(closed_count.load(Ordering::SeqCst), 1);

        // Verify reused types & serde representations match host-apis.ts
        assert_eq!(
            serde_json::to_value(PanelState::Visible).unwrap(),
            json!("visible")
        );
        assert_eq!(
            serde_json::to_value(FontKind::Mono).unwrap(),
            json!("mono")
        );
        assert_eq!(
            serde_json::to_value(WorkspaceEvent::Remove).unwrap(),
            json!("remove")
        );
        assert_eq!(
            serde_json::to_value(Direction::Rtl).unwrap(),
            json!("rtl")
        );

        let session_info = SessionInfoStruct {
            id: SessionID::parse("ses_1").unwrap(),
            parent_id: None,
            fork: None,
            project_id: ProjectID::new("proj_1"),
            agent: None,
            model: None,
            cost: USD::default(),
            tokens: TokenUsageInfo::default(),
            outcome: None,
            time: SessionTime {
                created: DateTimeUtcFromMillis::from_millis(0),
                updated: DateTimeUtcFromMillis::from_millis(0),
                idle: None,
                viewed: None,
                archived: None,
            },
            title: Some("Test".to_owned()),
            share: None,
            location: LocationRef {
                directory: AbsolutePath::new("/repo"),
                workspace_id: None,
            },
            subpath: None,
            metadata: None,
            permissions: None,
            revert: None,
        };
        assert_eq!(session_info.id.as_str(), "ses_1");
    }
}
