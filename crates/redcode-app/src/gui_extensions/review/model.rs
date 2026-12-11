//! 1:1 port of `packages/gui-extensions/src/review/model.ts`.
//!
//! Headless session review model: change mode selection (`git`/`branch`/`turn`), diff & details
//! loading with bounded-context fallback and retry, scoped file views, line comment & composer
//! attachment bridging, Git repository initialization, and visit-scoped render/scroll state.

use crate::composer::schema::{CommentOrigin, LineComment as Comment};
use crate::gui_extensions::review::contract::ChangeKind;
use crate::gui_extensions::review::contributions::FileDiffInfo;
use crate::gui_extensions::review::kinds::{
    filter_renderable_diff, review_diff_directory, review_diff_kinds, review_diff_needs_load,
    review_root_directory, scope_review_files,
};
use crate::gui_extensions::sdk::AbortSignal;
use crate::gui_extensions::sdk::context::SessionRef;
use crate::gui_extensions::sdk::host_apis::{
    CommentInput, CommentRef, ComposerFile, ComposerPart, ComposerPatch, FileSearchKind,
    FileSearchOptions, HostFuture, SessionScreen, VisitToken,
};
use crate::runtime::extension::host_apis::ScrollOffset;
use crate::runtime::server::types::Project;
use crate::schema::location::Ref as LocationRef;
use crate::session_ui::pierre::selection_bridge::{LineSpan, preview_selected_lines};
use crate::util::encode::checksum;
use crate::workspaces::files::types::{
    FileSelection, SelectedLineRange as LineRange, selection_from_lines,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Boxed `Send` future used for async review RPC calls.
pub type ReviewFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Accessor returning the screen's currently routed [`ReviewMountedSession`].
pub type ReviewViewAccessor = Arc<dyn Fn() -> ReviewMountedSession + Send + Sync>;

/// Review diff source mode (`ChangeMode` in `review/model.ts`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeMode {
    #[default]
    Git,
    Branch,
    Turn,
}

impl ChangeMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Git => "git",
            Self::Branch => "branch",
            Self::Turn => "turn",
        }
    }
}

/// Active consumer demand counters driving diff and details queries (`Demand` in `review/model.ts`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Demand {
    pub tree: usize,
    pub files: usize,
    pub panel: usize,
    pub details: usize,
}

/// Persisted per-session review state (`SessionState` in `review/index.ts`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewSessionState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<ChangeMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default)]
    pub open: Vec<String>,
}

/// Summary of an active file scope (`scope()` return shape in `review/model.ts`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewScopeSummary {
    pub matched: usize,
    pub requested: usize,
}

/// Localized labels for review comment actions (`comments.actions()` in `review/model.ts`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentActions {
    pub more_label: String,
    pub edit_label: String,
    pub delete_label: String,
    pub save_label: String,
}

/// Input accepted by [`ReviewCommentsHandle::add`] (`SessionReviewLineComment`).
#[derive(Clone, Debug, PartialEq)]
pub struct ReviewLineCommentInput {
    pub file: String,
    pub selection: LineRange,
    pub comment: String,
    pub preview: Option<String>,
}

/// Input accepted by [`ReviewCommentsHandle::update`].
#[derive(Clone, Debug, PartialEq)]
pub struct ReviewLineCommentUpdate {
    pub id: String,
    pub file: String,
    pub selection: LineRange,
    pub comment: String,
    pub preview: Option<String>,
}

/// Input accepted by [`ReviewCommentsHandle::remove`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewLineCommentRemoval {
    pub id: String,
    pub file: String,
}

/// VCS branch summary read from the server's synced location data.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewVcsInfo {
    pub current_branch: Option<String>,
    pub default_branch: Option<String>,
}

/// Mode parameter passed to `server.client.vcs.diff`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewDiffMode {
    Working,
    Branch,
}

/// Toast notification emitted by [`ReviewModel::initialize_git`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewToast {
    pub variant: String,
    pub title: String,
    pub description: Option<String>,
}

/// Action taken when the side panel transitions from closed to opened on wide screens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideOpenAction {
    None,
    Refresh,
    Refetch,
}

/// Server RPC surface required by [`ReviewModel`].
pub trait ReviewServerClient: Send + Sync {
    fn session_diff(
        &self,
        session_id: &str,
        context: Option<usize>,
    ) -> ReviewFuture<Result<Vec<FileDiffInfo>, String>>;

    fn vcs_diff(
        &self,
        directory: &str,
        mode: ReviewDiffMode,
        context: Option<usize>,
    ) -> ReviewFuture<Result<Vec<FileDiffInfo>, String>>;

    fn vcs_init(
        &self,
        location: &LocationRef,
        provider: &str,
    ) -> ReviewFuture<Result<(), String>>;
}

/// Synced server data surface required by [`ReviewModel`].
pub trait ReviewServerData: Send + Sync {
    fn vcs_info(&self, directory: &str) -> Option<ReviewVcsInfo>;
    fn session_status(&self, session_id: &str) -> Option<String>;
    fn invalidate_project(&self);
    fn invalidate_session(&self, session_id: &str);
    fn invalidate_location(&self, location: &LocationRef);
    fn invalidate_vcs(&self, location: &LocationRef);
    fn sync_project(&self) -> ReviewFuture<Result<(), String>>;
    fn sync_session(&self, session_id: &str) -> ReviewFuture<Result<(), String>>;
    fn sync_location_info(&self, location: &LocationRef) -> ReviewFuture<Result<(), String>>;
    fn sync_location_vcs(&self, location: &LocationRef) -> ReviewFuture<Result<(), String>>;
}

/// Mounted session snapshot returned by `view()`.
#[derive(Clone)]
pub struct ReviewMountedSession {
    pub key: String,
    pub id: String,
    pub visit: VisitToken,
    pub directory: String,
    pub location: Option<LocationRef>,
    pub project: Option<Project>,
    pub server_id: String,
    pub server_connected: bool,
    pub client: Arc<dyn ReviewServerClient>,
    pub data: Arc<dyn ReviewServerData>,
}

impl ReviewMountedSession {
    /// Projects this mounted session onto the lightweight [`SessionRef`] used by layout APIs.
    pub fn as_session_ref(&self) -> SessionRef {
        SessionRef {
            key: self.key.clone(),
            id: self.id.clone(),
            location: self.location.clone(),
            ..SessionRef::default()
        }
    }
}

impl fmt::Debug for ReviewMountedSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReviewMountedSession")
            .field("key", &self.key)
            .field("id", &self.id)
            .field("visit", &self.visit)
            .field("directory", &self.directory)
            .field("server_id", &self.server_id)
            .field("server_connected", &self.server_connected)
            .finish_non_exhaustive()
    }
}

/// Persisted per-session review state store (`ctx.stores.session(view)`).
pub trait ReviewSessionStore: Send + Sync {
    fn value(&self) -> Option<ReviewSessionState>;
    fn update(&self, mutate: Box<dyn FnOnce(&mut ReviewSessionState) + Send>);
}

/// In-memory [`ReviewSessionStore`] supporting both loaded and unloaded desktop startup states.
#[derive(Clone)]
pub struct InMemoryReviewSessionStore {
    state: Arc<Mutex<Option<ReviewSessionState>>>,
}

impl Default for InMemoryReviewSessionStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryReviewSessionStore {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(Some(ReviewSessionState::default()))),
        }
    }

    pub fn unloaded() -> Self {
        Self {
            state: Arc::new(Mutex::new(None)),
        }
    }

    pub fn load(&self, value: ReviewSessionState) {
        *self.state.lock().unwrap() = Some(value);
    }
}

impl ReviewSessionStore for InMemoryReviewSessionStore {
    fn value(&self) -> Option<ReviewSessionState> {
        self.state.lock().unwrap().clone()
    }

    fn update(&self, mutate: Box<dyn FnOnce(&mut ReviewSessionState) + Send>) {
        let mut guard = self.state.lock().unwrap();
        let draft = guard.get_or_insert_with(ReviewSessionState::default);
        mutate(draft);
    }
}

/// Headless layout operations required by [`ReviewModel`].
pub trait ReviewLayout: Send + Sync {
    fn narrow(&self) -> bool;
    fn side_opened(&self, session: &SessionRef) -> bool;
    fn side_toggle(&self, session: &SessionRef);
    fn scroll_set(&self, session: &SessionRef, key: &str, value: ScrollOffset);
}

/// Headless scroll container abstraction replacing DOM `HTMLDivElement` measurements (Rule 6).
pub trait ReviewScrollHost: Send + Sync {
    fn diff_top(&self, diff_element_id: &str) -> Option<f64>;
    fn scroll_left(&self) -> f64;
    fn scroll_top(&self) -> f64;
    fn scroll_to(&self, top: f64);
}

/// Extension setup context surface required by [`create_review_model`].
pub trait ReviewContext: Send + Sync {
    fn id(&self) -> &str;
    fn signal(&self) -> AbortSignal;
    fn t(&self, key: &str) -> String;
    fn layout(&self) -> &dyn ReviewLayout;
    fn session_store(&self, session: &ReviewMountedSession) -> Arc<dyn ReviewSessionStore>;
    fn show_toast(&self, toast: ReviewToast);
}

/// Input accepted by [`create_review_model`].
pub struct ReviewModelInput {
    pub ctx: Arc<dyn ReviewContext>,
    pub screen: SessionScreen,
    pub view: ReviewViewAccessor,
    pub demand: Arc<Mutex<Demand>>,
}

/// Computes the stable diff element id (`session-review-diff-<checksum>`) for a file path.
pub fn review_diff_id(path: &str) -> Option<String> {
    let sum = checksum(path)?;
    Some(format!("session-review-diff-{sum}"))
}

#[derive(Clone, Debug)]
struct ActiveScope {
    key: String,
    files: Vec<String>,
    focus: bool,
}

#[derive(Default)]
struct QuerySlot {
    key: Option<Vec<String>>,
    data: Vec<FileDiffInfo>,
    is_fetched: bool,
    is_pending: bool,
    is_fetching: bool,
    updated_at: u64,
    invalidated: bool,
}

struct VisitBound<T> {
    visit: Option<VisitToken>,
    value: T,
}

impl<T: Clone> VisitBound<T> {
    fn new(value: T) -> Self {
        Self { visit: None, value }
    }

    fn get(&self, current: VisitToken, default: &T) -> T {
        if self.visit == Some(current) {
            self.value.clone()
        } else {
            default.clone()
        }
    }

    fn set(&mut self, current: VisitToken, value: T) {
        self.visit = Some(current);
        self.value = value;
    }
}

struct ReviewState {
    filter: String,
    initializing_git: HashSet<String>,
    scope: Option<ActiveScope>,
    scroll: VisitBound<Option<Arc<dyn ReviewScrollHost>>>,
    pending_file: VisitBound<Option<String>>,
    rendered: VisitBound<bool>,
    panel_rendered: bool,
    diff_query: QuerySlot,
    details_query: QuerySlot,
    bounded_cache: HashMap<Vec<String>, Vec<FileDiffInfo>>,
    last_side_open: Option<bool>,
    last_session_status: Option<String>,
}

struct ReviewInner {
    ctx: Arc<dyn ReviewContext>,
    screen: SessionScreen,
    view: ReviewViewAccessor,
    demand: Arc<Mutex<Demand>>,
    disposed: AtomicBool,
    clock: AtomicU64,
    state: Mutex<ReviewState>,
}

impl ReviewInner {
    fn alive(&self) -> bool {
        !self.disposed.load(Ordering::SeqCst) && !self.ctx.signal().is_aborted()
    }

    fn current_view(&self) -> ReviewMountedSession {
        (self.view)()
    }

    fn directory(&self) -> String {
        self.screen.file.root().to_owned()
    }

    fn stored(&self, view: &ReviewMountedSession) -> Option<ReviewSessionState> {
        self.ctx.session_store(view).value()
    }

    fn update_store(
        &self,
        view: &ReviewMountedSession,
        mutate: impl FnOnce(&mut ReviewSessionState) + Send + 'static,
    ) {
        self.ctx.session_store(view).update(Box::new(mutate));
    }

    fn vcs(&self, view: &ReviewMountedSession) -> Option<ReviewVcsInfo> {
        view.data.vcs_info(&self.directory())
    }

    fn options_for(&self, view: &ReviewMountedSession) -> Vec<ChangeMode> {
        let mut list = Vec::new();
        let has_vcs = view
            .project
            .as_ref()
            .and_then(|p| p.vcs.as_deref())
            .is_some_and(|v| !v.is_empty());

        if has_vcs {
            list.push(ChangeMode::Git);
        }

        if has_vcs
            && let Some(vcs) = self.vcs(view)
            && let (Some(current), Some(default)) = (
                vcs.current_branch.as_deref().filter(|b| !b.is_empty()),
                vcs.default_branch.as_deref().filter(|b| !b.is_empty()),
            )
            && current != default
        {
            list.push(ChangeMode::Branch);
        }

        // Turn snapshots are captured only for Git sessions.
        if view.project.as_ref().and_then(|p| p.vcs.as_deref()) == Some("git")
            && !view.id.is_empty()
        {
            list.push(ChangeMode::Turn);
        }

        list
    }

    fn mode_for(&self, view: &ReviewMountedSession) -> ChangeMode {
        let chosen = self
            .stored(view)
            .and_then(|s| s.mode)
            .unwrap_or(ChangeMode::Git);

        // Until the server and the project answer, what the session offers is unknown.
        if !view.server_connected || view.project.is_none() {
            return chosen;
        }

        let list = self.options_for(view);
        if list.contains(&chosen) {
            chosen
        } else {
            list.first().copied().unwrap_or(ChangeMode::Git)
        }
    }

    fn vcs_key_for(&self, view: &ReviewMountedSession) -> Vec<String> {
        let vcs = self.vcs(view);
        vec![
            self.ctx.id().to_owned(),
            view.server_id.clone(),
            "session-vcs".to_owned(),
            self.directory(),
            vcs.as_ref()
                .and_then(|v| v.current_branch.clone())
                .unwrap_or_default(),
            vcs.as_ref()
                .and_then(|v| v.default_branch.clone())
                .unwrap_or_default(),
        ]
    }

    fn turn_key_for(&self, view: &ReviewMountedSession) -> Vec<String> {
        vec![
            self.ctx.id().to_owned(),
            view.server_id.clone(),
            "session-turn".to_owned(),
            view.id.clone(),
        ]
    }

    fn details_key_for(&self, view: &ReviewMountedSession) -> Vec<String> {
        vec![
            self.ctx.id().to_owned(),
            view.server_id.clone(),
            "session-details".to_owned(),
            view.directory.clone(),
        ]
    }

    fn diff_query_key_for(&self, view: &ReviewMountedSession, mode: ChangeMode) -> Vec<String> {
        if mode == ChangeMode::Turn {
            self.turn_key_for(view)
        } else {
            let mut key = self.vcs_key_for(view);
            key.push(mode.as_str().to_owned());
            key
        }
    }

    fn wants_review(&self) -> bool {
        let d = *self.demand.lock().unwrap();
        d.tree + d.files + d.panel > 0
    }

    fn has_project_vcs(view: &ReviewMountedSession) -> bool {
        view.project
            .as_ref()
            .and_then(|p| p.vcs.as_deref())
            .is_some_and(|v| !v.is_empty())
    }

    fn diffs_snapshot(&self) -> Vec<FileDiffInfo> {
        let state = self.state.lock().unwrap();
        if state.diff_query.is_fetched {
            state.diff_query.data.clone()
        } else {
            Vec::new()
        }
    }

    fn renderable_snapshot(&self) -> Vec<FileDiffInfo> {
        self.diffs_snapshot()
            .into_iter()
            .filter(filter_renderable_diff)
            .collect()
    }

    fn scoped_for(&self, view: &ReviewMountedSession) -> Option<Vec<String>> {
        let current = self.state.lock().unwrap().scope.clone()?;
        if current.key != view.key {
            return None;
        }
        let files: Vec<String> = self
            .renderable_snapshot()
            .into_iter()
            .map(|d| d.file)
            .collect();
        Some(scope_review_files(&files, &current.files))
    }

    fn ready_for(&self, view: &ReviewMountedSession) -> bool {
        if let Some(ref project) = view.project
            && project.vcs.as_deref().is_none_or(str::is_empty)
        {
            return true;
        }
        if self.stored(view).is_none() {
            return false;
        }
        !self.state.lock().unwrap().diff_query.is_pending
    }

    fn open_side(&self, view: &ReviewMountedSession) {
        let session_ref = view.as_session_ref();
        if !self.ctx.layout().side_opened(&session_ref) {
            self.ctx.layout().side_toggle(&session_ref);
        }
    }

    fn open_path(&self, view: &ReviewMountedSession, path: &str) {
        let target = path.to_owned();
        self.update_store(view, move |draft| {
            if !draft.open.contains(&target) {
                draft.open.push(target);
            }
        });
    }

    fn scroll_to_file(
        &self,
        view: &ReviewMountedSession,
        host: &dyn ReviewScrollHost,
        path: &str,
    ) -> bool {
        let Some(id) = review_diff_id(path) else {
            return false;
        };
        let Some(top) = host.diff_top(&id) else {
            return false;
        };
        let session_ref = view.as_session_ref();
        self.ctx.layout().scroll_set(
            &session_ref,
            "review",
            ScrollOffset {
                x: host.scroll_left(),
                y: top,
            },
        );
        host.scroll_to(top);
        true
    }

    fn try_scroll_pending(&self) -> bool {
        let view = self.current_view();
        if !self.ready_for(&view) {
            return false;
        }

        let (pending, host) = {
            let state = self.state.lock().unwrap();
            let pending = state.pending_file.get(view.visit, &None);
            let host = state.scroll.get(view.visit, &None);
            (pending, host)
        };

        let (Some(path), Some(host)) = (pending, host) else {
            return false;
        };

        if !self.scroll_to_file(&view, host.as_ref(), &path) {
            return false;
        }

        let Some(id) = review_diff_id(&path) else {
            return false;
        };
        let Some(top) = host.diff_top(&id) else {
            return false;
        };

        if (host.scroll_top() - top).abs() > 1.0 {
            return false;
        }

        let mut state = self.state.lock().unwrap();
        if state.pending_file.get(view.visit, &None).as_deref() == Some(path.as_str()) {
            state.pending_file.set(view.visit, None);
        }
        true
    }

    fn focus_file(&self, path: &str) {
        let view = self.current_view();
        self.open_side(&view);
        self.open_path(&view, path);
        let file = path.to_owned();
        self.update_store(&view, move |draft| {
            draft.file = Some(file);
        });
        self.state
            .lock()
            .unwrap()
            .pending_file
            .set(view.visit, Some(path.to_owned()));
        let _ = self.try_scroll_pending();
    }

    fn sync_scope_focus(&self) {
        let view = self.current_view();
        if !self.ready_for(&view) {
            return;
        }
        let current = self.state.lock().unwrap().scope.clone();
        let Some(mut active_scope) = current else {
            return;
        };
        if !active_scope.focus || active_scope.key != view.key {
            return;
        }
        let Some(first_file) = self
            .scoped_for(&view)
            .and_then(|files| files.into_iter().next())
        else {
            return;
        };

        active_scope.focus = false;
        self.state.lock().unwrap().scope = Some(active_scope);
        self.focus_file(&first_file);
    }

    fn selection_preview(&self, path: &str, selection: &FileSelection) -> Option<String> {
        let content = self.screen.file.get(path)?.content?.content;
        if content.is_empty() {
            return None;
        }
        preview_selected_lines(
            &content,
            LineSpan {
                start: selection.start_line.max(0.0) as usize,
                end: selection.end_line.max(0.0) as usize,
            },
        )
    }

    async fn fetch_with_retry<F>(&self, mut fetch: F) -> Result<Vec<FileDiffInfo>, String>
    where
        F: FnMut() -> ReviewFuture<Result<Vec<FileDiffInfo>, String>>,
    {
        let mut last_err = String::new();
        // Mirrors TanStack Query `retry: 2` (1 initial attempt + up to 2 retries).
        for _ in 0..3 {
            match fetch().await {
                Ok(data) => return Ok(data),
                Err(err) => last_err = err,
            }
        }
        Err(last_err)
    }
}

/// Comment operations handle exposed by [`ReviewModel::comments`].
#[derive(Clone)]
pub struct ReviewCommentsHandle {
    inner: Arc<ReviewInner>,
}

impl ReviewCommentsHandle {
    pub fn actions(&self) -> CommentActions {
        CommentActions {
            more_label: self.inner.ctx.t("common.moreOptions"),
            edit_label: self.inner.ctx.t("common.edit"),
            delete_label: self.inner.ctx.t("common.delete"),
            save_label: self.inner.ctx.t("common.save"),
        }
    }

    pub fn add(&self, comment: ReviewLineCommentInput) {
        let selection = selection_from_lines(&comment.selection);
        let saved = self.inner.screen.comment.add(CommentInput {
            file: comment.file.clone(),
            selection: comment.selection,
            comment: comment.comment.clone(),
        });
        let preview = comment
            .preview
            .or_else(|| self.inner.selection_preview(&comment.file, &selection));

        self.inner.screen.composer.attach(ComposerPart::File(ComposerFile {
            path: comment.file,
            selection: Some(selection),
            preview,
            comment: Some(comment.comment),
            comment_id: Some(saved.id),
            comment_origin: Some(CommentOrigin::Review),
        }));
    }

    pub fn all(&self) -> Vec<Comment> {
        self.inner.screen.comment.list(None)
    }

    pub fn focus(&self) -> Option<CommentRef> {
        self.inner.screen.comment.focus().current()
    }

    pub fn mentions(&self, query: &str) -> HostFuture<Result<Vec<String>, String>> {
        self.inner.screen.file.search(
            query,
            Some(FileSearchOptions {
                kind: FileSearchKind::Any,
                limit: None,
                signal: None,
            }),
        )
    }

    pub fn remove(&self, comment: &ReviewLineCommentRemoval) {
        self.inner.screen.comment.remove(&comment.id);
        self.inner.screen.composer.detach(&comment.id);
    }

    pub fn change_focus(&self, focus: Option<CommentRef>) {
        if focus.is_none()
            && let Some(current) = self.inner.screen.comment.focus().current()
            && self
                .inner
                .diffs_snapshot()
                .iter()
                .any(|diff| diff.file == current.file)
        {
            self.inner.focus_file(&current.file);
        }
        self.inner.screen.comment.focus().set(focus);
    }

    pub fn set_focus(&self, focus: Option<CommentRef>) {
        self.inner.screen.comment.focus().set(focus);
    }

    pub fn update(&self, comment: ReviewLineCommentUpdate) {
        self.inner
            .screen
            .comment
            .update(&comment.id, &comment.comment);
        // The composer keeps a chip's preview unless the update names a new one.
        let preview = comment.preview.filter(|p| !p.is_empty());
        self.inner.screen.composer.update(
            &comment.id,
            ComposerPatch {
                comment: Some(comment.comment),
                preview,
            },
        );
    }
}

/// Routed session's review model (`ReviewModel` in `review/model.ts`).
#[derive(Clone)]
pub struct ReviewModel {
    inner: Arc<ReviewInner>,
}

impl ReviewModel {
    pub fn screen(&self) -> &SessionScreen {
        &self.inner.screen
    }

    pub fn view(&self) -> ReviewMountedSession {
        self.inner.current_view()
    }

    pub fn comments(&self) -> ReviewCommentsHandle {
        ReviewCommentsHandle {
            inner: Arc::clone(&self.inner),
        }
    }

    pub fn options(&self) -> Vec<ChangeMode> {
        let view = self.inner.current_view();
        self.inner.options_for(&view)
    }

    pub fn mode(&self) -> ChangeMode {
        let view = self.inner.current_view();
        self.inner.mode_for(&view)
    }

    pub fn set_mode(&self, value: ChangeMode) {
        let view = self.inner.current_view();
        self.inner.update_store(&view, move |draft| {
            draft.mode = Some(value);
        });
    }

    pub fn can_review(&self) -> bool {
        let view = self.inner.current_view();
        view.project.is_some() && self.inner.stored(&view).is_some()
    }

    pub fn no_git(&self) -> bool {
        let view = self.inner.current_view();
        view.project
            .as_ref()
            .is_some_and(|project| project.vcs.as_deref().is_none_or(str::is_empty))
    }

    pub fn diff_query_enabled(&self) -> bool {
        let view = self.inner.current_view();
        self.inner.stored(&view).is_some()
            && view.server_connected
            && self.inner.wants_review()
            && ReviewInner::has_project_vcs(&view)
    }

    pub fn details_query_enabled(&self) -> bool {
        let view = self.inner.current_view();
        let details_demand = self.inner.demand.lock().unwrap().details;
        details_demand > 0 && view.server_connected && ReviewInner::has_project_vcs(&view)
    }

    pub fn diff_query_key(&self) -> Vec<String> {
        let view = self.inner.current_view();
        let mode = self.inner.mode_for(&view);
        self.inner.diff_query_key_for(&view, mode)
    }

    pub fn details_query_key(&self) -> Vec<String> {
        let view = self.inner.current_view();
        self.inner.details_key_for(&view)
    }

    /// Executes the active diff query when enabled (or when `force` is `true` for side-panel refetch).
    pub async fn fetch_diffs(&self, force: bool) -> Result<Vec<FileDiffInfo>, String> {
        let view = self.inner.current_view();
        let mode = self.inner.mode_for(&view);
        if !force && !self.diff_query_enabled() {
            return Ok(self.diffs());
        }
        let key = self.inner.diff_query_key_for(&view, mode);
        let directory = self.inner.directory();

        {
            let mut state = self.inner.state.lock().unwrap();
            state.diff_query.is_fetching = true;
            if state.diff_query.key.as_ref() != Some(&key) {
                state.diff_query.is_pending = true;
            }
        }

        let result = if mode == ChangeMode::Turn {
            view.client.session_diff(&view.id, None).await
        } else {
            let vcs_mode = match mode {
                ChangeMode::Branch => ReviewDiffMode::Branch,
                ChangeMode::Git | ChangeMode::Turn => ReviewDiffMode::Working,
            };
            view.client.vcs_diff(&directory, vcs_mode, None).await
        };

        let stamp = self.inner.clock.fetch_add(1, Ordering::SeqCst) + 1;
        match result {
            Ok(data) => {
                {
                    let mut state = self.inner.state.lock().unwrap();
                    state.diff_query.key = Some(key);
                    state.diff_query.data = data.clone();
                    state.diff_query.is_fetched = true;
                    state.diff_query.is_pending = false;
                    state.diff_query.is_fetching = false;
                    state.diff_query.updated_at = stamp;
                    state.diff_query.invalidated = false;
                }
                self.inner.sync_scope_focus();
                let _ = self.inner.try_scroll_pending();
                Ok(data)
            }
            Err(err) => {
                let mut state = self.inner.state.lock().unwrap();
                state.diff_query.is_fetching = false;
                state.diff_query.is_pending = false;
                Err(err)
            }
        }
    }

    /// Executes the session details working-tree diff query when enabled.
    pub async fn fetch_details(&self) -> Vec<FileDiffInfo> {
        if !self.details_query_enabled() {
            return self.details().unwrap_or_default();
        }
        let view = self.inner.current_view();
        let key = self.inner.details_key_for(&view);

        {
            let mut state = self.inner.state.lock().unwrap();
            state.details_query.is_fetching = true;
        }

        let data = view
            .client
            .vcs_diff(&view.directory, ReviewDiffMode::Working, None)
            .await
            .unwrap_or_default();

        let stamp = self.inner.clock.fetch_add(1, Ordering::SeqCst) + 1;
        let mut state = self.inner.state.lock().unwrap();
        state.details_query.key = Some(key);
        state.details_query.data = data.clone();
        state.details_query.is_fetched = true;
        state.details_query.is_pending = false;
        state.details_query.is_fetching = false;
        state.details_query.updated_at = stamp;
        state.details_query.invalidated = false;
        data
    }

    pub fn diffs(&self) -> Vec<FileDiffInfo> {
        self.inner.diffs_snapshot()
    }

    pub fn renderable(&self) -> Vec<FileDiffInfo> {
        self.inner.renderable_snapshot()
    }

    pub fn kinds(&self) -> HashMap<String, ChangeKind> {
        review_diff_kinds(&self.renderable())
    }

    /// The renderable diffs the panel shows: the scope's files while a scope is set, otherwise all.
    pub fn shown(&self) -> Vec<FileDiffInfo> {
        let view = self.inner.current_view();
        let renderable = self.inner.renderable_snapshot();
        let Some(files) = self.inner.scoped_for(&view) else {
            return renderable;
        };
        let set: HashSet<&str> = files.iter().map(String::as_str).collect();
        renderable
            .into_iter()
            .filter(|diff| set.contains(diff.file.as_str()))
            .collect()
    }

    /// The scope the panel shows, with how many of its files have changes; `None` while unfiltered.
    pub fn scope(&self) -> Option<ReviewScopeSummary> {
        let view = self.inner.current_view();
        let current = self.inner.state.lock().unwrap().scope.clone()?;
        let files = self.inner.scoped_for(&view)?;
        Some(ReviewScopeSummary {
            matched: files.len(),
            requested: current.files.len(),
        })
    }

    pub fn show_files(&self, files: Vec<String>) {
        let view = self.inner.current_view();
        {
            let mut state = self.inner.state.lock().unwrap();
            state.scope = if files.is_empty() {
                None
            } else {
                Some(ActiveScope {
                    key: view.key.clone(),
                    files,
                    focus: true,
                })
            };
            state.filter.clear();
        }
        self.inner.open_side(&view);
        self.inner.sync_scope_focus();
    }

    pub fn clear_scope(&self) {
        self.inner.state.lock().unwrap().scope = None;
    }

    pub fn active_file(&self) -> Option<String> {
        let view = self.inner.current_view();
        let list = self.inner.diffs_snapshot();
        let selected = self.inner.stored(&view).and_then(|s| s.file);
        if let Some(ref file) = selected
            && list.iter().any(|diff| &diff.file == file)
        {
            return selected;
        }
        list.first().map(|diff| diff.file.clone())
    }

    pub fn count(&self) -> usize {
        self.diffs().len()
    }

    pub fn has_changes(&self) -> bool {
        self.count() > 0
    }

    pub fn details(&self) -> Option<Vec<FileDiffInfo>> {
        let state = self.inner.state.lock().unwrap();
        if state.details_query.is_fetched {
            Some(state.details_query.data.clone())
        } else {
            None
        }
    }

    pub fn diff_version(&self) -> u64 {
        self.inner.state.lock().unwrap().diff_query.updated_at
    }

    pub fn ready(&self) -> bool {
        let view = self.inner.current_view();
        self.inner.ready_for(&view)
    }

    pub fn focus_file(&self, path: &str) {
        self.inner.focus_file(path);
    }

    pub fn filter(&self) -> String {
        self.inner.state.lock().unwrap().filter.clone()
    }

    pub fn set_filter(&self, value: impl Into<String>) {
        self.inner.state.lock().unwrap().filter = value.into();
    }

    pub fn open(&self) -> Vec<String> {
        let view = self.inner.current_view();
        self.inner.stored(&view).map(|s| s.open).unwrap_or_default()
    }

    pub fn set_open(&self, next: Vec<String>) {
        let view = self.inner.current_view();
        self.inner.update_store(&view, move |draft| {
            let mut seen = HashSet::new();
            let mut unique = Vec::with_capacity(next.len());
            for path in next {
                if seen.insert(path.clone()) {
                    unique.push(path);
                }
            }
            if unique == draft.open {
                return;
            }
            draft.open = unique;
        });
    }

    pub fn initializing_git(&self) -> bool {
        let view = self.inner.current_view();
        self.inner
            .state
            .lock()
            .unwrap()
            .initializing_git
            .contains(&view.key)
    }

    /// Initializes Git for the routed session, syncing project/session/location/vcs caches.
    pub async fn initialize_git(&self) {
        let session = self.inner.current_view();
        {
            let state = self.inner.state.lock().unwrap();
            if state.initializing_git.contains(&session.key) {
                return;
            }
        }

        let Some(location) = session.location.clone() else {
            self.inner.ctx.show_toast(ReviewToast {
                variant: "error".to_owned(),
                title: self.inner.ctx.t("common.requestFailed"),
                description: None,
            });
            return;
        };

        if !session.server_connected {
            self.inner.ctx.show_toast(ReviewToast {
                variant: "error".to_owned(),
                title: self.inner.ctx.t("common.requestFailed"),
                description: None,
            });
            return;
        }

        self.inner
            .state
            .lock()
            .unwrap()
            .initializing_git
            .insert(session.key.clone());

        let result: Result<(), String> = async {
            session.client.vcs_init(&location, "git").await?;
            if !self.inner.alive() {
                return Ok(());
            }

            session.data.invalidate_project();
            session.data.invalidate_session(&session.id);
            session.data.invalidate_location(&location);
            session.data.invalidate_vcs(&location);
            session.data.sync_project().await?;

            if !self.inner.alive() {
                return Ok(());
            }
            session.data.sync_session(&session.id).await?;

            if !self.inner.alive() {
                return Ok(());
            }
            let (loc_res, vcs_res) = tokio::join!(
                session.data.sync_location_info(&location),
                session.data.sync_location_vcs(&location),
            );
            loc_res?;
            vcs_res?;
            Ok(())
        }
        .await;

        if let Err(error) = result
            && self.inner.alive()
            && self.inner.current_view().key == session.key
        {
            self.inner.ctx.show_toast(ReviewToast {
                variant: "error".to_owned(),
                title: self.inner.ctx.t("common.requestFailed"),
                description: Some(error),
            });
        }

        if self.inner.alive() {
            self.inner
                .state
                .lock()
                .unwrap()
                .initializing_git
                .remove(&session.key);
        }
    }

    /// Loads a bounded-context or directory-scoped diff for oversized empty patches (`loadDiff`).
    pub async fn load_diff(&self, path: &str, version: Option<u64>) -> Option<FileDiffInfo> {
        let source = self
            .inner
            .diffs_snapshot()
            .into_iter()
            .find(|diff| diff.file == path)?;

        let valid = |diff: Option<FileDiffInfo>| -> Option<FileDiffInfo> {
            let diff = diff?;
            if diff.additions != source.additions || diff.deletions != source.deletions {
                return None;
            }
            if review_diff_needs_load(&diff) {
                return None;
            }
            Some(diff)
        };

        let view = self.inner.current_view();
        let mode = self.inner.mode_for(&view);
        let version_str = version.map(|v| v.to_string()).unwrap_or_default();

        // Oversized full-file patches come back empty; bounded context usually fits.
        if mode == ChangeMode::Turn {
            let mut key = self.inner.turn_key_for(&view);
            key.push("bounded".to_owned());
            key.push(version_str);

            let cached = self.inner.state.lock().unwrap().bounded_cache.get(&key).cloned();
            let list = match cached {
                Some(entries) => Some(entries),
                None => {
                    let client = Arc::clone(&view.client);
                    let session_id = view.id.clone();
                    match self
                        .inner
                        .fetch_with_retry(|| client.session_diff(&session_id, Some(3)))
                        .await
                    {
                        Ok(entries) => {
                            self.inner
                                .state
                                .lock()
                                .unwrap()
                                .bounded_cache
                                .insert(key, entries.clone());
                            Some(entries)
                        }
                        Err(_) => None,
                    }
                }
            };

            return valid(list.and_then(|entries| entries.into_iter().find(|d| d.file == path)));
        }

        let directory = self.inner.directory();
        let root_input = view
            .project
            .as_ref()
            .map(|p| p.worktree.as_str())
            .filter(|w| !w.is_empty())
            .unwrap_or(&directory);
        let root = review_root_directory(root_input);
        let scoped = review_diff_directory(&root, path);

        let vcs_mode = match mode {
            ChangeMode::Branch => ReviewDiffMode::Branch,
            ChangeMode::Git | ChangeMode::Turn => ReviewDiffMode::Working,
        };

        let fetch_scope = |scope_dir: String, context: Option<usize>| {
            let mut key = vec![self.inner.ctx.id().to_owned()];
            key.extend(self.inner.vcs_key_for(&view));
            key.push(mode.as_str().to_owned());
            key.push("directory".to_owned());
            key.push(scope_dir.clone());
            key.push(context.map(|c| c.to_string()).unwrap_or_default());
            key.push(version_str.clone());
            let inner = Arc::clone(&self.inner);
            let client = Arc::clone(&view.client);
            let target_path = path.to_owned();
            async move {
                let cached = inner.state.lock().unwrap().bounded_cache.get(&key).cloned();
                let list = match cached {
                    Some(entries) => Some(entries),
                    None => match inner
                        .fetch_with_retry(|| client.vcs_diff(&scope_dir, vcs_mode, context))
                        .await
                    {
                        Ok(entries) => {
                            inner
                                .state
                                .lock()
                                .unwrap()
                                .bounded_cache
                                .insert(key, entries.clone());
                            Some(entries)
                        }
                        Err(_) => None,
                    },
                };
                list.and_then(|entries| entries.into_iter().find(|d| d.file == target_path))
            }
        };

        if scoped != root
            && let Some(result) = valid(fetch_scope(scoped, None).await)
        {
            return Some(result);
        }

        valid(fetch_scope(root, Some(3)).await)
    }

    pub fn defer_render(&self) -> bool {
        let view = self.inner.current_view();
        !self.inner.state.lock().unwrap().rendered.get(view.visit, &false)
    }

    pub fn panel_rendered(&self) -> bool {
        let defer = self.defer_render();
        let mut state = self.inner.state.lock().unwrap();
        if !defer {
            state.panel_rendered = true;
        }
        state.panel_rendered
    }

    /// Marks the current routing visit as rendered (headless equivalent of the post-paint frame).
    pub fn mark_rendered(&self) {
        let view = self.inner.current_view();
        let mut state = self.inner.state.lock().unwrap();
        state.rendered.set(view.visit, true);
        state.panel_rendered = true;
    }

    pub fn set_scroll(&self, host: Option<Arc<dyn ReviewScrollHost>>) {
        let view = self.inner.current_view();
        self.inner
            .state
            .lock()
            .unwrap()
            .scroll
            .set(view.visit, host);
        let _ = self.inner.try_scroll_pending();
    }

    pub fn try_scroll_pending(&self) -> bool {
        self.inner.try_scroll_pending()
    }

    /// Handles a server `filesystem.changed` event; returns `true` when queries were invalidated.
    pub fn on_filesystem_changed(&self, changed_directory: &str) -> bool {
        if changed_directory != self.inner.directory() {
            return false;
        }
        let mut state = self.inner.state.lock().unwrap();
        state.diff_query.invalidated = true;
        state.details_query.invalidated = true;
        true
    }

    /// Tracks transitions of `!layout.narrow() && layout.side.opened(view)` to refresh or refetch.
    pub fn on_side_opened_change(&self) -> SideOpenAction {
        let view = self.inner.current_view();
        let session_ref = view.as_session_ref();
        let open = !self.inner.ctx.layout().narrow()
            && self.inner.ctx.layout().side_opened(&session_ref);

        let became_open = {
            let mut state = self.inner.state.lock().unwrap();
            let prev = state.last_side_open;
            state.last_side_open = Some(open);
            open && prev == Some(false)
        };

        if !became_open {
            return SideOpenAction::None;
        }

        if self.inner.state.lock().unwrap().diff_query.is_fetching {
            return SideOpenAction::None;
        }

        if self.inner.demand.lock().unwrap().tree > 0 {
            let mut state = self.inner.state.lock().unwrap();
            state.diff_query.invalidated = true;
            state.details_query.invalidated = true;
            return SideOpenAction::Refresh;
        }

        if view.server_connected && ReviewInner::has_project_vcs(&view) {
            return SideOpenAction::Refetch;
        }

        SideOpenAction::None
    }

    /// Tracks transitions of `session.status` into `"idle"`; invalidates VCS, details, and turn queries.
    pub fn on_session_status_change(&self) -> bool {
        let view = self.inner.current_view();
        let next = view.data.session_status(&view.id);
        let mut state = self.inner.state.lock().unwrap();
        let prev = state.last_session_status.clone();
        state.last_session_status = next.clone();

        if next.as_deref() == Some("idle")
            && let Some(prev_status) = prev
            && prev_status != "idle"
        {
            state.diff_query.invalidated = true;
            state.details_query.invalidated = true;
            return true;
        }
        false
    }

    pub fn is_diff_invalidated(&self) -> bool {
        self.inner.state.lock().unwrap().diff_query.invalidated
    }

    pub fn dispose(&self) {
        self.inner.disposed.store(true, Ordering::SeqCst);
    }
}

/// Creates a new [`ReviewModel`] (`createReviewModel` in `review/model.ts`).
pub fn create_review_model(input: ReviewModelInput) -> ReviewModel {
    ReviewModel {
        inner: Arc::new(ReviewInner {
            ctx: input.ctx,
            screen: input.screen,
            view: input.view,
            demand: input.demand,
            disposed: AtomicBool::new(false),
            clock: AtomicU64::new(0),
            state: Mutex::new(ReviewState {
                filter: String::new(),
                initializing_git: HashSet::new(),
                scope: None,
                scroll: VisitBound::new(None),
                pending_file: VisitBound::new(None),
                rendered: VisitBound::new(false),
                panel_rendered: false,
                diff_query: QuerySlot {
                    is_pending: true,
                    ..QuerySlot::default()
                },
                details_query: QuerySlot::default(),
                bounded_cache: HashMap::new(),
                last_side_open: None,
                last_session_status: None,
            }),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::host_apis::{
        Comments, CommentSlot, Composer, FileScrollOffset, FileState, FileSyncOptions,
        FileTreeDirState, FileTreeExpandOptions, FileTreeSyncOptions, Files, FilesScroll,
        FilesSelection, FilesTree,
    };
    use crate::runtime::server::types::{FileContent, FileContentType, FileNode};
    use crate::schema::schema::AbsolutePath;
    use std::collections::VecDeque;
    use std::sync::atomic::AtomicUsize;

    struct MockFilesSelection;
    impl FilesSelection for MockFilesSelection {
        fn get(&self, _: &str) -> Option<Option<LineRange>> {
            None
        }
        fn set(&self, _: &str, _: Option<LineRange>) {}
    }

    struct MockFilesScroll;
    impl FilesScroll for MockFilesScroll {
        fn get(&self, _: &str) -> FileScrollOffset {
            FileScrollOffset::default()
        }
        fn set(&self, _: &str, _: FileScrollOffset) {}
    }

    struct MockFilesTree;
    impl FilesTree for MockFilesTree {
        fn list(&self, _: &str) -> Vec<FileNode> {
            Vec::new()
        }
        fn state(&self, _: &str) -> Option<FileTreeDirState> {
            None
        }
        fn sync(&self, _: &str, _: Option<FileTreeSyncOptions>) -> HostFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }
        fn expand(&self, _: &str, _: Option<FileTreeExpandOptions>) {}
        fn collapse(&self, _: &str) {}
    }

    struct MockFiles {
        root: String,
        contents: Mutex<HashMap<String, String>>,
        selection: MockFilesSelection,
        scroll: MockFilesScroll,
        tree: MockFilesTree,
    }

    impl MockFiles {
        fn new(root: &str) -> Self {
            Self {
                root: root.to_owned(),
                contents: Mutex::new(HashMap::new()),
                selection: MockFilesSelection,
                scroll: MockFilesScroll,
                tree: MockFilesTree,
            }
        }
    }

    impl Files for MockFiles {
        fn root(&self) -> &str {
            &self.root
        }
        fn ready(&self) -> bool {
            true
        }
        fn resolve(&self, path: &str) -> String {
            path.to_owned()
        }
        fn absolute(&self, path: &str) -> bool {
            path.starts_with('/')
        }
        fn get(&self, path: &str) -> Option<FileState> {
            let content = self.contents.lock().unwrap().get(path).cloned()?;
            Some(FileState {
                path: path.to_owned(),
                name: path.to_owned(),
                loaded: Some(true),
                loading: None,
                not_found: None,
                error: None,
                content: Some(FileContent {
                    kind: FileContentType::Text,
                    content,
                    diff: None,
                    patch: None,
                    encoding: None,
                    mime_type: None,
                    size: None,
                }),
            })
        }
        fn missing(&self, _: &str) -> bool {
            false
        }
        fn sync(&self, _: &str, _: Option<FileSyncOptions>) -> HostFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }
        fn exists(&self, _: &str) -> HostFuture<bool> {
            Box::pin(async { true })
        }
        fn search(
            &self,
            query: &str,
            options: Option<FileSearchOptions>,
        ) -> HostFuture<Result<Vec<String>, String>> {
            let kind = options.map(|o| o.kind);
            let q = query.to_owned();
            Box::pin(async move {
                assert_eq!(kind, Some(FileSearchKind::Any));
                Ok(vec![format!("src/{q}.ts")])
            })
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

    struct MockCommentSlot(Mutex<Option<CommentRef>>);
    impl CommentSlot for MockCommentSlot {
        fn current(&self) -> Option<CommentRef> {
            self.0.lock().unwrap().clone()
        }
        fn set(&self, value: Option<CommentRef>) {
            *self.0.lock().unwrap() = value;
        }
    }

    struct MockComments {
        items: Mutex<Vec<Comment>>,
        next_id: AtomicUsize,
        focus: MockCommentSlot,
        active: MockCommentSlot,
    }

    impl MockComments {
        fn new() -> Self {
            Self {
                items: Mutex::new(Vec::new()),
                next_id: AtomicUsize::new(1),
                focus: MockCommentSlot(Mutex::new(None)),
                active: MockCommentSlot(Mutex::new(None)),
            }
        }
    }

    impl Comments for MockComments {
        fn list(&self, file: Option<&str>) -> Vec<Comment> {
            self.items
                .lock()
                .unwrap()
                .iter()
                .filter(|c| file.is_none_or(|f| c.file == f))
                .cloned()
                .collect()
        }
        fn add(&self, input: CommentInput) -> Comment {
            let id = format!("c-{}", self.next_id.fetch_add(1, Ordering::SeqCst));
            let item = Comment {
                id,
                file: input.file,
                selection: input.selection,
                comment: input.comment,
                time: 1.0,
            };
            self.items.lock().unwrap().push(item.clone());
            item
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

    struct MockComposer {
        attached: Mutex<Vec<ComposerPart>>,
        updates: Mutex<Vec<(String, ComposerPatch)>>,
        detached: Mutex<Vec<String>>,
    }

    impl MockComposer {
        fn new() -> Self {
            Self {
                attached: Mutex::new(Vec::new()),
                updates: Mutex::new(Vec::new()),
                detached: Mutex::new(Vec::new()),
            }
        }
    }

    impl Composer for MockComposer {
        fn attach(&self, part: ComposerPart) {
            self.attached.lock().unwrap().push(part);
        }
        fn update(&self, id: &str, patch: ComposerPatch) {
            self.updates.lock().unwrap().push((id.to_owned(), patch));
        }
        fn detach(&self, id: &str) {
            self.detached.lock().unwrap().push(id.to_owned());
        }
    }

    struct MockReviewLayout {
        narrow: AtomicBool,
        side_open: AtomicBool,
        scrolls: Mutex<Vec<(String, ScrollOffset)>>,
    }

    impl MockReviewLayout {
        fn new() -> Self {
            Self {
                narrow: AtomicBool::new(false),
                side_open: AtomicBool::new(false),
                scrolls: Mutex::new(Vec::new()),
            }
        }
    }

    impl ReviewLayout for MockReviewLayout {
        fn narrow(&self) -> bool {
            self.narrow.load(Ordering::SeqCst)
        }
        fn side_opened(&self, _: &SessionRef) -> bool {
            self.side_open.load(Ordering::SeqCst)
        }
        fn side_toggle(&self, _: &SessionRef) {
            let prev = self.side_open.load(Ordering::SeqCst);
            self.side_open.store(!prev, Ordering::SeqCst);
        }
        fn scroll_set(&self, _: &SessionRef, key: &str, value: ScrollOffset) {
            self.scrolls.lock().unwrap().push((key.to_owned(), value));
        }
    }

    struct MockReviewContext {
        signal: AbortSignal,
        layout: MockReviewLayout,
        stores: Mutex<HashMap<String, Arc<InMemoryReviewSessionStore>>>,
        toasts: Mutex<Vec<ReviewToast>>,
    }

    impl MockReviewContext {
        fn new() -> Self {
            Self {
                signal: AbortSignal::new(),
                layout: MockReviewLayout::new(),
                stores: Mutex::new(HashMap::new()),
                toasts: Mutex::new(Vec::new()),
            }
        }

        fn store_for(&self, key: &str) -> Arc<InMemoryReviewSessionStore> {
            let mut guard = self.stores.lock().unwrap();
            Arc::clone(
                guard
                    .entry(key.to_owned())
                    .or_insert_with(|| Arc::new(InMemoryReviewSessionStore::new())),
            )
        }
    }

    impl ReviewContext for MockReviewContext {
        fn id(&self) -> &str {
            "review"
        }
        fn signal(&self) -> AbortSignal {
            self.signal.clone()
        }
        fn t(&self, key: &str) -> String {
            key.to_owned()
        }
        fn layout(&self) -> &dyn ReviewLayout {
            &self.layout
        }
        fn session_store(&self, session: &ReviewMountedSession) -> Arc<dyn ReviewSessionStore> {
            self.store_for(&session.key) as Arc<dyn ReviewSessionStore>
        }
        fn show_toast(&self, toast: ReviewToast) {
            self.toasts.lock().unwrap().push(toast);
        }
    }

    struct MockClient {
        vcs_replies: Mutex<VecDeque<Result<Vec<FileDiffInfo>, String>>>,
        turn_replies: Mutex<VecDeque<Result<Vec<FileDiffInfo>, String>>>,
        vcs_calls: Mutex<Vec<(String, ReviewDiffMode, Option<usize>)>>,
        turn_calls: Mutex<Vec<(String, Option<usize>)>>,
        init_result: Mutex<Result<(), String>>,
    }

    impl MockClient {
        fn new() -> Self {
            Self {
                vcs_replies: Mutex::new(VecDeque::new()),
                turn_replies: Mutex::new(VecDeque::new()),
                vcs_calls: Mutex::new(Vec::new()),
                turn_calls: Mutex::new(Vec::new()),
                init_result: Mutex::new(Ok(())),
            }
        }
    }

    impl ReviewServerClient for MockClient {
        fn session_diff(
            &self,
            session_id: &str,
            context: Option<usize>,
        ) -> ReviewFuture<Result<Vec<FileDiffInfo>, String>> {
            self.turn_calls
                .lock()
                .unwrap()
                .push((session_id.to_owned(), context));
            let reply = self
                .turn_replies
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| Ok(Vec::new()));
            Box::pin(async move { reply })
        }

        fn vcs_diff(
            &self,
            directory: &str,
            mode: ReviewDiffMode,
            context: Option<usize>,
        ) -> ReviewFuture<Result<Vec<FileDiffInfo>, String>> {
            self.vcs_calls
                .lock()
                .unwrap()
                .push((directory.to_owned(), mode, context));
            let reply = self
                .vcs_replies
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| Ok(Vec::new()));
            Box::pin(async move { reply })
        }

        fn vcs_init(
            &self,
            _location: &LocationRef,
            _provider: &str,
        ) -> ReviewFuture<Result<(), String>> {
            let reply = self.init_result.lock().unwrap().clone();
            Box::pin(async move { reply })
        }
    }

    struct MockData {
        vcs: Mutex<Option<ReviewVcsInfo>>,
        status: Mutex<Option<String>>,
        events: Mutex<Vec<String>>,
    }

    impl MockData {
        fn new(vcs: Option<ReviewVcsInfo>) -> Self {
            Self {
                vcs: Mutex::new(vcs),
                status: Mutex::new(None),
                events: Mutex::new(Vec::new()),
            }
        }
    }

    impl ReviewServerData for MockData {
        fn vcs_info(&self, _: &str) -> Option<ReviewVcsInfo> {
            self.vcs.lock().unwrap().clone()
        }
        fn session_status(&self, _: &str) -> Option<String> {
            self.status.lock().unwrap().clone()
        }
        fn invalidate_project(&self) {
            self.events.lock().unwrap().push("inv:project".to_owned());
        }
        fn invalidate_session(&self, _: &str) {
            self.events.lock().unwrap().push("inv:session".to_owned());
        }
        fn invalidate_location(&self, _: &LocationRef) {
            self.events.lock().unwrap().push("inv:location".to_owned());
        }
        fn invalidate_vcs(&self, _: &LocationRef) {
            self.events.lock().unwrap().push("inv:vcs".to_owned());
        }
        fn sync_project(&self) -> ReviewFuture<Result<(), String>> {
            self.events.lock().unwrap().push("sync:project".to_owned());
            Box::pin(async { Ok(()) })
        }
        fn sync_session(&self, _: &str) -> ReviewFuture<Result<(), String>> {
            self.events.lock().unwrap().push("sync:session".to_owned());
            Box::pin(async { Ok(()) })
        }
        fn sync_location_info(&self, _: &LocationRef) -> ReviewFuture<Result<(), String>> {
            self.events.lock().unwrap().push("sync:location".to_owned());
            Box::pin(async { Ok(()) })
        }
        fn sync_location_vcs(&self, _: &LocationRef) -> ReviewFuture<Result<(), String>> {
            self.events.lock().unwrap().push("sync:vcs".to_owned());
            Box::pin(async { Ok(()) })
        }
    }

    struct MockScrollHost {
        tops: HashMap<String, f64>,
        scroll_top: Mutex<f64>,
    }

    impl ReviewScrollHost for MockScrollHost {
        fn diff_top(&self, diff_element_id: &str) -> Option<f64> {
            self.tops.get(diff_element_id).copied()
        }
        fn scroll_left(&self) -> f64 {
            0.0
        }
        fn scroll_top(&self) -> f64 {
            *self.scroll_top.lock().unwrap()
        }
        fn scroll_to(&self, top: f64) {
            *self.scroll_top.lock().unwrap() = top;
        }
    }

    fn make_session(
        client: Arc<MockClient>,
        data: Arc<MockData>,
        vcs: Option<&str>,
    ) -> ReviewMountedSession {
        ReviewMountedSession {
            key: "srv\nses_1".to_owned(),
            id: "ses_1".to_owned(),
            visit: VisitToken::next(),
            directory: "/repo".to_owned(),
            location: Some(LocationRef {
                directory: AbsolutePath::new("/repo"),
                workspace_id: None,
            }),
            project: Some(Project {
                id: "proj_1".to_owned(),
                worktree: "/repo".to_owned(),
                vcs: vcs.map(str::to_owned),
                ..Project::default()
            }),
            server_id: "srv".to_owned(),
            server_connected: true,
            client,
            data,
        }
    }

    #[tokio::test]
    async fn mode_options_fallback_and_scoped_file_focus_behave_faithfully() {
        let client = Arc::new(MockClient::new());
        let data = Arc::new(MockData::new(Some(ReviewVcsInfo {
            current_branch: Some("feature".to_owned()),
            default_branch: Some("main".to_owned()),
        })));
        let session = Arc::new(Mutex::new(make_session(
            client.clone(),
            data.clone(),
            Some("git"),
        )));
        let session_read = Arc::clone(&session);

        let files = Arc::new(MockFiles::new("/repo"));
        let screen = SessionScreen {
            file: files,
            comment: Arc::new(MockComments::new()),
            composer: Arc::new(MockComposer::new()),
        };
        let ctx = Arc::new(MockReviewContext::new());
        let demand = Arc::new(Mutex::new(Demand {
            panel: 1,
            ..Demand::default()
        }));

        let model = create_review_model(ReviewModelInput {
            ctx: ctx.clone(),
            screen,
            view: Arc::new(move || session_read.lock().unwrap().clone()),
            demand,
        });

        assert_eq!(
            model.options(),
            vec![ChangeMode::Git, ChangeMode::Branch, ChangeMode::Turn]
        );
        model.set_mode(ChangeMode::Branch);
        assert_eq!(model.mode(), ChangeMode::Branch);

        // Switching back to default branch drops Branch from options, falling back to Git
        // while keeping stored preference so returning to a feature branch restores Branch.
        *data.vcs.lock().unwrap() = Some(ReviewVcsInfo {
            current_branch: Some("main".to_owned()),
            default_branch: Some("main".to_owned()),
        });
        assert_eq!(model.options(), vec![ChangeMode::Git, ChangeMode::Turn]);
        assert_eq!(model.mode(), ChangeMode::Git);

        *data.vcs.lock().unwrap() = Some(ReviewVcsInfo {
            current_branch: Some("feature".to_owned()),
            default_branch: Some("main".to_owned()),
        });
        assert_eq!(model.mode(), ChangeMode::Branch);

        // Fetch diffs and scope to a subset of files -> focuses first matching file & opens side.
        client.vcs_replies.lock().unwrap().push_back(Ok(vec![
            FileDiffInfo {
                file: "src/a.ts".to_owned(),
                patch: "@@ -1 +1 @@\n+a".to_owned(),
                additions: 1,
                deletions: 0,
                status: "added".to_owned(),
            },
            FileDiffInfo {
                file: "src/b.ts".to_owned(),
                patch: "@@ -1 +1 @@\n-b".to_owned(),
                additions: 0,
                deletions: 1,
                status: "deleted".to_owned(),
            },
        ]));

        model.show_files(vec!["/repo/src/b.ts".to_owned(), "missing.ts".to_owned()]);
        assert!(ctx.layout.side_open.load(Ordering::SeqCst));
        model.fetch_diffs(false).await.unwrap();

        assert!(model.ready());
        assert_eq!(model.count(), 2);
        assert!(model.has_changes());
        assert_eq!(
            model.scope(),
            Some(ReviewScopeSummary {
                matched: 1,
                requested: 2
            })
        );
        assert_eq!(model.shown().len(), 1);
        assert_eq!(model.shown()[0].file, "src/b.ts");
        assert_eq!(model.active_file().as_deref(), Some("src/b.ts"));
        assert_eq!(model.open(), vec!["src/b.ts"]);
        assert_eq!(model.kinds().get("src/a.ts"), Some(&ChangeKind::Add));
        assert_eq!(model.kinds().get("src"), Some(&ChangeKind::Mix));

        model.clear_scope();
        assert_eq!(model.scope(), None);
        assert_eq!(model.shown().len(), 2);
    }

    #[tokio::test]
    async fn load_diff_tries_scoped_directory_then_bounded_root_and_caches_results() {
        let client = Arc::new(MockClient::new());
        let data = Arc::new(MockData::new(None));
        let session = make_session(client.clone(), data, Some("git"));
        let ctx = Arc::new(MockReviewContext::new());
        let screen = SessionScreen {
            file: Arc::new(MockFiles::new("/repo")),
            comment: Arc::new(MockComments::new()),
            composer: Arc::new(MockComposer::new()),
        };
        let model = create_review_model(ReviewModelInput {
            ctx,
            screen,
            view: Arc::new(move || session.clone()),
            demand: Arc::new(Mutex::new(Demand {
                panel: 1,
                ..Demand::default()
            })),
        });

        // Initial diff has additions > 0 but empty patch (oversized).
        client.vcs_replies.lock().unwrap().push_back(Ok(vec![FileDiffInfo {
            file: "src/lib/big.ts".to_owned(),
            patch: String::new(),
            additions: 5,
            deletions: 2,
            status: "modified".to_owned(),
        }]));
        model.fetch_diffs(false).await.unwrap();

        // Scoped directory request returns stale/empty patch -> falls back to root with context=3.
        client.vcs_replies.lock().unwrap().push_back(Ok(vec![FileDiffInfo {
            file: "src/lib/big.ts".to_owned(),
            patch: String::new(),
            additions: 5,
            deletions: 2,
            status: "modified".to_owned(),
        }]));
        client.vcs_replies.lock().unwrap().push_back(Ok(vec![FileDiffInfo {
            file: "src/lib/big.ts".to_owned(),
            patch: "@@ -1,2 +1,5 @@\n+loaded".to_owned(),
            additions: 5,
            deletions: 2,
            status: "modified".to_owned(),
        }]));

        let loaded = model
            .load_diff("src/lib/big.ts", Some(1))
            .await
            .expect("bounded fallback succeeds");
        assert!(loaded.patch.contains("+loaded"));

        let calls = client.vcs_calls.lock().unwrap().clone();
        assert_eq!(calls.len(), 3);
        assert_eq!(calls[1], ("/repo/src/lib".to_owned(), ReviewDiffMode::Working, None));
        assert_eq!(calls[2], ("/repo".to_owned(), ReviewDiffMode::Working, Some(3)));

        // Second call for same version hits bounded cache without issuing another RPC.
        let cached = model.load_diff("src/lib/big.ts", Some(1)).await.unwrap();
        assert_eq!(cached, loaded);
        assert_eq!(client.vcs_calls.lock().unwrap().len(), 3);

        // Turn mode fetches session_diff and loads bounded context=3 for oversized turn patches.
        model.set_mode(ChangeMode::Turn);
        client
            .turn_replies
            .lock()
            .unwrap()
            .push_back(Ok(vec![FileDiffInfo {
                file: "src/turn.ts".to_owned(),
                patch: String::new(),
                additions: 2,
                deletions: 1,
                status: "modified".to_owned(),
            }]));
        model.fetch_diffs(false).await.unwrap();
        client
            .turn_replies
            .lock()
            .unwrap()
            .push_back(Ok(vec![FileDiffInfo {
                file: "src/turn.ts".to_owned(),
                patch: "@@ -1,1 +1,2 @@\n+turn".to_owned(),
                additions: 2,
                deletions: 1,
                status: "modified".to_owned(),
            }]));
        let turn_loaded = model.load_diff("src/turn.ts", Some(2)).await.unwrap();
        assert!(turn_loaded.patch.contains("+turn"));
        assert_eq!(
            *client.turn_calls.lock().unwrap(),
            vec![("ses_1".to_owned(), None), ("ses_1".to_owned(), Some(3))]
        );
    }

    #[tokio::test]
    async fn comments_bridge_preview_composer_and_focus_and_initialize_git_syncs() {
        let client = Arc::new(MockClient::new());
        let data = Arc::new(MockData::new(None));
        let session = make_session(client.clone(), data.clone(), None);
        let ctx = Arc::new(MockReviewContext::new());

        let files = Arc::new(MockFiles::new("/repo"));
        files
            .contents
            .lock()
            .unwrap()
            .insert("src/a.ts".to_owned(), "line 1\nline 2\nline 3".to_owned());
        let comments = Arc::new(MockComments::new());
        let composer = Arc::new(MockComposer::new());

        let screen = SessionScreen {
            file: files,
            comment: comments.clone(),
            composer: composer.clone(),
        };

        let model = create_review_model(ReviewModelInput {
            ctx: ctx.clone(),
            screen,
            view: Arc::new(move || session.clone()),
            demand: Arc::new(Mutex::new(Demand::default())),
        });

        // No VCS -> noGit is true and ready() is true immediately.
        assert!(model.no_git());
        assert!(model.ready());

        // Add comment attaches file with auto-generated preview from file content.
        model.comments().add(ReviewLineCommentInput {
            file: "src/a.ts".to_owned(),
            selection: LineRange {
                start: 3.0,
                end: 2.0,
                side: None,
                end_side: None,
            },
            comment: "Check this".to_owned(),
            preview: None,
        });
        assert_eq!(model.comments().all().len(), 1);
        let comment_id = model.comments().all()[0].id.clone();

        let attached = composer.attached.lock().unwrap().clone();
        assert_eq!(attached.len(), 1);
        let ComposerPart::File(ref file_part) = attached[0] else {
            panic!("expected file attachment");
        };
        assert_eq!(file_part.comment_origin, Some(CommentOrigin::Review));
        assert_eq!(file_part.comment_id.as_deref(), Some(comment_id.as_str()));
        assert_eq!(file_part.preview.as_deref(), Some("line 2\nline 3"));
        assert_eq!(file_part.selection.unwrap().start_line, 2.0);
        assert_eq!(file_part.selection.unwrap().end_line, 3.0);

        // Update without preview keeps preview omitted in patch.
        model.comments().update(ReviewLineCommentUpdate {
            id: comment_id.clone(),
            file: "src/a.ts".to_owned(),
            selection: LineRange {
                start: 2.0,
                end: 3.0,
                side: None,
                end_side: None,
            },
            comment: "Updated".to_owned(),
            preview: None,
        });
        assert_eq!(
            composer.updates.lock().unwrap()[0],
            (
                comment_id.clone(),
                ComposerPatch {
                    comment: Some("Updated".to_owned()),
                    preview: None
                }
            )
        );

        // Remove detaches from composer and removes comment.
        model.comments().remove(&ReviewLineCommentRemoval {
            id: comment_id.clone(),
            file: "src/a.ts".to_owned(),
        });
        assert!(model.comments().all().is_empty());
        assert_eq!(*composer.detached.lock().unwrap(), vec![comment_id]);

        // Mentions searches with kind: Any.
        let mentions = model.comments().mentions("foo").await.unwrap();
        assert_eq!(mentions, vec!["src/foo.ts"]);

        // Initialize git runs invalidations and syncs in order.
        model.initialize_git().await;
        assert!(!model.initializing_git());
        assert!(ctx.toasts.lock().unwrap().is_empty());
        assert_eq!(
            *data.events.lock().unwrap(),
            vec![
                "inv:project",
                "inv:session",
                "inv:location",
                "inv:vcs",
                "sync:project",
                "sync:session",
                "sync:location",
                "sync:vcs",
            ]
        );

        // Scroll host scrolls to focused diff element and stores review scroll offset.
        let mut tops = HashMap::new();
        tops.insert(review_diff_id("src/a.ts").unwrap(), 128.0);
        let host = Arc::new(MockScrollHost {
            tops,
            scroll_top: Mutex::new(0.0),
        });
        model.set_scroll(Some(host.clone()));
        model.focus_file("src/a.ts");
        assert_eq!(*host.scroll_top.lock().unwrap(), 128.0);
        assert_eq!(
            ctx.layout.scrolls.lock().unwrap()[0],
            ("review".to_owned(), ScrollOffset { x: 0.0, y: 128.0 })
        );

        // Defer render latches panel_rendered once rendered.
        assert!(model.defer_render());
        assert!(!model.panel_rendered());
        model.mark_rendered();
        assert!(!model.defer_render());
        assert!(model.panel_rendered());

        // Session status busy -> idle invalidates diffs.
        *data.status.lock().unwrap() = Some("running".to_owned());
        assert!(!model.on_session_status_change());
        *data.status.lock().unwrap() = Some("idle".to_owned());
        assert!(model.on_session_status_change());
        assert!(model.is_diff_invalidated());
    }
}
