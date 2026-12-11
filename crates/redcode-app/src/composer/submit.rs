//! 1:1 port of `packages/app/src/composer/submit.ts`.

use crate::composer::client_slash_command::parse_slash_command;
use crate::composer::comment_note::{PromptComment, PromptFileComment};
use crate::composer::history::entry::PromptHistoryComment;
use crate::composer::prompt_parts::{append_prompt, clone_prompt, is_attachment, prompt_length};
use crate::composer::queue_command::{QUEUE_SLASH, strip_queue_command};
use crate::composer::request::{
    BuildPromptRequestInput, InlineImageInput, MentionSpan, PromptRequest, PromptRequestAgent,
    PromptRequestSkill, build_prompt_request, comment_mentions, note_comment,
};
use crate::composer::schema::{
    ComposerMode, ContentPart, ContextEntry, ContextItem, FileContextItem, ImageAttachmentPart,
    NoteContextItem, Prompt, RetryState, TextPart, context_item_key, default_prompt,
};
use crate::runtime::persistence::drafts::{BlobReference, blob_data_url, resolve_blob_url};
use crate::schema::connection;
use crate::schema::prompt::{Base64, FileAttachment, FileSource};
use crate::schema::schema::DateTimeUtcFromMillis;
use crate::schema::session_message;
use crate::util::path::{get_directory, get_filename};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::oneshot;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComposerDelivery {
    #[default]
    Steer,
    Queue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionRunStatus {
    Idle,
    Running,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SubmitErrorKind {
    Shell,
    Command,
    Prompt,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ComposerSubmitOptions {
    pub alternate: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InterruptOptions {
    pub take_back: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposerModelKey {
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(rename = "modelID")]
    pub model_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<connection::Ref>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposerSelection {
    pub agent: String,
    pub model: ComposerModelKey,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectedModelInfo {
    pub id: String,
    pub provider_id: String,
    pub connection: Option<connection::Ref>,
}

pub type CancelCommitFn = Box<dyn FnOnce() + Send>;
pub type TrackSessionCommitFn =
    Arc<dyn Fn(&str, &ComposerSelection) -> CancelCommitFn + Send + Sync>;

#[derive(Clone)]
pub struct ComposerControlsSnapshot {
    pub agent_current: Option<String>,
    pub model_current: Option<SelectedModelInfo>,
    pub variant_current: Option<String>,
    pub model_loading: bool,
    pub track_session_commit: Option<TrackSessionCommitFn>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposerCommandInfo {
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionRequestFile {
    pub uri: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mention: Option<MentionSpan>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwitchAgentRequest {
    #[serde(rename = "sessionID")]
    pub session_id: String,
    pub agent: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwitchModelTarget {
    pub id: String,
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<connection::Ref>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwitchModelRequest {
    #[serde(rename = "sessionID")]
    pub session_id: String,
    pub model: SwitchModelTarget,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellRequest {
    #[serde(rename = "sessionID")]
    pub session_id: String,
    pub id: session_message::ID,
    pub command: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommandRequest {
    #[serde(rename = "sessionID")]
    pub session_id: String,
    pub name: String,
    pub text: String,
    pub files: Vec<SessionRequestFile>,
    pub agents: Vec<PromptRequestAgent>,
    pub skills: Vec<PromptRequestSkill>,
    pub metadata: Value,
    pub delivery: ComposerDelivery,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevertCommitRequest {
    #[serde(rename = "sessionID")]
    pub session_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileListRequest {
    pub path: Option<String>,
    pub directory: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileListEntry {
    pub path: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PromptAdmission {
    pub id: session_message::ID,
    #[serde(rename = "sessionID")]
    pub session_id: String,
    pub delivery: ComposerDelivery,
    pub text: String,
    pub files: Vec<SessionRequestFile>,
    pub agents: Vec<PromptRequestAgent>,
    pub skills: Vec<PromptRequestSkill>,
    pub metadata: Value,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionCurrentModel {
    pub id: String,
    pub provider_id: String,
    pub variant: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionCurrentRevert {
    pub message_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionCurrentState {
    pub agent: Option<String>,
    pub model: Option<SessionCurrentModel>,
    pub revert: Option<SessionCurrentRevert>,
}

pub type HandoffUserFn = Arc<dyn Fn(session_message::User) + Send + Sync>;
pub type HandoffIdFn = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Clone)]
pub struct ComposerSessionHandoff {
    pub set: HandoffUserFn,
    /// Shows a prompt while the Location catalog is still loading; no server request is in flight yet.
    pub hold: Option<HandoffUserFn>,
    pub settle: HandoffIdFn,
    pub clear: HandoffIdFn,
}

pub type SwitchAgentFn =
    Arc<dyn Fn(SwitchAgentRequest) -> BoxFuture<Result<(), String>> + Send + Sync>;
pub type SwitchModelFn =
    Arc<dyn Fn(SwitchModelRequest) -> BoxFuture<Result<(), String>> + Send + Sync>;
pub type ShellFn = Arc<dyn Fn(ShellRequest) -> BoxFuture<Result<(), String>> + Send + Sync>;
pub type CommandFn = Arc<dyn Fn(CommandRequest) -> BoxFuture<Result<(), String>> + Send + Sync>;
pub type RevertCommitFn =
    Arc<dyn Fn(RevertCommitRequest) -> BoxFuture<Result<(), String>> + Send + Sync>;
pub type FileListFn =
    Arc<dyn Fn(FileListRequest) -> BoxFuture<Result<Vec<FileListEntry>, String>> + Send + Sync>;
pub type PromptSendFn =
    Arc<dyn Fn(PromptAdmission) -> BoxFuture<Result<(), String>> + Send + Sync>;
pub type SetStatusFn = Arc<dyn Fn(&str, SessionRunStatus) + Send + Sync>;
pub type CurrentSessionFn = Arc<dyn Fn() -> Option<SessionCurrentState> + Send + Sync>;
pub type AdmittedFn = Arc<dyn Fn(&str) -> bool + Send + Sync>;

#[derive(Clone)]
pub struct ComposerSession {
    pub id: String,
    pub directory: String,
    pub handoff: Option<ComposerSessionHandoff>,
    pub switch_agent: SwitchAgentFn,
    pub switch_model: SwitchModelFn,
    pub shell: ShellFn,
    pub command: CommandFn,
    pub revert_commit: RevertCommitFn,
    pub file_list: FileListFn,
    pub prompt: PromptSendFn,
    pub set_status: SetStatusFn,
    pub current: CurrentSessionFn,
    pub admitted: AdmittedFn,
}

/// Mutable in-memory composer state target mirroring `ComposerStateTarget`.
struct ComposerStateTargetData {
    prompt: Prompt,
    cursor: Option<usize>,
    mode: ComposerMode,
    retry: Option<RetryState>,
    context: Vec<ContextEntry>,
    prompt_version: u64,
}

#[derive(Clone)]
pub struct ComposerStateTarget {
    inner: Arc<Mutex<ComposerStateTargetData>>,
    submitting: Arc<AtomicBool>,
}

pub struct SubmittingGuard {
    flag: Arc<AtomicBool>,
}

impl Drop for SubmittingGuard {
    fn drop(&mut self) {
        self.flag.store(false, Ordering::SeqCst);
    }
}

impl ComposerStateTarget {
    pub fn new(initial_prompt: Option<&str>) -> Self {
        let (prompt, cursor) = match initial_prompt {
            None => (default_prompt(), None),
            Some(text) => {
                let len = text.encode_utf16().count();
                (
                    vec![ContentPart::Text(TextPart {
                        content: text.to_owned(),
                        start: 0.0,
                        end: len as f64,
                    })],
                    Some(len),
                )
            }
        };
        Self {
            inner: Arc::new(Mutex::new(ComposerStateTargetData {
                prompt,
                cursor,
                mode: ComposerMode::Normal,
                retry: None,
                context: Vec::new(),
                prompt_version: 0,
            })),
            submitting: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }

    pub fn is_submitting(&self) -> bool {
        self.submitting.load(Ordering::SeqCst)
    }

    pub fn try_begin_submit(&self) -> Option<SubmittingGuard> {
        self.submitting
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()
            .map(|_| SubmittingGuard {
                flag: Arc::clone(&self.submitting),
            })
    }

    pub fn current(&self) -> Prompt {
        self.inner.lock().unwrap().prompt.clone()
    }

    pub fn cursor(&self) -> Option<usize> {
        self.inner.lock().unwrap().cursor
    }

    fn prompt_version(&self) -> u64 {
        self.inner.lock().unwrap().prompt_version
    }

    pub fn set(&self, prompt: Prompt, cursor: Option<usize>) {
        let mut guard = self.inner.lock().unwrap();
        guard.prompt = clone_prompt(&prompt);
        guard.retry = None;
        if let Some(pos) = cursor {
            guard.cursor = Some(pos);
        }
        guard.prompt_version += 1;
    }

    pub fn reset(&self) {
        let mut guard = self.inner.lock().unwrap();
        guard.prompt = default_prompt();
        guard.cursor = Some(0);
        guard.retry = None;
        guard.prompt_version += 1;
    }

    pub fn mode_current(&self) -> ComposerMode {
        self.inner.lock().unwrap().mode
    }

    pub fn mode_set(&self, mode: ComposerMode) {
        let mut guard = self.inner.lock().unwrap();
        if guard.mode == mode && guard.retry.is_none() {
            return;
        }
        guard.mode = mode;
        guard.retry = None;
    }

    pub fn retry_current(&self) -> Option<RetryState> {
        self.inner.lock().unwrap().retry.clone()
    }

    pub fn retry_set(&self, retry: Option<RetryState>) {
        self.inner.lock().unwrap().retry = retry;
    }

    pub fn context_items(&self) -> Vec<ContextEntry> {
        self.inner.lock().unwrap().context.clone()
    }

    pub fn context_set_items(&self, items: Vec<ContextEntry>) {
        let mut guard = self.inner.lock().unwrap();
        guard.context = items;
        guard.retry = None;
    }

    pub fn context_add(&self, item: ContextItem) {
        let key = context_item_key(&item);
        let mut guard = self.inner.lock().unwrap();
        if guard.context.iter().any(|x| context_entry_key(x) == key) {
            return;
        }
        let entry = match item {
            ContextItem::File(file) => ContextEntry::File { item: file, key },
            ContextItem::Note(note) => ContextEntry::Note { item: note, key },
        };
        guard.context.push(entry);
        guard.retry = None;
    }

    pub fn context_remove(&self, key: &str) {
        let mut guard = self.inner.lock().unwrap();
        guard.context.retain(|item| context_entry_key(item) != key);
        guard.retry = None;
    }

    pub fn context_replace_comments(&self, items: Vec<ContextItem>) {
        let mut guard = self.inner.lock().unwrap();
        guard
            .context
            .retain(|item| !context_entry_has_comment(item));
        for item in items {
            let key = context_item_key(&item);
            let entry = match item {
                ContextItem::File(file) => ContextEntry::File { item: file, key },
                ContextItem::Note(note) => ContextEntry::Note { item: note, key },
            };
            guard.context.push(entry);
        }
        guard.retry = None;
    }
}

pub fn create_memory_composer_state(initial_prompt: Option<&str>) -> ComposerStateTarget {
    ComposerStateTarget::new(initial_prompt)
}

struct ComposerSubmissionState {
    initial: ComposerStateTarget,
    target: ComposerStateTarget,
    prompt: Prompt,
    context: Vec<ContextEntry>,
    cleared_version: Option<u64>,
    following: Option<Prompt>,
    preserve_draft: bool,
}

#[derive(Clone)]
pub struct ComposerSubmissionHandle {
    inner: Arc<Mutex<ComposerSubmissionState>>,
}

pub struct RestoredSubmission {
    pub target: ComposerStateTarget,
    pub prompt: Prompt,
    pub context: Vec<ContextEntry>,
    pub appended_following: bool,
}

pub fn create_composer_submission(
    target: ComposerStateTarget,
    prompt: Prompt,
    context: Vec<ContextEntry>,
) -> ComposerSubmissionHandle {
    ComposerSubmissionHandle {
        inner: Arc::new(Mutex::new(ComposerSubmissionState {
            initial: target.clone(),
            target,
            prompt,
            context,
            cleared_version: None,
            following: None,
            preserve_draft: false,
        })),
    }
}

impl ComposerSubmissionHandle {
    pub fn prompt(&self) -> Prompt {
        self.inner.lock().unwrap().prompt.clone()
    }

    pub fn context(&self) -> Vec<ContextEntry> {
        self.inner.lock().unwrap().context.clone()
    }

    pub fn target(&self) -> ComposerStateTarget {
        self.inner.lock().unwrap().target.clone()
    }

    pub fn clear(&self) {
        let mut inner = self.inner.lock().unwrap();
        if !inner.initial.ptr_eq(&inner.target) {
            inner.initial.reset();
            let current = inner.target.current();
            if inner.preserve_draft
                && current
                    .iter()
                    .any(|part| is_attachment(part) || part_content(part).is_some_and(|c| !c.is_empty()))
            {
                inner.following = Some(clone_prompt(&current));
            }
        }
        if inner.following.is_none() {
            inner.target.reset();
        }
        inner.cleared_version = Some(inner.target.prompt_version());
    }

    pub fn retarget(&self, next: ComposerStateTarget, preserve_draft: bool) {
        let mut inner = self.inner.lock().unwrap();
        for entry in &inner.context {
            next.context_add(context_entry_to_item(entry));
        }
        inner.target = next;
        inner.preserve_draft = preserve_draft;
    }

    pub fn current(&self, value: &ComposerStateTarget) -> bool {
        self.inner.lock().unwrap().target.ptr_eq(value)
    }

    pub fn restore(&self) -> Option<RestoredSubmission> {
        let inner = self.inner.lock().unwrap();
        if let Some(cleared) = inner.cleared_version
            && inner.target.prompt_version() != cleared
        {
            return None;
        }
        let (prompt, appended_following) = match &inner.following {
            Some(following) => (append_prompt(&inner.prompt, following), true),
            None => (inner.prompt.clone(), false),
        };
        Some(RestoredSubmission {
            target: inner.target.clone(),
            prompt,
            context: inner.context.clone(),
            appended_following,
        })
    }
}

pub struct StartedSession {
    pub session: ComposerSession,
    pub cleanup_ready: Option<BoxFuture<()>>,
    pub complete: Option<BoxFuture<()>>,
}

pub type ControlsAccessor = Arc<dyn Fn() -> ComposerControlsSnapshot + Send + Sync>;
pub type BoolAccessor = Arc<dyn Fn() -> bool + Send + Sync>;
pub type VoidCallback = Arc<dyn Fn() + Send + Sync>;
pub type SessionAccessor = Arc<dyn Fn() -> ComposerSession + Send + Sync>;
pub type InterruptFn = Arc<dyn Fn(InterruptOptions) -> BoxFuture<()> + Send + Sync>;
pub type StartSessionFn = Arc<
    dyn Fn(
            ComposerSelection,
            ComposerSubmissionHandle,
            session_message::User,
        ) -> BoxFuture<Option<StartedSession>>
        + Send
        + Sync,
>;

#[derive(Clone)]
pub struct ActiveComposerAdapter {
    pub state: ComposerStateTarget,
    pub controls: ControlsAccessor,
    pub working: BoolAccessor,
    pub session: SessionAccessor,
    pub interrupt: InterruptFn,
    pub submitted: VoidCallback,
}

#[derive(Clone)]
pub struct NewSessionComposerAdapter {
    pub state: ComposerStateTarget,
    pub controls: ControlsAccessor,
    pub working: BoolAccessor,
    pub submitted: VoidCallback,
    pub start: StartSessionFn,
}

#[derive(Clone)]
pub enum ComposerAdapter {
    ActiveSession(ActiveComposerAdapter),
    NewSession(NewSessionComposerAdapter),
}

impl ComposerAdapter {
    pub fn state(&self) -> &ComposerStateTarget {
        match self {
            Self::ActiveSession(a) => &a.state,
            Self::NewSession(n) => &n.state,
        }
    }

    pub fn controls(&self) -> ComposerControlsSnapshot {
        match self {
            Self::ActiveSession(a) => (a.controls)(),
            Self::NewSession(n) => (n.controls)(),
        }
    }

    pub fn working(&self) -> bool {
        match self {
            Self::ActiveSession(a) => (a.working)(),
            Self::NewSession(n) => (n.working)(),
        }
    }

    pub fn submitted(&self) {
        match self {
            Self::ActiveSession(a) => (a.submitted)(),
            Self::NewSession(n) => (n.submitted)(),
        }
    }

    pub fn is_active(&self) -> bool {
        matches!(self, Self::ActiveSession(_))
    }
}

pub type ModeAccessor = Arc<dyn Fn() -> ComposerMode + Send + Sync>;
pub type CommandsAccessor = Arc<dyn Fn() -> Option<Vec<ComposerCommandInfo>> + Send + Sync>;
pub type AddHistoryFn = Arc<dyn Fn(&Prompt, ComposerMode) + Send + Sync>;
pub type RemoveHistoryFn =
    Arc<dyn Fn(&Prompt, ComposerMode, &[PromptHistoryComment]) + Send + Sync>;
pub type SetModeFn = Arc<dyn Fn(ComposerMode) + Send + Sync>;
pub type DeliveryFn = Arc<dyn Fn(bool) -> ComposerDelivery + Send + Sync>;
pub type ClientCommandRunner = Box<dyn FnOnce() -> BoxFuture<Result<(), String>> + Send>;
pub type ClientCommandFn = Arc<dyn Fn(&str) -> Option<ClientCommandRunner> + Send + Sync>;
pub type NotifyFailedFn = Arc<dyn Fn(SubmitErrorKind, String) + Send + Sync>;
pub type CaptureCommentsFn = Arc<dyn Fn() -> Vec<PromptHistoryComment> + Send + Sync>;
pub type RestoreCommentsFn = Arc<dyn Fn(&[PromptHistoryComment]) + Send + Sync>;
pub type FocusEditorAtFn = Arc<dyn Fn(usize) + Send + Sync>;

#[derive(Clone)]
pub struct ComposerSubmitNotify {
    pub missing_selection: VoidCallback,
    pub unqueueable: VoidCallback,
    pub failed: NotifyFailedFn,
}

#[derive(Clone)]
pub struct ComposerSubmitComments {
    pub capture: CaptureCommentsFn,
    pub clear: VoidCallback,
    pub restore: RestoreCommentsFn,
}

#[derive(Clone)]
pub struct ComposerSubmitInput {
    pub adapter: ComposerAdapter,
    pub mode: ModeAccessor,
    pub commands: CommandsAccessor,
    pub queue_scroll: VoidCallback,
    pub add_to_history: AddHistoryFn,
    pub remove_from_history: RemoveHistoryFn,
    pub reset_history: VoidCallback,
    pub set_mode: SetModeFn,
    pub close_popover: VoidCallback,
    pub delivery: Option<DeliveryFn>,
    pub client_command: Option<ClientCommandFn>,
    pub notify: ComposerSubmitNotify,
    pub comments: ComposerSubmitComments,
    pub is_narrow_viewport: BoolAccessor,
    pub blur_editor: VoidCallback,
    pub focus_editor_at: FocusEditorAtFn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CatalogHoldOutcome {
    Loaded,
    Cancelled,
}

struct CatalogHold {
    id: u64,
    signature: String,
    resolve: Option<oneshot::Sender<CatalogHoldOutcome>>,
}

struct ComposerSubmitInner {
    input: ComposerSubmitInput,
    held: Mutex<Option<CatalogHold>>,
    next_hold_id: Mutex<u64>,
}

#[derive(Clone)]
pub struct ComposerSubmitController {
    inner: Arc<ComposerSubmitInner>,
}

pub fn create_composer_submit(input: ComposerSubmitInput) -> ComposerSubmitController {
    ComposerSubmitController {
        inner: Arc::new(ComposerSubmitInner {
            input,
            held: Mutex::new(None),
            next_hold_id: Mutex::new(1),
        }),
    }
}

struct ComposerSubmission {
    id: session_message::ID,
    mode: ComposerMode,
    prompt: Prompt,
    context: Vec<ContextEntry>,
    text: String,
    images: Vec<ImageAttachmentPart>,
    selection: ComposerSelection,
    delivery: ComposerDelivery,
}

struct MatchedCommand {
    command: String,
    arguments: String,
}

impl ComposerSubmitController {
    /// Re-evaluates a pending catalog hold after model loading state or draft contents change.
    pub fn check_hold(&self) {
        let loading = self.inner.input.adapter.controls().model_loading;
        let signature = submission_signature(&self.inner.input);
        self.check_hold_with(loading, &signature);
    }

    fn check_hold_with(&self, loading: bool, signature: &str) {
        let mut held = self.inner.held.lock().unwrap();
        let Some(current) = held.as_mut() else {
            return;
        };
        if current.signature != signature {
            if let Some(tx) = current.resolve.take() {
                let _ = tx.send(CatalogHoldOutcome::Cancelled);
            }
            return;
        }
        if !loading
            && let Some(tx) = current.resolve.take()
        {
            let _ = tx.send(CatalogHoldOutcome::Loaded);
        }
    }

    async fn wait_for_catalog(
        &self,
        message_id: &session_message::ID,
        signature: String,
        session: Option<&ComposerSession>,
        message: Option<session_message::User>,
    ) -> CatalogHoldOutcome {
        let (tx, rx) = oneshot::channel();
        let hold_id = {
            let mut next = self.inner.next_hold_id.lock().unwrap();
            let id = *next;
            *next += 1;
            id
        };
        {
            let mut held = self.inner.held.lock().unwrap();
            *held = Some(CatalogHold {
                id: hold_id,
                signature,
                resolve: Some(tx),
            });
        }
        if let (Some(sess), Some(msg)) = (session, message)
            && let Some(handoff) = sess.handoff.as_ref()
            && let Some(hold) = handoff.hold.as_ref()
        {
            hold(msg);
        }
        self.check_hold();

        let outcome = rx.await.unwrap_or(CatalogHoldOutcome::Cancelled);
        {
            let mut held = self.inner.held.lock().unwrap();
            if held.as_ref().is_some_and(|h| h.id == hold_id) {
                *held = None;
            }
        }
        if outcome == CatalogHoldOutcome::Cancelled
            && let Some(sess) = session
            && let Some(handoff) = sess.handoff.as_ref()
        {
            (handoff.clear)(message_id.as_str());
        }
        outcome
    }

    pub async fn submit(&self, options: ComposerSubmitOptions) {
        let input = &self.inner.input;

        if self.inner.held.lock().unwrap().is_some() {
            return;
        }

        let prompt = clone_prompt(&input.adapter.state().current());
        let text = submission_text(&prompt);
        let client_command = if (input.mode)() == ComposerMode::Normal {
            input.client_command.as_ref().and_then(|f| f(&text))
        } else {
            None
        };

        if let Some(run_client_command) = client_command {
            let Some(_guard) = input.adapter.state().try_begin_submit() else {
                return;
            };

            // Client commands such as /btw answer with the session's model, so apply the composer's
            // selection first, following the same steer rule as server commands.
            let selection = current_selection(input);
            let delivery = input
                .delivery
                .as_ref()
                .map(|f| f(false))
                .unwrap_or(ComposerDelivery::Steer);

            let result: Result<(), String> = async {
                if let (ComposerAdapter::ActiveSession(active), Some(sel)) =
                    (&input.adapter, selection)
                    && delivery == ComposerDelivery::Steer
                {
                    let sess = (active.session)();
                    let track = (active.controls)().track_session_commit;
                    apply_selection(&sess, &sel, track.as_ref(), None).await?;
                }
                clear_client_command(input, &prompt);
                run_client_command().await
            }
            .await;

            if let Err(error) = result {
                (input.notify.failed)(SubmitErrorKind::Command, error);
            }
            return;
        }

        let cloned_context = input.adapter.state().context_items();
        let submission =
            create_composer_submission(input.adapter.state().clone(), prompt, cloned_context);

        // `/queue <text>` queues from any keyboard. A server command named `queue` keeps precedence.
        let has_queue_command = (input.commands)()
            .as_deref()
            .is_some_and(|cmds| cmds.iter().any(|item| item.name == QUEUE_SLASH));
        let queued = if (input.mode)() == ComposerMode::Normal && !has_queue_command {
            strip_queue_command(&submission.prompt())
        } else {
            None
        };

        let signature = submission_signature(input);
        let read = if let Some(queued_prompt) = queued.as_ref() {
            self.read_after_catalog(
                queued_prompt.clone(),
                submission.context(),
                submission_text(queued_prompt),
                false,
                signature,
            )
            .await
        } else {
            self.read_after_catalog(
                submission.prompt(),
                submission.context(),
                text,
                options.alternate,
                signature,
            )
            .await
        };

        let Some(read) = read else {
            // An empty `/queue` sends nothing, and must not stop the running turn either.
            if queued.is_none()
                && input.adapter.working()
                && let ComposerAdapter::ActiveSession(active) = &input.adapter
            {
                let interrupt = active.interrupt.clone();
                tokio::spawn(async move {
                    interrupt(InterruptOptions { take_back: false }).await;
                });
            }
            return;
        };

        // Like the TUI, a shell command runs now or not at all; it cannot wait in the queue.
        if read.mode == ComposerMode::Shell && read.delivery == ComposerDelivery::Queue {
            (input.notify.unqueueable)();
            return;
        }

        if input.adapter.state().is_submitting() {
            return;
        }

        // Images restored from a draft or history carry ids only; the optimistic message shows their URLs.
        let mut resolved_images = Vec::with_capacity(read.images.len());
        for mut image in read.images {
            if let Some(url) = resolve_blob_url(&image.blob.id, Some(&image.blob.url)).await {
                image.blob.url = url;
            }
            resolved_images.push(image);
        }

        let value = ComposerSubmission {
            delivery: if queued.is_some() && input.adapter.working() {
                ComposerDelivery::Queue
            } else {
                read.delivery
            },
            images: resolved_images,
            ..read
        };

        let Some(_guard) = input.adapter.state().try_begin_submit() else {
            return;
        };
        let comments = (input.comments.capture)();
        // Capture command intent before starting a session in a worktree whose catalog has not loaded.
        let command = if value.mode == ComposerMode::Normal {
            find_command((input.commands)().as_deref(), &value.text)
        } else {
            None
        };

        let started = match &input.adapter {
            ComposerAdapter::ActiveSession(active) => StartedSession {
                session: (active.session)(),
                cleanup_ready: None,
                complete: None,
            },
            ComposerAdapter::NewSession(fresh) => {
                let Some(started) = (fresh.start)(
                    value.selection.clone(),
                    submission.clone(),
                    handoff_message(&value.id, &value.prompt, &value.context, &value.images, Some(&value.selection)),
                )
                .await
                else {
                    return;
                };
                started
            }
        };

        let session = started.session;
        (input.add_to_history)(&value.prompt, value.mode);
        (input.reset_history)();

        if value.mode == ComposerMode::Normal && command.is_none() {
            if let Some(handoff) = session.handoff.as_ref() {
                (handoff.set)(handoff_message(
                    &value.id,
                    &value.prompt,
                    &value.context,
                    &value.images,
                    Some(&value.selection),
                ));
            }
            let optimistic_busy = !input.adapter.working();
            let is_new_session = !input.adapter.is_active();

            if optimistic_busy && is_new_session {
                (session.set_status)(&session.id, SessionRunStatus::Running);
            }

            let track = input.adapter.controls().track_session_commit;
            let value = Arc::new(value);

            let send_session = session.clone();
            let send_value = Arc::clone(&value);
            let sending = tokio::spawn(async move {
                let on_admit_session = send_session.clone();
                let res = send_prompt(&send_session, &send_value, track.as_ref(), move || {
                    if optimistic_busy && !is_new_session {
                        (on_admit_session.set_status)(
                            &on_admit_session.id,
                            SessionRunStatus::Running,
                        );
                    }
                })
                .await;
                if res.is_ok()
                    && let Some(handoff) = send_session.handoff.as_ref()
                {
                    (handoff.settle)(send_value.id.as_str());
                }
                res
            });

            if let Some(cleanup_ready) = started.cleanup_ready {
                cleanup_ready.await;
            }
            if let Some(complete) = started.complete {
                complete.await;
            }
            input.adapter.submitted();

            // Like the TUI, sent context goes with the prompt rather than riding along on the next one.
            let target = submission.target();
            for item in submission.context() {
                target.context_remove(context_entry_key(&item));
            }
            (input.comments.clear)();
            clear_submission(input, &submission);

            let input_clone = input.clone();
            let session_clone = session.clone();
            let submission_clone = submission.clone();
            let value_clone = Arc::clone(&value);
            tokio::spawn(async move {
                match sending.await {
                    Ok(Ok(())) => {}
                    Ok(Err(error)) => {
                        fail_submission(FailSubmission {
                            input: &input_clone,
                            session: &session_clone,
                            kind: SubmitErrorKind::Prompt,
                            error,
                            submission: &submission_clone,
                            value: &value_clone,
                            comments: &comments,
                            message_id: Some(value_clone.id.as_str()),
                            rollback: if optimistic_busy {
                                Some(Box::new({
                                    let s = session_clone.clone();
                                    move || (s.set_status)(&s.id, SessionRunStatus::Idle)
                                }))
                            } else {
                                None
                            },
                        });
                    }
                    Err(join_err) => {
                        fail_submission(FailSubmission {
                            input: &input_clone,
                            session: &session_clone,
                            kind: SubmitErrorKind::Prompt,
                            error: join_err.to_string(),
                            submission: &submission_clone,
                            value: &value_clone,
                            comments: &comments,
                            message_id: Some(value_clone.id.as_str()),
                            rollback: if optimistic_busy {
                                Some(Box::new({
                                    let s = session_clone.clone();
                                    move || (s.set_status)(&s.id, SessionRunStatus::Idle)
                                }))
                            } else {
                                None
                            },
                        });
                    }
                }
            });
            return;
        }

        if let Some(cleanup_ready) = started.cleanup_ready {
            cleanup_ready.await;
        }
        if let Some(complete) = started.complete {
            complete.await;
        }
        input.adapter.submitted();

        if value.mode == ComposerMode::Shell {
            clear_submission(input, &submission);
            let input_clone = input.clone();
            let session_clone = session.clone();
            let submission_clone = submission.clone();
            tokio::spawn(async move {
                if let Err(error) = send_shell(&session_clone, &value).await {
                    fail_submission(FailSubmission {
                        input: &input_clone,
                        session: &session_clone,
                        kind: SubmitErrorKind::Shell,
                        error,
                        submission: &submission_clone,
                        value: &value,
                        comments: &comments,
                        message_id: None,
                        rollback: None,
                    });
                }
            });
            return;
        }

        if let Some(cmd) = command {
            clear_submission(input, &submission);
            let track = input.adapter.controls().track_session_commit;
            let input_clone = input.clone();
            let session_clone = session.clone();
            let submission_clone = submission.clone();
            tokio::spawn(async move {
                if let Err(error) =
                    send_command(&session_clone, &value, &cmd, track.as_ref()).await
                {
                    fail_submission(FailSubmission {
                        input: &input_clone,
                        session: &session_clone,
                        kind: SubmitErrorKind::Command,
                        error,
                        submission: &submission_clone,
                        value: &value,
                        comments: &comments,
                        message_id: Some(value.id.as_str()),
                        rollback: None,
                    });
                }
            });
        }
    }

    pub async fn stop(&self) {
        let cancelled = {
            let mut held = self.inner.held.lock().unwrap();
            if let Some(current) = held.as_mut() {
                if let Some(tx) = current.resolve.take() {
                    let _ = tx.send(CatalogHoldOutcome::Cancelled);
                }
                true
            } else {
                false
            }
        };
        if cancelled {
            return;
        }
        if let ComposerAdapter::ActiveSession(active) = &self.inner.input.adapter {
            (active.interrupt)(InterruptOptions { take_back: true }).await;
        }
    }

    async fn read_after_catalog(
        &self,
        prompt: Prompt,
        context: Vec<ContextEntry>,
        text: String,
        alternate: bool,
        signature: String,
    ) -> Option<ComposerSubmission> {
        let input = &self.inner.input;
        let selection = current_selection(input);

        if selection.is_some() || !input.adapter.controls().model_loading {
            return read_submission(input, prompt, context, text, alternate, None);
        }

        if !has_submission((input.mode)(), &prompt, &context, &text) {
            return None;
        }

        let message_id = session_message::ID::create();
        let delivery = input
            .delivery
            .as_ref()
            .map(|f| f(alternate))
            .unwrap_or(ComposerDelivery::Steer);

        let session = if let ComposerAdapter::ActiveSession(active) = &input.adapter
            && (input.mode)() == ComposerMode::Normal
            && delivery == ComposerDelivery::Steer
            && parse_slash_command(&text).is_none()
        {
            Some((active.session)())
        } else {
            None
        };

        let images: Vec<ImageAttachmentPart> = prompt
            .iter()
            .filter_map(|part| match part {
                ContentPart::Image(img) => Some(img.clone()),
                _ => None,
            })
            .collect();

        let message = session
            .as_ref()
            .map(|_| handoff_message(&message_id, &prompt, &context, &images, None));

        let outcome = self
            .wait_for_catalog(&message_id, signature, session.as_ref(), message)
            .await;

        if outcome == CatalogHoldOutcome::Cancelled {
            return None;
        }

        let read = read_submission(
            input,
            prompt,
            context,
            text,
            alternate,
            Some(message_id.clone()),
        );

        // The optimistic row is replaced by `handoff.set` when the send starts. If loading
        // finished without a usable selection, remove it instead of leaving an unsent row.
        if read.is_none()
            && let Some(sess) = session.as_ref()
            && let Some(handoff) = sess.handoff.as_ref()
        {
            (handoff.clear)(message_id.as_str());
        }

        read
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn part_content(part: &ContentPart) -> Option<&str> {
    match part {
        ContentPart::Text(p) => Some(&p.content),
        ContentPart::File(p) => Some(&p.content),
        ContentPart::Agent(p) => Some(&p.content),
        ContentPart::Skill(p) => Some(&p.content),
        ContentPart::Image(_) | ContentPart::Path(_) => None,
    }
}

fn context_entry_key(entry: &ContextEntry) -> &str {
    match entry {
        ContextEntry::File { key, .. } | ContextEntry::Note { key, .. } => key,
    }
}

fn context_entry_has_comment(entry: &ContextEntry) -> bool {
    match entry {
        ContextEntry::File { item, .. } => item
            .comment
            .as_deref()
            .is_some_and(|c| !c.trim().is_empty()),
        ContextEntry::Note { item, .. } => !item.comment.trim().is_empty(),
    }
}

fn context_entry_to_item(entry: &ContextEntry) -> ContextItem {
    match entry {
        ContextEntry::File { item, .. } => ContextItem::File(item.clone()),
        ContextEntry::Note { item, .. } => ContextItem::Note(item.clone()),
    }
}

fn has_submission(
    mode: ComposerMode,
    prompt: &Prompt,
    context: &[ContextEntry],
    text: &str,
) -> bool {
    if mode == ComposerMode::Shell && text.trim().is_empty() {
        return false;
    }
    !text.trim().is_empty()
        || prompt.iter().any(is_attachment)
        || context.iter().any(context_entry_has_comment)
}

fn submission_signature(input: &ComposerSubmitInput) -> String {
    serde_json::to_string(&json!({
        "mode": (input.mode)(),
        "prompt": input.adapter.state().current(),
        "context": input.adapter.state().context_items(),
    }))
    .unwrap_or_default()
}

fn clear_client_command(input: &ComposerSubmitInput, prompt: &Prompt) {
    let mut next = Vec::with_capacity(1 + prompt.len());
    next.push(ContentPart::Text(TextPart {
        content: String::new(),
        start: 0.0,
        end: 0.0,
    }));
    for part in prompt {
        if is_attachment(part) {
            next.push(part.clone());
        }
    }
    input.adapter.state().set(next, Some(0));
    input.adapter.state().mode_set(ComposerMode::Normal);
    (input.set_mode)(ComposerMode::Normal);
    (input.close_popover)();
}

fn selection_model_value(selection: &ComposerSelection) -> Value {
    let mut map = Map::new();
    map.insert(
        "providerID".to_owned(),
        Value::String(selection.model.provider_id.clone()),
    );
    map.insert(
        "modelID".to_owned(),
        Value::String(selection.model.model_id.clone()),
    );
    if let Some(conn) = selection.model.connection.as_ref()
        && let Ok(val) = serde_json::to_value(conn)
    {
        map.insert("connection".to_owned(), val);
    }
    if let Some(variant) = selection.variant.as_ref() {
        map.insert("variant".to_owned(), Value::String(variant.clone()));
    }
    Value::Object(map)
}

fn submission_text(prompt: &Prompt) -> String {
    prompt.iter().filter_map(part_content).collect()
}

fn handoff_message(
    id: &session_message::ID,
    prompt: &Prompt,
    context: &[ContextEntry],
    images: &[ImageAttachmentPart],
    selection: Option<&ComposerSelection>,
) -> session_message::User {
    let text = submission_text(prompt);

    let files: Vec<FileAttachment> = images
        .iter()
        .map(|image| FileAttachment {
            data: Base64::parse("").unwrap(),
            mime: image.mime.clone(),
            source: FileSource::Uri {
                uri: image.blob.url.clone(),
            },
            name: Some(
                image
                    .source_path
                    .clone()
                    .unwrap_or_else(|| image.filename.clone()),
            ),
            description: None,
            mention: None,
        })
        .collect();

    let attachments: Vec<Value> = prompt
        .iter()
        .filter_map(|part| match part {
            ContentPart::Path(p) => Some(json!({
                "name": p.filename,
                "mime": p.mime,
                "path": p.path,
            })),
            _ => None,
        })
        .collect();

    let comments: Vec<PromptComment> = context
        .iter()
        .filter_map(|entry| match entry {
            ContextEntry::Note { item, .. } => {
                let comment = item.comment.trim();
                if comment.is_empty() {
                    None
                } else {
                    Some(PromptComment::Note(note_comment(item, comment)))
                }
            }
            ContextEntry::File { item, .. } => {
                let comment = item.comment.as_deref()?.trim();
                if comment.is_empty() {
                    return None;
                }
                Some(PromptComment::File(PromptFileComment {
                    kind: None,
                    path: item.path.clone(),
                    selection: item.selection,
                    comment: comment.to_owned(),
                    preview: item.preview.clone(),
                    origin: item.comment_origin,
                }))
            }
        })
        .collect();

    let mut metadata = Map::new();
    metadata.insert("displayText".to_owned(), Value::String(text.clone()));
    metadata.insert("attachments".to_owned(), Value::Array(attachments));
    metadata.insert(
        "comments".to_owned(),
        serde_json::to_value(&comments).unwrap_or_else(|_| Value::Array(Vec::new())),
    );
    if let Some(sel) = selection {
        metadata.insert("agent".to_owned(), Value::String(sel.agent.clone()));
        metadata.insert("model".to_owned(), selection_model_value(sel));
    }

    session_message::User {
        id: id.clone(),
        metadata: Some(metadata),
        time: session_message::CreatedTime {
            created: DateTimeUtcFromMillis::from_millis(now_ms()),
        },
        text,
        files: Some(files),
        agents: None,
        skills: None,
    }
}

fn read_submission(
    input: &ComposerSubmitInput,
    prompt: Prompt,
    context: Vec<ContextEntry>,
    text: String,
    alternate: bool,
    id: Option<session_message::ID>,
) -> Option<ComposerSubmission> {
    let mode = (input.mode)();
    if mode == ComposerMode::Shell && text.trim().is_empty() {
        return None;
    }

    let images: Vec<ImageAttachmentPart> = prompt
        .iter()
        .filter_map(|part| match part {
            ContentPart::Image(img) => Some(img.clone()),
            _ => None,
        })
        .collect();

    // Like the TUI's blank Enter, file chips alone send nothing; they wait for text.
    let comments = context
        .iter()
        .filter(|item| context_entry_has_comment(item))
        .count();

    if text.trim().is_empty() && !prompt.iter().any(is_attachment) && comments == 0 {
        return None;
    }

    let Some(selection) = current_selection(input) else {
        (input.notify.missing_selection)();
        return None;
    };

    let retry = input.adapter.state().retry_current();
    let retry_id = retry.and_then(|r| {
        if r.agent == selection.agent
            && r.provider_id == selection.model.provider_id
            && r.model_id == selection.model.model_id
            && r.variant.as_deref().unwrap_or("default")
                == selection.variant.as_deref().unwrap_or("default")
        {
            Some(r.id)
        } else {
            None
        }
    });

    let delivery = input
        .delivery
        .as_ref()
        .map(|f| f(alternate))
        .unwrap_or(ComposerDelivery::Steer);

    Some(ComposerSubmission {
        id: retry_id
            .or(id)
            .unwrap_or_else(session_message::ID::create),
        mode,
        prompt,
        context,
        text,
        images,
        selection,
        delivery,
    })
}

fn current_selection(input: &ComposerSubmitInput) -> Option<ComposerSelection> {
    let controls = input.adapter.controls();
    let model = controls.model_current?;
    let agent = controls.agent_current.filter(|a| !a.is_empty())?;
    Some(ComposerSelection {
        agent,
        model: ComposerModelKey {
            model_id: model.id,
            provider_id: model.provider_id,
            connection: model.connection,
        },
        variant: controls.variant_current,
    })
}

fn clear_submission(input: &ComposerSubmitInput, submission: &ComposerSubmissionHandle) {
    submission.clear();
    submission.target().mode_set(ComposerMode::Normal);
    (input.set_mode)(ComposerMode::Normal);
    (input.close_popover)();

    if (input.is_narrow_viewport)() {
        (input.blur_editor)();
    }
}

fn restore_submission(
    input: &ComposerSubmitInput,
    submission: &ComposerSubmissionHandle,
    value: &ComposerSubmission,
    comments: &[PromptHistoryComment],
) -> bool {
    let Some(restored) = submission.restore() else {
        return false;
    };

    // The prompt is back in the composer; its history entry would only keep attachments referenced.
    (input.remove_from_history)(&value.prompt, value.mode, comments);
    restored.target.set(
        restored.prompt.clone(),
        Some(prompt_length(&restored.prompt)),
    );
    restored.target.mode_set(value.mode);

    let comment_items: Vec<ContextItem> = restored
        .context
        .iter()
        .filter(|item| context_entry_has_comment(item))
        .map(|item| match item {
            ContextEntry::Note { item, .. } => ContextItem::Note(NoteContextItem {
                origin: item.origin.clone(),
                label: item.label.clone(),
                icon: item.icon.clone(),
                subject: item.subject.clone(),
                href: item.href.clone(),
                live: item.live.clone(),
                comment: item.comment.clone(),
                comment_id: item.comment_id.clone(),
            }),
            ContextEntry::File { item, .. } => ContextItem::File(FileContextItem {
                path: item.path.clone(),
                selection: item.selection,
                comment: item.comment.clone(),
                comment_id: item.comment_id.clone(),
                comment_origin: item.comment_origin,
                preview: item.preview.clone(),
                name: None,
                description: None,
            }),
        })
        .collect();
    restored.target.context_replace_comments(comment_items);

    for item in &restored.context {
        if let ContextEntry::File { item, .. } = item
            && item
                .comment
                .as_deref()
                .is_none_or(|c| c.trim().is_empty())
        {
            restored
                .target
                .context_add(ContextItem::File(FileContextItem {
                    path: item.path.clone(),
                    selection: item.selection,
                    comment: None,
                    comment_id: None,
                    comment_origin: None,
                    preview: None,
                    name: item.name.clone(),
                    description: item.description.clone(),
                }));
        }
    }

    // A recovered follow-up changes the payload, so it must use a new admission ID.
    if value.mode == ComposerMode::Normal && !restored.appended_following {
        restored.target.retry_set(Some(RetryState {
            id: value.id.clone(),
            agent: value.selection.agent.clone(),
            provider_id: value.selection.model.provider_id.clone(),
            model_id: value.selection.model.model_id.clone(),
            variant: value.selection.variant.clone(),
        }));
    }

    if !submission.current(input.adapter.state()) {
        return true;
    }

    (input.comments.restore)(comments);
    (input.set_mode)(value.mode);
    (input.close_popover)();
    (input.focus_editor_at)(prompt_length(&value.prompt));
    (input.queue_scroll)();

    true
}

async fn send_shell(session: &ComposerSession, value: &ComposerSubmission) -> Result<(), String> {
    (session.shell)(ShellRequest {
        session_id: session.id.clone(),
        id: value.id.clone(),
        command: value.text.clone(),
    })
    .await
}

fn find_command(commands: Option<&[ComposerCommandInfo]>, text: &str) -> Option<MatchedCommand> {
    let parsed = parse_slash_command(text)?;
    let list = commands?;
    if !list.iter().any(|item| item.name == parsed.name) {
        return None;
    }
    Some(MatchedCommand {
        command: parsed.name,
        arguments: parsed.input,
    })
}

async fn send_command(
    session: &ComposerSession,
    value: &ComposerSubmission,
    command: &MatchedCommand,
    track: Option<&TrackSessionCommitFn>,
) -> Result<(), String> {
    let request = build_submission_request(session, value).await?;

    // Like queued prompts, queued commands must not apply the composer's selection to active work.
    if value.delivery == ComposerDelivery::Steer {
        apply_selection(session, &value.selection, track, None).await?;
    }

    (session.command)(CommandRequest {
        session_id: session.id.clone(),
        name: command.command.clone(),
        text: command.arguments.clone(),
        files: request
            .files
            .into_iter()
            .map(|file| SessionRequestFile {
                uri: file.uri,
                name: file.name,
                description: file.description,
                mention: file.mention,
            })
            .collect(),
        agents: request.agents,
        skills: request.skills,
        metadata: json!({ "source": "app" }),
        delivery: value.delivery,
    })
    .await
}

async fn apply_selection(
    session: &ComposerSession,
    selection: &ComposerSelection,
    track: Option<&TrackSessionCommitFn>,
    before_model: Option<BoxFuture<Result<(), String>>>,
) -> Result<(), String> {
    let cancel = track.map(|f| f(&session.id, selection));

    let result: Result<(), String> = async {
        let current = (session.current)();
        if current.as_ref().and_then(|c| c.agent.as_deref()) != Some(selection.agent.as_str()) {
            (session.switch_agent)(SwitchAgentRequest {
                session_id: session.id.clone(),
                agent: selection.agent.clone(),
            })
            .await?;
        }

        if let Some(before) = before_model {
            before.await?;
        }

        // The server deduplicates unchanged selections; cached SSE state may still be behind an earlier switch.
        (session.switch_model)(SwitchModelRequest {
            session_id: session.id.clone(),
            model: SwitchModelTarget {
                id: selection.model.model_id.clone(),
                provider_id: selection.model.provider_id.clone(),
                variant: selection.variant.clone(),
                connection: selection.model.connection.clone(),
            },
        })
        .await
    }
    .await;

    if let Err(err) = result {
        if let Some(cancel_fn) = cancel {
            cancel_fn();
        }
        return Err(err);
    }

    Ok(())
}

async fn send_prompt(
    session: &ComposerSession,
    value: &ComposerSubmission,
    track: Option<&TrackSessionCommitFn>,
    on_admit: impl FnOnce(),
) -> Result<(), String> {
    let request = build_submission_request(session, value).await?;

    // Switching agent or model reconfigures the session immediately, and with it
    // the remainder of a running turn. A steer targets that turn, so its
    // selection applies now; a queued follow-up must not reconfigure the turn it
    // waits behind, so it runs with the session selection at delivery time (the
    // intended selection stays recorded in its metadata).
    // Like the TUI, a staged revert settles after the agent switch and before the model switch and admission.
    let settle_session = session.clone();
    let settle = move || -> BoxFuture<Result<(), String>> {
        let sess = settle_session.clone();
        Box::pin(async move {
            if (sess.current)().and_then(|c| c.revert).is_some() {
                (sess.revert_commit)(RevertCommitRequest {
                    session_id: sess.id.clone(),
                })
                .await?;
            }
            Ok(())
        })
    };

    if value.delivery == ComposerDelivery::Steer {
        apply_selection(session, &value.selection, track, Some(settle())).await?;
    } else {
        settle().await?;
    }

    let admission = PromptAdmission {
        id: value.id.clone(),
        session_id: session.id.clone(),
        delivery: value.delivery,
        text: request.text,
        files: request
            .files
            .into_iter()
            .map(|file| SessionRequestFile {
                uri: file.uri,
                name: file.name,
                description: file.description,
                mention: file.mention,
            })
            .collect(),
        agents: request.agents,
        skills: request.skills,
        metadata: json!({
            "source": "app",
            "displayText": request.display_text,
            "comments": request.comments,
            "attachments": request.attachments,
            "agent": value.selection.agent,
            "model": selection_model_value(&value.selection),
        }),
    };

    let first = (session.prompt)(admission.clone());
    on_admit();
    if first.await.is_err() {
        (session.prompt)(admission).await?;
    }
    Ok(())
}

async fn build_submission_request(
    session: &ComposerSession,
    value: &ComposerSubmission,
) -> Result<PromptRequest, String> {
    let mut images = Vec::with_capacity(value.images.len());
    for attachment in &value.images {
        let blob_ref = BlobReference {
            id: attachment.blob.id.clone(),
            url: attachment.blob.url.clone(),
        };
        let data_url = blob_data_url(&blob_ref, &attachment.mime).await?;
        images.push(InlineImageInput {
            id: attachment.id.clone(),
            filename: attachment.filename.clone(),
            source_path: attachment.source_path.clone(),
            mime: attachment.mime.clone(),
            data_url,
        });
    }

    let context_items: Vec<ContextItem> = value.context.iter().map(context_entry_to_item).collect();
    let mentions = comment_mentions(&context_items);
    let existing = if mentions.is_empty() {
        None
    } else {
        Some(existing_mentions(session, &mentions).await)
    };

    Ok(build_prompt_request(BuildPromptRequestInput {
        prompt: &value.prompt,
        context: &value.context,
        images: &images,
        text: &value.text,
        session_directory: &session.directory,
        existing_mentions: existing.as_ref(),
    }))
}

// A comment's `@word` can be prose (for example, `@here`). Check directory entries without transferring file data.
async fn existing_mentions(session: &ComposerSession, mentions: &[String]) -> HashSet<String> {
    let mut existing = HashSet::new();
    let unique: HashSet<&str> = mentions.iter().map(String::as_str).collect();
    for path in unique {
        let target = path.trim_end_matches(['\\', '/']);
        let parent = if target.contains(['\\', '/']) {
            Some(get_directory(Some(target)))
        } else {
            None
        };
        let target_name = get_filename(Some(target));
        let request = FileListRequest {
            path: parent,
            directory: session.directory.clone(),
        };
        if let Ok(entries) = (session.file_list)(request).await
            && entries
                .iter()
                .any(|entry| get_filename(Some(&entry.path)) == target_name)
        {
            existing.insert(path.to_owned());
        }
    }
    existing
}

struct FailSubmission<'a> {
    input: &'a ComposerSubmitInput,
    session: &'a ComposerSession,
    kind: SubmitErrorKind,
    error: String,
    submission: &'a ComposerSubmissionHandle,
    value: &'a ComposerSubmission,
    comments: &'a [PromptHistoryComment],
    message_id: Option<&'a str>,
    rollback: Option<Box<dyn FnOnce()>>,
}

fn fail_submission(ctx: FailSubmission<'_>) {
    if let Some(msg_id) = ctx.message_id
        && (ctx.session.admitted)(msg_id)
    {
        return;
    }
    if let Some(msg_id) = ctx.message_id
        && let Some(handoff) = ctx.session.handoff.as_ref()
    {
        (handoff.clear)(msg_id);
    }
    if let Some(rollback) = ctx.rollback {
        rollback();
    }
    restore_submission(ctx.input, ctx.submission, ctx.value, ctx.comments);
    (ctx.input.notify.failed)(ctx.kind, ctx.error);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::schema::{
        AgentPart, FileAttachmentPart, ImageBlob, SkillPart,
    };
    use crate::schema::skill;
    use crate::workspaces::files::types::FileSelection;
    use tokio::sync::Notify;

    fn selected_model() -> SelectedModelInfo {
        SelectedModelInfo {
            id: "model-1".to_owned(),
            provider_id: "provider-1".to_owned(),
            connection: None,
        }
    }

    fn default_controls() -> ComposerControlsSnapshot {
        ComposerControlsSnapshot {
            agent_current: Some("build".to_owned()),
            model_current: Some(selected_model()),
            variant_current: Some("balanced".to_owned()),
            model_loading: false,
            track_session_commit: None,
        }
    }

    fn noop_notify() -> ComposerSubmitNotify {
        ComposerSubmitNotify {
            missing_selection: Arc::new(|| {}),
            unqueueable: Arc::new(|| {}),
            failed: Arc::new(|_, _| {}),
        }
    }

    fn active_adapter(
        state: ComposerStateTarget,
        target: ComposerSession,
        ctl: ControlsAccessor,
    ) -> ComposerAdapter {
        ComposerAdapter::ActiveSession(ActiveComposerAdapter {
            state,
            controls: ctl,
            working: Arc::new(|| false),
            session: Arc::new(move || target.clone()),
            interrupt: Arc::new(|_| Box::pin(async {})),
            submitted: Arc::new(|| {}),
        })
    }

    fn fresh_adapter(state: ComposerStateTarget, start: StartSessionFn) -> ComposerAdapter {
        ComposerAdapter::NewSession(NewSessionComposerAdapter {
            state,
            controls: Arc::new(default_controls),
            working: Arc::new(|| false),
            submitted: Arc::new(|| {}),
            start,
        })
    }

    fn prompt_summary(prompt: &Prompt) -> String {
        prompt
            .iter()
            .map(|part| match part {
                ContentPart::Text(p) => p.content.as_str(),
                ContentPart::File(p) => p.content.as_str(),
                ContentPart::Agent(p) => p.content.as_str(),
                ContentPart::Skill(p) => p.content.as_str(),
                ContentPart::Image(_) => "image",
                ContentPart::Path(_) => "path",
            })
            .collect()
    }

    struct SubmitHarness {
        mode: ComposerMode,
        commands: CommandsAccessor,
        notify: ComposerSubmitNotify,
        history: Arc<Mutex<Vec<String>>>,
        client_command: Option<ClientCommandFn>,
    }

    impl Default for SubmitHarness {
        fn default() -> Self {
            Self {
                mode: ComposerMode::Normal,
                commands: Arc::new(|| Some(Vec::new())),
                notify: noop_notify(),
                history: Arc::new(Mutex::new(Vec::new())),
                client_command: None,
            }
        }
    }

    fn submit_input(adapter: ComposerAdapter, harness: SubmitHarness) -> ComposerSubmitController {
        let mode = harness.mode;
        let hist_add = Arc::clone(&harness.history);
        let hist_rem = Arc::clone(&harness.history);
        create_composer_submit(ComposerSubmitInput {
            adapter,
            mode: Arc::new(move || mode),
            commands: harness.commands,
            queue_scroll: Arc::new(|| {}),
            add_to_history: Arc::new(move |prompt, _| {
                hist_add
                    .lock()
                    .unwrap()
                    .push(format!("add:{}", prompt_summary(prompt)));
            }),
            remove_from_history: Arc::new(move |prompt, _, _| {
                hist_rem
                    .lock()
                    .unwrap()
                    .push(format!("remove:{}", prompt_summary(prompt)));
            }),
            reset_history: Arc::new(|| {}),
            set_mode: Arc::new(|_| {}),
            close_popover: Arc::new(|| {}),
            delivery: None,
            client_command: harness.client_command,
            notify: harness.notify,
            comments: ComposerSubmitComments {
                capture: Arc::new(Vec::new),
                clear: Arc::new(|| {}),
                restore: Arc::new(|_| {}),
            },
            is_narrow_viewport: Arc::new(|| false),
            blur_editor: Arc::new(|| {}),
            focus_editor_at: Arc::new(|_| {}),
        })
    }

    struct SessionBuilder {
        calls: Arc<Mutex<Vec<String>>>,
        prompt: Option<PromptSendFn>,
        handoff: Option<ComposerSessionHandoff>,
        statuses: Option<Arc<Mutex<Vec<SessionRunStatus>>>>,
        current: Option<CurrentSessionFn>,
        admitted: Option<AdmittedFn>,
        shell: Option<ShellFn>,
        command: Option<CommandFn>,
        switch_agent: Option<SwitchAgentFn>,
        switch_model: Option<SwitchModelFn>,
        files: Vec<String>,
        directory: String,
    }

    impl SessionBuilder {
        fn new(calls: Arc<Mutex<Vec<String>>>) -> Self {
            Self {
                calls,
                prompt: None,
                handoff: None,
                statuses: None,
                current: None,
                admitted: None,
                shell: None,
                command: None,
                switch_agent: None,
                switch_model: None,
                files: Vec::new(),
                directory: "C:/repo".to_owned(),
            }
        }

        fn build(self) -> ComposerSession {
            let calls_agent = Arc::clone(&self.calls);
            let calls_model = Arc::clone(&self.calls);
            let calls_shell = Arc::clone(&self.calls);
            let calls_revert = Arc::clone(&self.calls);
            let calls_prompt = Arc::clone(&self.calls);
            let inner_prompt = self.prompt;
            let statuses = self.statuses;
            let files = self.files;

            ComposerSession {
                id: "session-1".to_owned(),
                directory: self.directory,
                handoff: self.handoff,
                current: self.current.unwrap_or_else(|| Arc::new(|| None)),
                admitted: self.admitted.unwrap_or_else(|| Arc::new(|_| false)),
                switch_agent: self.switch_agent.unwrap_or_else(|| {
                    Arc::new(move |_| {
                        let c = Arc::clone(&calls_agent);
                        Box::pin(async move {
                            c.lock().unwrap().push("switch-agent".to_owned());
                            Ok(())
                        })
                    })
                }),
                switch_model: self.switch_model.unwrap_or_else(|| {
                    Arc::new(move |_| {
                        let c = Arc::clone(&calls_model);
                        Box::pin(async move {
                            c.lock().unwrap().push("switch-model".to_owned());
                            Ok(())
                        })
                    })
                }),
                shell: self.shell.unwrap_or_else(|| {
                    Arc::new(move |_| {
                        let c = Arc::clone(&calls_shell);
                        Box::pin(async move {
                            c.lock().unwrap().push("shell".to_owned());
                            Ok(())
                        })
                    })
                }),
                command: self
                    .command
                    .unwrap_or_else(|| Arc::new(|_| Box::pin(async { Ok(()) }))),
                revert_commit: Arc::new(move |_| {
                    let c = Arc::clone(&calls_revert);
                    Box::pin(async move {
                        c.lock().unwrap().push("revert-commit".to_owned());
                        Ok(())
                    })
                }),
                file_list: Arc::new(move |_| {
                    let entries: Vec<FileListEntry> = files
                        .iter()
                        .map(|p| FileListEntry {
                            path: p.clone(),
                            name: p.clone(),
                        })
                        .collect();
                    Box::pin(async move { Ok(entries) })
                }),
                set_status: Arc::new(move |_, status| {
                    if let Some(st) = statuses.as_ref() {
                        st.lock().unwrap().push(status);
                    }
                }),
                prompt: Arc::new(move |admission| {
                    let c = Arc::clone(&calls_prompt);
                    let custom = inner_prompt.clone();
                    Box::pin(async move {
                        c.lock().unwrap().push("prompt".to_owned());
                        if let Some(cb) = custom {
                            cb(admission).await
                        } else {
                            Ok(())
                        }
                    })
                }),
            }
        }
    }

    #[tokio::test]
    async fn shows_a_prompt_immediately_while_the_model_catalog_loads_then_sends_it_under_the_same_id()
    {
        let state = create_memory_composer_state(Some("send when ready"));
        let loading = Arc::new(AtomicBool::new(true));
        let loading_ctl = Arc::clone(&loading);
        let ctl: ControlsAccessor = Arc::new(move || {
            let is_loading = loading_ctl.load(Ordering::SeqCst);
            ComposerControlsSnapshot {
                agent_current: Some("build".to_owned()),
                model_current: if is_loading {
                    None
                } else {
                    Some(selected_model())
                },
                variant_current: Some("balanced".to_owned()),
                model_loading: is_loading,
                track_session_commit: None,
            }
        });

        let (held_tx, held_rx) = oneshot::channel::<session_message::User>();
        let held_tx = Arc::new(Mutex::new(Some(held_tx)));
        let (sending_tx, sending_rx) = oneshot::channel::<session_message::User>();
        let sending_tx = Arc::new(Mutex::new(Some(sending_tx)));
        let (admitted_tx, admitted_rx) = oneshot::channel::<()>();
        let admitted_tx = Arc::new(Mutex::new(Some(admitted_tx)));

        let mut sb = SessionBuilder::new(Arc::new(Mutex::new(Vec::new())));
        sb.handoff = Some(ComposerSessionHandoff {
            hold: Some(Arc::new(move |msg| {
                if let Some(tx) = held_tx.lock().unwrap().take() {
                    let _ = tx.send(msg);
                }
            })),
            set: Arc::new(move |msg| {
                if let Some(tx) = sending_tx.lock().unwrap().take() {
                    let _ = tx.send(msg);
                }
            }),
            settle: Arc::new(|_| {}),
            clear: Arc::new(|_| {}),
        });
        sb.prompt = Some(Arc::new(move |_| {
            let tx = Arc::clone(&admitted_tx);
            Box::pin(async move {
                if let Some(tx) = tx.lock().unwrap().take() {
                    let _ = tx.send(());
                }
                Ok(())
            })
        }));

        let submission = submit_input(
            active_adapter(state.clone(), sb.build(), ctl),
            SubmitHarness::default(),
        );

        let running = tokio::spawn({
            let s = submission.clone();
            async move { s.submit(ComposerSubmitOptions::default()).await }
        });

        let optimistic = held_rx.await.unwrap();
        assert_eq!(optimistic.text, "send when ready");
        assert!(
            optimistic
                .metadata
                .as_ref()
                .and_then(|m| m.get("model"))
                .is_none()
        );
        assert!(matches!(
            state.current().as_slice(),
            [ContentPart::Text(t)] if t.content == "send when ready"
        ));

        loading.store(false, Ordering::SeqCst);
        submission.check_hold();

        admitted_rx.await.unwrap();
        running.await.unwrap();
        let dispatched = sending_rx.await.unwrap();
        assert_eq!(dispatched.id, optimistic.id);
        let model = dispatched
            .metadata
            .as_ref()
            .and_then(|m| m.get("model"))
            .unwrap();
        assert_eq!(model["modelID"], "model-1");
        assert_eq!(model["providerID"], "provider-1");
    }

    #[tokio::test]
    async fn applies_the_selection_and_runs_a_client_argument_command_without_admitting_it_to_the_session()
    {
        let state = create_memory_composer_state(None);
        let image = ContentPart::Image(ImageAttachmentPart {
            id: "attachment".to_owned(),
            filename: "diagram.png".to_owned(),
            source_path: None,
            mime: "image/png".to_owned(),
            blob: ImageBlob {
                id: "attachment".to_owned(),
                url: "data:image/png;base64,YQ==".to_owned(),
            },
        });
        state.set(
            vec![
                ContentPart::Text(TextPart {
                    content: "/btw why this approach?".to_owned(),
                    start: 0.0,
                    end: 23.0,
                }),
                image.clone(),
            ],
            None,
        );
        state.context_add(ContextItem::File(FileContextItem {
            path: "src/retry.ts".to_owned(),
            selection: None,
            comment: None,
            comment_id: None,
            comment_origin: None,
            preview: None,
            name: None,
            description: None,
        }));

        let calls = Arc::new(Mutex::new(Vec::<String>::new()));
        let history = Arc::new(Mutex::new(Vec::<String>::new()));
        let calls_cmd = Arc::clone(&calls);

        let harness = SubmitHarness {
            history: Arc::clone(&history),
            client_command: Some(Arc::new(move |text| {
                assert_eq!(text, "/btw why this approach?");
                let c = Arc::clone(&calls_cmd);
                Some(Box::new(move || {
                    Box::pin(async move {
                        c.lock().unwrap().push("btw".to_owned());
                        Ok(())
                    })
                }))
            })),
            ..Default::default()
        };

        submit_input(
            active_adapter(
                state.clone(),
                SessionBuilder::new(Arc::clone(&calls)).build(),
                Arc::new(default_controls),
            ),
            harness,
        )
        .submit(ComposerSubmitOptions::default())
        .await;

        assert_eq!(
            *calls.lock().unwrap(),
            vec!["switch-agent", "switch-model", "btw"]
        );
        assert!(history.lock().unwrap().is_empty());
        assert_eq!(
            state.current(),
            vec![
                ContentPart::Text(TextPart {
                    content: String::new(),
                    start: 0.0,
                    end: 0.0,
                }),
                image,
            ]
        );
        assert_eq!(state.context_items().len(), 1);
    }

    #[tokio::test]
    async fn applies_the_selection_before_sending_one_captured_value() {
        let rows: Vec<(SessionCurrentState, Vec<&str>)> = vec![
            (
                SessionCurrentState {
                    agent: Some("plan".to_owned()),
                    model: Some(SessionCurrentModel {
                        id: "old".to_owned(),
                        provider_id: "old".to_owned(),
                        variant: None,
                    }),
                    revert: None,
                },
                vec!["switch-agent", "switch-model"],
            ),
            // The model still commits: cached session state may lag behind an earlier switch.
            (
                SessionCurrentState {
                    agent: Some("build".to_owned()),
                    model: Some(SessionCurrentModel {
                        id: "model-1".to_owned(),
                        provider_id: "provider-1".to_owned(),
                        variant: Some("balanced".to_owned()),
                    }),
                    revert: None,
                },
                vec!["switch-model"],
            ),
            // A prompt commits a staged revert, which would delete the model switch made after its boundary.
            (
                SessionCurrentState {
                    agent: Some("plan".to_owned()),
                    model: Some(SessionCurrentModel {
                        id: "old".to_owned(),
                        provider_id: "old".to_owned(),
                        variant: None,
                    }),
                    revert: Some(SessionCurrentRevert {
                        message_id: "msg_reverted".to_owned(),
                    }),
                },
                vec!["switch-agent", "revert-commit", "switch-model"],
            ),
        ];

        for (current_state, expected_prefix) in rows {
            let state = create_memory_composer_state(Some("ship it"));
            state.context_add(ContextItem::File(FileContextItem {
                path: "notes.md".to_owned(),
                selection: None,
                comment: None,
                comment_id: None,
                comment_origin: None,
                preview: None,
                name: None,
                description: Some("the failing version".to_owned()),
            }));
            let calls = Arc::new(Mutex::new(Vec::<String>::new()));
            let (admitted_tx, admitted_rx) = oneshot::channel::<PromptAdmission>();
            let admitted_tx = Arc::new(Mutex::new(Some(admitted_tx)));

            let mut sb = SessionBuilder::new(Arc::clone(&calls));
            let cur = current_state.clone();
            sb.current = Some(Arc::new(move || Some(cur.clone())));
            sb.prompt = Some(Arc::new(move |value| {
                let tx = Arc::clone(&admitted_tx);
                Box::pin(async move {
                    if let Some(tx) = tx.lock().unwrap().take() {
                        let _ = tx.send(value);
                    }
                    Ok(())
                })
            }));

            submit_input(
                active_adapter(state.clone(), sb.build(), Arc::new(default_controls)),
                SubmitHarness::default(),
            )
            .submit(ComposerSubmitOptions::default())
            .await;

            let request = admitted_rx.await.unwrap();
            let mut expected_calls: Vec<String> =
                expected_prefix.into_iter().map(str::to_owned).collect();
            expected_calls.push("prompt".to_owned());

            assert_eq!(*calls.lock().unwrap(), expected_calls);
            assert_eq!(request.delivery, ComposerDelivery::Steer);
            assert_eq!(request.text, "ship it");
            assert!(request.id.as_str().starts_with("msg_"));
            assert_eq!(request.metadata["displayText"], "ship it");
            assert_eq!(request.metadata["agent"], "build");
            assert_eq!(request.metadata["model"]["providerID"], "provider-1");
            assert_eq!(request.metadata["model"]["modelID"], "model-1");
            assert_eq!(request.metadata["model"]["variant"], "balanced");
            assert_eq!(request.files.len(), 1);
            assert_eq!(request.files[0].name.as_deref(), Some("notes.md"));
            assert_eq!(
                request.files[0].description.as_deref(),
                Some("the failing version")
            );
            assert_eq!(request.files[0].mention, None);
            assert_eq!(state.current(), default_prompt());
            assert!(state.context_items().is_empty());
        }
    }

    #[tokio::test]
    async fn applies_the_captured_agent_and_model_before_a_custom_command_without_passing_over_its_overrides()
    {
        let state = create_memory_composer_state(Some("/review changes"));
        let calls = Arc::new(Mutex::new(Vec::<String>::new()));

        let agent_gate = Arc::new(Notify::new());
        let committed_gate = Arc::new(Notify::new());
        let (started_tx, started_rx) = oneshot::channel::<()>();
        let started_tx = Arc::new(Mutex::new(Some(started_tx)));
        let (completed_tx, completed_rx) = oneshot::channel::<()>();
        let completed_tx = Arc::new(Mutex::new(Some(completed_tx)));

        let calls_track = Arc::clone(&calls);
        let selected = Arc::new(Mutex::new(ComposerControlsSnapshot {
            track_session_commit: Some(Arc::new(move |_id, value| {
                assert_eq!(
                    *value,
                    ComposerSelection {
                        agent: "build".to_owned(),
                        model: ComposerModelKey {
                            provider_id: "provider-1".to_owned(),
                            model_id: "model-1".to_owned(),
                            connection: None,
                        },
                        variant: Some("balanced".to_owned()),
                    }
                );
                calls_track.lock().unwrap().push("track".to_owned());
                let c = Arc::clone(&calls_track);
                Box::new(move || c.lock().unwrap().push("cancel".to_owned()))
            })),
            ..default_controls()
        }));

        let mut sb = SessionBuilder::new(Arc::clone(&calls));
        let calls_agent = Arc::clone(&calls);
        let gate_a = Arc::clone(&agent_gate);
        sb.switch_agent = Some(Arc::new(move |req| {
            let c = Arc::clone(&calls_agent);
            let s = Arc::clone(&started_tx);
            let g = Arc::clone(&gate_a);
            Box::pin(async move {
                assert_eq!(req.agent, "build");
                c.lock().unwrap().push("agent".to_owned());
                if let Some(tx) = s.lock().unwrap().take() {
                    let _ = tx.send(());
                }
                g.notified().await;
                Ok(())
            })
        }));

        let calls_model = Arc::clone(&calls);
        let gate_m = Arc::clone(&committed_gate);
        sb.switch_model = Some(Arc::new(move |req| {
            let c = Arc::clone(&calls_model);
            let g = Arc::clone(&gate_m);
            Box::pin(async move {
                assert_eq!(
                    req.model,
                    SwitchModelTarget {
                        provider_id: "provider-1".to_owned(),
                        id: "model-1".to_owned(),
                        variant: Some("balanced".to_owned()),
                        connection: None,
                    }
                );
                c.lock().unwrap().push("model".to_owned());
                g.notified().await;
                Ok(())
            })
        }));

        let calls_cmd = Arc::clone(&calls);
        sb.command = Some(Arc::new(move |req| {
            let c = Arc::clone(&calls_cmd);
            let done = Arc::clone(&completed_tx);
            Box::pin(async move {
                assert_eq!(req.name, "review");
                assert_eq!(req.text, "changes");
                assert_eq!(req.delivery, ComposerDelivery::Steer);
                let serialized = serde_json::to_value(&req).unwrap();
                assert!(serialized.get("model").is_none());
                assert!(serialized.get("agent").is_none());
                c.lock().unwrap().push("command".to_owned());
                if let Some(tx) = done.lock().unwrap().take() {
                    let _ = tx.send(());
                }
                Ok(())
            })
        }));

        let sel_ctl = Arc::clone(&selected);
        let harness = SubmitHarness {
            commands: Arc::new(|| {
                Some(vec![ComposerCommandInfo {
                    name: "review".to_owned(),
                }])
            }),
            ..Default::default()
        };

        submit_input(
            active_adapter(
                state,
                sb.build(),
                Arc::new(move || sel_ctl.lock().unwrap().clone()),
            ),
            harness,
        )
        .submit(ComposerSubmitOptions::default())
        .await;

        started_rx.await.unwrap();
        assert_eq!(*calls.lock().unwrap(), vec!["track", "agent"]);

        {
            let mut guard = selected.lock().unwrap();
            guard.agent_current = Some("plan".to_owned());
            guard.variant_current = Some("high".to_owned());
        }
        agent_gate.notify_one();
        committed_gate.notify_one();
        completed_rx.await.unwrap();
        assert_eq!(
            *calls.lock().unwrap(),
            vec!["track", "agent", "model", "command"]
        );
    }

    #[tokio::test]
    async fn cancels_selection_tracking_and_does_not_execute_a_command_when_selection_fails() {
        let state = create_memory_composer_state(Some("/review changes"));
        let calls = Arc::new(Mutex::new(Vec::<String>::new()));
        let (failed_tx, failed_rx) = oneshot::channel::<String>();
        let failed_tx = Arc::new(Mutex::new(Some(failed_tx)));

        let calls_track = Arc::clone(&calls);
        let selected = ComposerControlsSnapshot {
            track_session_commit: Some(Arc::new(move |_, _| {
                calls_track.lock().unwrap().push("track".to_owned());
                let c = Arc::clone(&calls_track);
                Box::new(move || c.lock().unwrap().push("cancel".to_owned()))
            })),
            ..default_controls()
        };

        let mut sb = SessionBuilder::new(Arc::clone(&calls));
        sb.switch_model = Some(Arc::new(|_| {
            Box::pin(async { Err("model unavailable".to_owned()) })
        }));
        let calls_cmd = Arc::clone(&calls);
        sb.command = Some(Arc::new(move |_| {
            let c = Arc::clone(&calls_cmd);
            Box::pin(async move {
                c.lock().unwrap().push("command".to_owned());
                Ok(())
            })
        }));

        let harness = SubmitHarness {
            commands: Arc::new(|| {
                Some(vec![ComposerCommandInfo {
                    name: "review".to_owned(),
                }])
            }),
            notify: ComposerSubmitNotify {
                missing_selection: Arc::new(|| {}),
                unqueueable: Arc::new(|| {}),
                failed: Arc::new(move |_, err| {
                    if let Some(tx) = failed_tx.lock().unwrap().take() {
                        let _ = tx.send(err);
                    }
                }),
            },
            ..Default::default()
        };

        submit_input(
            active_adapter(
                state.clone(),
                sb.build(),
                Arc::new(move || selected.clone()),
            ),
            harness,
        )
        .submit(ComposerSubmitOptions::default())
        .await;

        assert_eq!(failed_rx.await.unwrap(), "model unavailable");
        assert_eq!(
            *calls.lock().unwrap(),
            vec!["track", "switch-agent", "cancel"]
        );
        assert!(matches!(
            state.current().first(),
            Some(ContentPart::Text(t)) if t.content == "/review changes"
        ));
    }

    #[tokio::test]
    async fn restores_and_retries_an_unacknowledged_admission() {
        let state = create_memory_composer_state(None);
        let prompt: Prompt = vec![
            ContentPart::Text(TextPart {
                content: "retry ".to_owned(),
                start: 0.0,
                end: 6.0,
            }),
            ContentPart::File(Box::new(FileAttachmentPart {
                path: "src/app.ts".to_owned(),
                content: "@src/app.ts".to_owned(),
                start: 6.0,
                end: 17.0,
                selection: None,
                mime: None,
                filename: None,
                description: None,
                url: None,
                source: None,
            })),
            ContentPart::Image(ImageAttachmentPart {
                id: "attachment".to_owned(),
                filename: "image.png".to_owned(),
                source_path: None,
                mime: "image/png".to_owned(),
                blob: ImageBlob {
                    id: "attachment".to_owned(),
                    url: "data:image/png;base64,YQ==".to_owned(),
                },
            }),
        ];

        state.set(prompt.clone(), None);
        state.context_add(ContextItem::File(FileContextItem {
            path: "notes.md".to_owned(),
            selection: None,
            comment: None,
            comment_id: None,
            comment_origin: None,
            preview: None,
            name: None,
            description: Some("the failing version".to_owned()),
        }));

        let attempts = Arc::new(Mutex::new(Vec::<String>::new()));
        let statuses = Arc::new(Mutex::new(Vec::<SessionRunStatus>::new()));
        let (first_tx, first_rx) = oneshot::channel::<()>();
        let first_tx = Arc::new(Mutex::new(Some(first_tx)));
        let (second_tx, second_rx) = oneshot::channel::<()>();
        let second_tx = Arc::new(Mutex::new(Some(second_tx)));

        let attempts_prompt = Arc::clone(&attempts);
        let mut sb = SessionBuilder::new(Arc::new(Mutex::new(Vec::new())));
        sb.statuses = Some(Arc::clone(&statuses));
        sb.prompt = Some(Arc::new(move |value| {
            let a = Arc::clone(&attempts_prompt);
            Box::pin(async move {
                a.lock().unwrap().push(value.id.as_str().to_owned());
                Err("network unavailable".to_owned())
            })
        }));

        let attempts_notify = Arc::clone(&attempts);
        let history = Arc::new(Mutex::new(Vec::<String>::new()));
        let harness = SubmitHarness {
            history: Arc::clone(&history),
            notify: ComposerSubmitNotify {
                missing_selection: Arc::new(|| {}),
                unqueueable: Arc::new(|| {}),
                failed: Arc::new(move |_, _| {
                    let count = attempts_notify.lock().unwrap().len();
                    if count == 2 {
                        if let Some(tx) = first_tx.lock().unwrap().take() {
                            let _ = tx.send(());
                        }
                    } else if let Some(tx) = second_tx.lock().unwrap().take() {
                        let _ = tx.send(());
                    }
                }),
            },
            ..Default::default()
        };

        let submission = submit_input(
            active_adapter(state.clone(), sb.build(), Arc::new(default_controls)),
            harness,
        );

        submission.submit(ComposerSubmitOptions::default()).await;
        first_rx.await.unwrap();
        submission.submit(ComposerSubmitOptions::default()).await;
        second_rx.await.unwrap();

        let recorded_attempts = attempts.lock().unwrap().clone();
        assert_eq!(recorded_attempts.len(), 4);
        assert_eq!(
            recorded_attempts.iter().collect::<HashSet<_>>().len(),
            1
        );
        assert_eq!(
            *statuses.lock().unwrap(),
            vec![
                SessionRunStatus::Running,
                SessionRunStatus::Idle,
                SessionRunStatus::Running,
                SessionRunStatus::Idle,
            ]
        );
        assert_eq!(state.current(), prompt);
        assert_eq!(state.context_items().len(), 1);
        match &state.context_items()[0] {
            ContextEntry::File { item, .. } => {
                assert_eq!(item.path, "notes.md");
                assert_eq!(item.description.as_deref(), Some("the failing version"));
            }
            _ => panic!("expected file context item"),
        }
        // The caret returns after the mention text; attachments take no caret positions.
        assert_eq!(state.cursor(), Some(17));
        let entry = "retry @src/app.tsimage";
        assert_eq!(
            *history.lock().unwrap(),
            vec![
                format!("add:{entry}"),
                format!("remove:{entry}"),
                format!("add:{entry}"),
                format!("remove:{entry}"),
            ]
        );
    }

    #[tokio::test]
    async fn restores_first_prompt_comments_into_the_promoted_session() {
        let draft = create_memory_composer_state(Some("first prompt"));
        draft.context_set_items(vec![ContextEntry::File {
            key: "file:src/app.ts:1:1:comment".to_owned(),
            item: FileContextItem {
                path: "src/app.ts".to_owned(),
                comment: Some("Keep this comment".to_owned()),
                selection: Some(FileSelection {
                    start_line: 1.0,
                    start_char: 0.0,
                    end_line: 1.0,
                    end_char: 4.0,
                }),
                comment_id: None,
                comment_origin: None,
                preview: None,
                name: None,
                description: None,
            },
        }]);
        assert_eq!(draft.context_items().len(), 1);

        let promoted = create_memory_composer_state(None);
        let (failed_tx, failed_rx) = oneshot::channel::<()>();
        let failed_tx = Arc::new(Mutex::new(Some(failed_tx)));

        let mut sb = SessionBuilder::new(Arc::new(Mutex::new(Vec::new())));
        sb.shell = Some(Arc::new(|_| Box::pin(async { Err("send failed".to_owned()) })));
        let target = sb.build();

        let promoted_clone = promoted.clone();
        let adapter = fresh_adapter(
            draft,
            Arc::new(move |_, submission, _| {
                let p = promoted_clone.clone();
                let t = target.clone();
                Box::pin(async move {
                    submission.retarget(p, false);
                    Some(StartedSession {
                        session: t,
                        cleanup_ready: Some(Box::pin(async {})),
                        complete: None,
                    })
                })
            }),
        );

        let harness = SubmitHarness {
            mode: ComposerMode::Shell,
            notify: ComposerSubmitNotify {
                missing_selection: Arc::new(|| {}),
                unqueueable: Arc::new(|| {}),
                failed: Arc::new(move |_, _| {
                    if let Some(tx) = failed_tx.lock().unwrap().take() {
                        let _ = tx.send(());
                    }
                }),
            },
            ..Default::default()
        };

        submit_input(adapter, harness)
            .submit(ComposerSubmitOptions::default())
            .await;
        failed_rx.await.unwrap();

        assert!(matches!(
            promoted.current().as_slice(),
            [ContentPart::Text(t)] if t.content == "first prompt"
        ));
        assert_eq!(promoted.context_items().len(), 1);
        match &promoted.context_items()[0] {
            ContextEntry::File { item, .. } => {
                assert_eq!(item.path, "src/app.ts");
                assert_eq!(item.comment.as_deref(), Some("Keep this comment"));
            }
            _ => panic!("expected file context entry"),
        }
        assert_eq!(promoted.mode_current(), ComposerMode::Shell);
    }

    #[tokio::test]
    async fn does_not_restore_a_prompt_already_acknowledged_by_the_durable_inbox() {
        let state = create_memory_composer_state(Some("admitted prompt"));
        let (checked_tx, checked_rx) = oneshot::channel::<()>();
        let checked_tx = Arc::new(Mutex::new(Some(checked_tx)));
        let attempts = Arc::new(Mutex::new(Vec::<String>::new()));

        let attempts_prompt = Arc::clone(&attempts);
        let mut sb = SessionBuilder::new(Arc::new(Mutex::new(Vec::new())));
        sb.admitted = Some(Arc::new(move |_| {
            if let Some(tx) = checked_tx.lock().unwrap().take() {
                let _ = tx.send(());
            }
            true
        }));
        sb.prompt = Some(Arc::new(move |value| {
            let a = Arc::clone(&attempts_prompt);
            Box::pin(async move {
                a.lock().unwrap().push(value.id.as_str().to_owned());
                Err("response lost".to_owned())
            })
        }));

        submit_input(
            active_adapter(state.clone(), sb.build(), Arc::new(default_controls)),
            SubmitHarness::default(),
        )
        .submit(ComposerSubmitOptions::default())
        .await;
        checked_rx.await.unwrap();

        assert_eq!(state.current(), default_prompt());
        let recorded = attempts.lock().unwrap().clone();
        assert_eq!(recorded.len(), 2);
        assert_eq!(recorded.iter().collect::<HashSet<_>>().len(), 1);
    }

    #[tokio::test]
    async fn hands_off_image_only_first_prompts_and_admits_them_before_cleanup_is_ready() {
        let draft = create_memory_composer_state(None);
        let prompt: Prompt = vec![
            ContentPart::Text(TextPart {
                content: String::new(),
                start: 0.0,
                end: 0.0,
            }),
            ContentPart::Image(ImageAttachmentPart {
                id: "attachment".to_owned(),
                filename: "image.png".to_owned(),
                source_path: None,
                mime: "image/png".to_owned(),
                blob: ImageBlob {
                    id: "attachment".to_owned(),
                    url: "data:image/png;base64,YQ==".to_owned(),
                },
            }),
        ];
        draft.set(prompt.clone(), None);

        let (handed_off_tx, handed_off_rx) = oneshot::channel::<session_message::User>();
        let handed_off_tx = Arc::new(Mutex::new(Some(handed_off_tx)));
        let (admitted_tx, admitted_rx) = oneshot::channel::<()>();
        let admitted_tx = Arc::new(Mutex::new(Some(admitted_tx)));
        let cleanup_gate = Arc::new(Notify::new());

        let mut sb = SessionBuilder::new(Arc::new(Mutex::new(Vec::new())));
        sb.handoff = Some(ComposerSessionHandoff {
            set: Arc::new(move |msg| {
                if let Some(tx) = handed_off_tx.lock().unwrap().take() {
                    let _ = tx.send(msg);
                }
            }),
            hold: None,
            settle: Arc::new(|_| {}),
            clear: Arc::new(|_| {}),
        });
        sb.prompt = Some(Arc::new(move |_| {
            let tx = Arc::clone(&admitted_tx);
            Box::pin(async move {
                if let Some(tx) = tx.lock().unwrap().take() {
                    let _ = tx.send(());
                }
                Ok(())
            })
        }));
        let target = sb.build();

        let gate = Arc::clone(&cleanup_gate);
        let controller = submit_input(
            fresh_adapter(
                draft.clone(),
                Arc::new(move |_, _, _| {
                    let t = target.clone();
                    let g = Arc::clone(&gate);
                    Box::pin(async move {
                        Some(StartedSession {
                            session: t,
                            cleanup_ready: Some(Box::pin(async move {
                                g.notified().await;
                            })),
                            complete: None,
                        })
                    })
                }),
            ),
            SubmitHarness::default(),
        );

        let submitted = tokio::spawn({
            let c = controller.clone();
            async move { c.submit(ComposerSubmitOptions::default()).await }
        });

        admitted_rx.await.unwrap();
        assert_eq!(draft.current(), prompt);
        cleanup_gate.notify_one();
        submitted.await.unwrap();
        assert_eq!(draft.current(), default_prompt());

        let handed = handed_off_rx.await.unwrap();
        assert_eq!(handed.text, "");
        let files = handed.files.unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].data.as_str(), "");
        assert_eq!(files[0].mime, "image/png");
        assert_eq!(
            files[0].source,
            FileSource::Uri {
                uri: "data:image/png;base64,YQ==".to_owned(),
            }
        );
        assert_eq!(files[0].name.as_deref(), Some("image.png"));
    }

    #[tokio::test]
    async fn forwards_structured_mentions_to_custom_commands() {
        let state = create_memory_composer_state(None);
        state.set(
            vec![
                ContentPart::Text(TextPart {
                    content: "/review ".to_owned(),
                    start: 0.0,
                    end: 8.0,
                }),
                ContentPart::File(Box::new(FileAttachmentPart {
                    path: "src/app.ts".to_owned(),
                    content: "@src/app.ts".to_owned(),
                    start: 8.0,
                    end: 19.0,
                    selection: None,
                    mime: None,
                    filename: None,
                    description: None,
                    url: None,
                    source: None,
                })),
                ContentPart::Text(TextPart {
                    content: " ".to_owned(),
                    start: 19.0,
                    end: 20.0,
                }),
                ContentPart::Agent(AgentPart {
                    name: "review".to_owned(),
                    content: "@review".to_owned(),
                    start: 20.0,
                    end: 27.0,
                }),
                ContentPart::Text(TextPart {
                    content: " ".to_owned(),
                    start: 27.0,
                    end: 28.0,
                }),
                ContentPart::Skill(SkillPart {
                    id: skill::ID("effect".to_owned()),
                    name: skill::Name("Effect".to_owned()),
                    content: "@effect".to_owned(),
                    start: 28.0,
                    end: 35.0,
                }),
            ],
            None,
        );

        let (sent_tx, sent_rx) = oneshot::channel::<CommandRequest>();
        let sent_tx = Arc::new(Mutex::new(Some(sent_tx)));

        let mut sb = SessionBuilder::new(Arc::new(Mutex::new(Vec::new())));
        sb.command = Some(Arc::new(move |value| {
            let tx = Arc::clone(&sent_tx);
            Box::pin(async move {
                if let Some(tx) = tx.lock().unwrap().take() {
                    let _ = tx.send(value);
                }
                Ok(())
            })
        }));

        let harness = SubmitHarness {
            commands: Arc::new(|| {
                Some(vec![ComposerCommandInfo {
                    name: "review".to_owned(),
                }])
            }),
            ..Default::default()
        };

        submit_input(
            active_adapter(state, sb.build(), Arc::new(default_controls)),
            harness,
        )
        .submit(ComposerSubmitOptions::default())
        .await;

        let request = sent_rx.await.unwrap();
        assert_eq!(request.files.len(), 1);
        assert_eq!(request.files[0].name.as_deref(), Some("app.ts"));
        assert_eq!(
            request.files[0].mention.as_ref().map(|m| m.text.as_str()),
            Some("@src/app.ts")
        );
        assert_eq!(request.agents.len(), 1);
        assert_eq!(request.agents[0].name, "review");
        assert_eq!(
            request.agents[0].mention.as_ref().map(|m| m.text.as_str()),
            Some("@review")
        );
        assert_eq!(request.skills.len(), 1);
        assert_eq!(request.skills[0].id.0, "effect");
        assert_eq!(request.skills[0].name.0, "Effect");
        assert_eq!(
            request.skills[0].mention.as_ref().map(|m| m.text.as_str()),
            Some("@effect")
        );
        assert_eq!(request.delivery, ComposerDelivery::Steer);
    }

    #[tokio::test]
    async fn captures_commands_before_creating_a_session_in_a_new_worktree() {
        let state =
            create_memory_composer_state(Some("/review https://github.com/example/repo/pull/1"));
        let catalog = Arc::new(Mutex::new(vec![ComposerCommandInfo {
            name: "review".to_owned(),
        }]));
        let (sent_tx, sent_rx) = oneshot::channel::<&'static str>();
        let sent_tx = Arc::new(Mutex::new(Some(sent_tx)));
        let requests = Arc::new(Mutex::new(Vec::<CommandRequest>::new()));

        let mut sb = SessionBuilder::new(Arc::new(Mutex::new(Vec::new())));
        sb.directory = "C:/new-worktree".to_owned();
        let sent_prompt = Arc::clone(&sent_tx);
        sb.prompt = Some(Arc::new(move |_| {
            let tx = Arc::clone(&sent_prompt);
            Box::pin(async move {
                if let Some(tx) = tx.lock().unwrap().take() {
                    let _ = tx.send("prompt");
                }
                Ok(())
            })
        }));
        let reqs_cmd = Arc::clone(&requests);
        let sent_cmd = Arc::clone(&sent_tx);
        sb.command = Some(Arc::new(move |value| {
            let r = Arc::clone(&reqs_cmd);
            let tx = Arc::clone(&sent_cmd);
            Box::pin(async move {
                r.lock().unwrap().push(value);
                if let Some(tx) = tx.lock().unwrap().take() {
                    let _ = tx.send("command");
                }
                Ok(())
            })
        }));
        let target = sb.build();

        let catalog_clear = Arc::clone(&catalog);
        let adapter = fresh_adapter(
            state,
            Arc::new(move |_, _, _| {
                let c = Arc::clone(&catalog_clear);
                let t = target.clone();
                Box::pin(async move {
                    // The destination catalog has not loaded, and the source composer is leaving.
                    c.lock().unwrap().clear();
                    Some(StartedSession {
                        session: t,
                        cleanup_ready: Some(Box::pin(async {})),
                        complete: None,
                    })
                })
            }),
        );

        let catalog_read = Arc::clone(&catalog);
        let harness = SubmitHarness {
            commands: Arc::new(move || Some(catalog_read.lock().unwrap().clone())),
            ..Default::default()
        };

        submit_input(adapter, harness)
            .submit(ComposerSubmitOptions::default())
            .await;

        assert_eq!(sent_rx.await.unwrap(), "command");
        assert_eq!(
            *requests.lock().unwrap(),
            vec![CommandRequest {
                session_id: "session-1".to_owned(),
                name: "review".to_owned(),
                text: "https://github.com/example/repo/pull/1".to_owned(),
                files: Vec::new(),
                agents: Vec::new(),
                skills: Vec::new(),
                metadata: json!({ "source": "app" }),
                delivery: ComposerDelivery::Steer,
            }]
        );
    }

    #[tokio::test]
    async fn does_not_run_an_empty_shell_command_from_hidden_attachments() {
        let state = create_memory_composer_state(None);
        state.set(
            vec![
                ContentPart::Text(TextPart {
                    content: String::new(),
                    start: 0.0,
                    end: 0.0,
                }),
                ContentPart::Image(ImageAttachmentPart {
                    id: "attachment".to_owned(),
                    filename: "notes.txt".to_owned(),
                    source_path: None,
                    mime: "text/plain".to_owned(),
                    blob: ImageBlob {
                        id: "attachment".to_owned(),
                        url: "data:text/plain;base64,bm90ZXM=".to_owned(),
                    },
                }),
            ],
            None,
        );
        let calls = Arc::new(Mutex::new(Vec::<String>::new()));

        let harness = SubmitHarness {
            mode: ComposerMode::Shell,
            ..Default::default()
        };

        submit_input(
            active_adapter(
                state.clone(),
                SessionBuilder::new(Arc::clone(&calls)).build(),
                Arc::new(default_controls),
            ),
            harness,
        )
        .submit(ComposerSubmitOptions::default())
        .await;

        assert!(calls.lock().unwrap().is_empty());
        assert!(
            state
                .current()
                .iter()
                .any(|part| matches!(part, ContentPart::Image(_)))
        );
    }
}
