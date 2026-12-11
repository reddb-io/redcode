//! 1:1 port of `packages/app/src/composer/model.ts`.
//!
//! Headless composer view-model wiring editor interaction, persisted history,
//! file/skill/reference/agent suggestions, slash commands, submission, voice,
//! reasoning actions, and comment navigation (Rule 6: no DOM/JSX).

use crate::composer::adapter::{ComposerAdapter, ComposerControls, ComposerQueue};
use crate::composer::client_slash_command::{
    ClientSlashCommand, ClientSlashCommandType, parse_client_slash_command,
};
use crate::composer::comments::{CommentFocus, CommentsContext};
use crate::composer::editor::actions::ComposerStateStore;
use crate::composer::editor::interaction::{
    AttachmentCallback, ComposerAgentControl, ComposerAttachmentController, ComposerEditorHistory,
    ComposerEditorInput, ComposerEditorModel, ComposerEditorView, ComposerKeyEvent,
    ComposerQueueControl, ComposerSelectControl, ComposerSubmitView, SubmitOptions,
    create_composer_editor, create_composer_editor_state,
};
use crate::composer::history::entry::PromptHistoryComment;
use crate::composer::history::store::{ComposerHistoryStore, create_composer_history};
use crate::composer::prompt_parts::is_attachment;
use crate::composer::reasoning::actions::{
    ComposerReasoningActions, CreateComposerReasoningActionsInput,
    create_composer_reasoning_actions,
};
use crate::composer::schema::{
    AgentPart, CommentOrigin, ComposerMode, ContentPart, ContextEntry, ContextItem,
    FileAttachmentPart, FileContextItem, LineComment, NoteContextItem, SkillPart,
};
use crate::composer::submit::{
    BoxFuture, ComposerCommandInfo, ComposerDelivery, ComposerStateTarget,
    ComposerSubmitComments, ComposerSubmitController, ComposerSubmitInput, ComposerSubmitNotify,
    ComposerSubmitOptions, SubmitErrorKind, create_composer_submit,
};
use crate::composer::suggestions::machine::{
    ComposerInteractionEvent, ComposerInteractionMode, ComposerPopoverState,
};
use crate::composer::types::{
    ComposerAttachment, ComposerHistoryEntry, ComposerOption, ComposerPersistedState,
    ComposerPrompt, ComposerSuggestion, ComposerSuggestionKind, ComposerSuggestionMention,
};
use crate::composer::voice::ComposerVoice;
use crate::runtime::i18n::language::LanguageContext;
use crate::runtime::persistence::drafts::resolve_blob_url;
use crate::runtime::persistence::storage::PersistencePlatformHost;
use crate::runtime::server::client::ServerConnectionStatus;
use crate::runtime::server::errors::{ServerErrorValue, format_server_error};
use crate::schema::skill;
use crate::shell::commands::command::{
    CommandController, CommandOption, CommandSource, KeyboardEvent,
};
use crate::shell::notifications::toast::{AppToastOptions, ToastVariant, show_toast};
use crate::ui::context::i18n::{UiI18nParamValue, UiI18nParams};
use crate::workspaces::files::types::{SelectedLineRange, selection_from_lines};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub type DirectoryAccessorFn = Arc<dyn Fn() -> String + Send + Sync>;
pub type ControlsAccessorFn = Arc<dyn Fn() -> ComposerControls + Send + Sync>;
pub type BoolAccessorFn = Arc<dyn Fn() -> bool + Send + Sync>;
pub type VoidCallbackFn = Arc<dyn Fn() + Send + Sync>;
pub type ToastCallbackFn = Arc<dyn Fn(AppToastOptions) + Send + Sync>;
pub type SearchFilesFn = Arc<dyn Fn(&str) -> Vec<String> + Send + Sync>;
pub type LoadFileFn = Arc<dyn Fn(&str) + Send + Sync>;
pub type OpenLinkFn = Arc<dyn Fn(ComposerLinkRequest) + Send + Sync>;
pub type ImagePreviewFn = Arc<dyn Fn(String, String) + Send + Sync>;
pub type VoiceToggleFn = Arc<dyn Fn() + Send + Sync>;
pub type ReferencesAccessorFn = Arc<dyn Fn(&str) -> Vec<ComposerReferenceInfo> + Send + Sync>;
pub type SkillsAccessorFn = Arc<dyn Fn(&str) -> Vec<ComposerSkillInfo> + Send + Sync>;
pub type ServerCommandsAccessorFn =
    Arc<dyn Fn(&str) -> Option<Vec<ComposerSlashServerCommand>> + Send + Sync>;
pub type OpenedFilesAccessorFn = Arc<dyn Fn() -> Vec<String> + Send + Sync>;
pub type ActiveFileAccessorFn = Arc<dyn Fn() -> Option<String> + Send + Sync>;

/// Reference source metadata matching `ReferenceInfo["source"]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ComposerReferenceSource {
    Git { repository: String },
    Path { path: String },
}

/// Reference descriptor read from `data.location.reference.list`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposerReferenceInfo {
    pub name: String,
    pub path: String,
    pub hidden: bool,
    pub description: Option<String>,
    pub source: ComposerReferenceSource,
}

/// Skill descriptor read from `data.location.skill.list`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposerSkillInfo {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
}

/// Server custom slash command descriptor read from `data.location.command.list`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposerSlashServerCommand {
    pub name: String,
    pub description: Option<String>,
}

/// Link-open payload emitted when clicking a note or file comment in the composer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposerLinkRequest {
    pub href: String,
    pub origin: Option<String>,
    pub exact: bool,
    pub background: bool,
}

/// Connection availability metadata read by `available()` in `composer/model.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComposerServerAvailability {
    pub is_extension: bool,
    pub managed: bool,
    pub status: ServerConnectionStatus,
}

impl Default for ComposerServerAvailability {
    fn default() -> Self {
        Self {
            is_extension: false,
            managed: false,
            status: ServerConnectionStatus::Connected,
        }
    }
}

pub type ServerAvailabilityAccessorFn =
    Arc<dyn Fn() -> ComposerServerAvailability + Send + Sync>;

/// Resolved slash command metadata combining custom server commands and built-in commands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposerSlashEntry {
    pub id: String,
    pub trigger: String,
    pub title: String,
    pub description: Option<String>,
    pub arguments: bool,
    pub kind: ClientSlashCommandType,
}

fn send_failed_title_key(kind: SubmitErrorKind) -> &'static str {
    match kind {
        SubmitErrorKind::Shell => "prompt.toast.shellSendFailed.title",
        SubmitErrorKind::Command => "prompt.toast.commandSendFailed.title",
        SubmitErrorKind::Prompt => "prompt.toast.promptSendFailed.title",
    }
}

/// Extracts a human-readable error message from a structured cause, falling back to
/// `common.requestFailed` (1:1 port of `composerErrorMessage` in `composer/model.ts`).
pub fn composer_error_message(language: &LanguageContext, cause: &Value) -> String {
    if let Some(msg) = cause.get("message").and_then(Value::as_str) {
        return msg.to_owned();
    }
    if let Some(msg) = cause
        .get("data")
        .and_then(|d| d.get("message"))
        .and_then(Value::as_str)
        && !msg.is_empty()
    {
        return msg.to_owned();
    }
    language.t("common.requestFailed", None)
}

fn reference_description(reference: &ComposerReferenceInfo) -> &str {
    match &reference.source {
        ComposerReferenceSource::Git { repository } => repository.as_str(),
        ComposerReferenceSource::Path { path } => path.as_str(),
    }
}

fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

fn to_interaction_mode(mode: ComposerMode) -> ComposerInteractionMode {
    match mode {
        ComposerMode::Normal => ComposerInteractionMode::Normal,
        ComposerMode::Shell => ComposerInteractionMode::Shell,
    }
}

fn to_composer_mode(mode: ComposerInteractionMode) -> ComposerMode {
    match mode {
        ComposerInteractionMode::Normal => ComposerMode::Normal,
        ComposerInteractionMode::Shell => ComposerMode::Shell,
    }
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

fn comment_origin_str(origin: CommentOrigin) -> &'static str {
    match origin {
        CommentOrigin::Review => "review",
        CommentOrigin::File => "file",
    }
}

/// Mirrors `openComment` in `composer/model.ts`: marks active, opens owning link, loads file when
/// origin is not `"review"`, and focuses the comment.
pub fn open_comment(
    item: &FileContextItem,
    open_link: &OpenLinkFn,
    load_file: &LoadFileFn,
    comments: &CommentsContext,
) {
    let Some(comment_id) = item.comment_id.as_deref() else {
        return;
    };
    let focus = CommentFocus {
        file: item.path.clone(),
        id: comment_id.to_owned(),
    };
    comments.set_active(Some(focus.clone()));
    open_link(ComposerLinkRequest {
        href: item.path.clone(),
        origin: item.comment_origin.map(|o| comment_origin_str(o).to_owned()),
        exact: true,
        background: true,
    });
    if item.comment_origin != Some(CommentOrigin::Review) {
        load_file(&item.path);
    }
    comments.set_focus(Some(focus));
}

/// Bridges a shared [`ComposerStateTarget`] to [`ComposerStateStore`] for [`ComposerEditorModel`].
pub struct ComposerTargetStore {
    target: ComposerStateTarget,
    snapshot: ComposerPersistedState,
}

impl ComposerTargetStore {
    pub fn new(target: ComposerStateTarget) -> Self {
        let snapshot = Self::read_snapshot(&target);
        Self { target, snapshot }
    }

    fn read_snapshot(target: &ComposerStateTarget) -> ComposerPersistedState {
        ComposerPersistedState {
            prompt: target.current(),
            cursor: target.cursor().map(|c| c as f64),
            model: None,
            mode: Some(target.mode_current()),
            retry: target.retry_current(),
            context: crate::composer::schema::ComposerContext {
                items: target.context_items(),
            },
        }
    }

    pub fn sync_from_target(&mut self) {
        self.snapshot = Self::read_snapshot(&self.target);
    }
}

impl ComposerStateStore for ComposerTargetStore {
    fn state(&self) -> &ComposerPersistedState {
        &self.snapshot
    }

    fn update(&mut self, f: impl FnOnce(&mut ComposerPersistedState)) {
        self.sync_from_target();
        f(&mut self.snapshot);
        self.target.set(
            self.snapshot.prompt.clone(),
            self.snapshot.cursor.map(|c| c.max(0.0) as usize),
        );
        if let Some(mode) = self.snapshot.mode {
            self.target.mode_set(mode);
        }
        self.target
            .context_set_items(self.snapshot.context.items.clone());
        self.target.retry_set(self.snapshot.retry.clone());
    }
}

type CaptureHistoryCommentsFn = Arc<dyn Fn() -> Vec<PromptHistoryComment> + Send + Sync>;
type RestoreHistoryCommentsFn = Arc<dyn Fn(&[PromptHistoryComment]) + Send + Sync>;

struct ModelHistoryBridge {
    history: ComposerHistoryStore,
    capture_comments: CaptureHistoryCommentsFn,
    restore_comments: RestoreHistoryCommentsFn,
}

impl ComposerEditorHistory for ModelHistoryBridge {
    fn entries(&self, mode: ComposerInteractionMode) -> Vec<ComposerHistoryEntry> {
        self.history
            .entries(to_composer_mode(mode))
            .into_iter()
            .map(|entry| ComposerHistoryEntry {
                prompt: entry.prompt,
                metadata: serde_json::to_value(&entry.comments).ok(),
            })
            .collect()
    }

    fn add(&mut self, prompt: ComposerPrompt, mode: ComposerInteractionMode) {
        let cmode = to_composer_mode(mode);
        let comments = if cmode == ComposerMode::Shell {
            Vec::new()
        } else {
            (self.capture_comments)()
        };
        self.history.add(&prompt, cmode, &comments);
    }

    fn capture(&self) -> Option<Value> {
        serde_json::to_value((self.capture_comments)()).ok()
    }

    fn restore(&mut self, metadata: Option<Value>) {
        let items: Vec<PromptHistoryComment> = metadata
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        (self.restore_comments)(&items);
    }
}

/// Dependencies for [`create_composer_model`].
pub struct CreateComposerModelInput {
    pub adapter: ComposerAdapter,
    pub controls: ControlsAccessorFn,
    pub ready: BoolAccessorFn,
    pub directory: DirectoryAccessorFn,
    pub server_availability: ServerAvailabilityAccessorFn,
    pub queue: Option<ComposerQueue>,
    pub reasoning: Option<CreateComposerReasoningActionsInput>,
    pub voice: Option<ComposerVoice>,
    pub voice_busy: Option<BoolAccessorFn>,
    pub on_voice_toggle: Option<VoiceToggleFn>,
    pub comments: Arc<CommentsContext>,
    pub command: Arc<Mutex<CommandController>>,
    pub language: LanguageContext,
    pub history_host: Option<PersistencePlatformHost>,
    pub references: ReferencesAccessorFn,
    pub skills: SkillsAccessorFn,
    pub server_commands: ServerCommandsAccessorFn,
    pub opened_files: OpenedFilesAccessorFn,
    pub active_file: ActiveFileAccessorFn,
    pub search_files: SearchFilesFn,
    pub load_file: LoadFileFn,
    pub open_link: OpenLinkFn,
    pub open_image_preview: Option<ImagePreviewFn>,
    pub attachments: Option<Box<dyn ComposerAttachmentController>>,
    pub on_toast: Option<ToastCallbackFn>,
    pub is_narrow_viewport: Option<BoolAccessorFn>,
}

/// Headless composer model combining [`ComposerEditorModel`], [`ComposerSubmitController`],
/// controls, reasoning actions, and voice controller (`ComposerModel` in `composer/model.ts`).
pub struct ComposerModel {
    pub editor: ComposerEditorModel<ComposerTargetStore>,
    pub submission: ComposerSubmitController,
    pub history: ComposerHistoryStore,
    pub reasoning: Option<ComposerReasoningActions>,
    pub voice: Option<ComposerVoice>,
    controls: ControlsAccessorFn,
    adapter: ComposerAdapter,
    ready: BoolAccessorFn,
    queue: Option<ComposerQueue>,
    language: LanguageContext,
    server_availability: ServerAvailabilityAccessorFn,
    voice_busy: BoolAccessorFn,
    command: Arc<Mutex<CommandController>>,
    registration_id: Option<u64>,
    shared_mode: Arc<Mutex<ComposerMode>>,
}

impl ComposerModel {
    /// Current `model` controls slice matching `controller.model`.
    pub fn model(&self) -> crate::composer::adapter::ComposerModelControls {
        (self.controls)().model
    }

    pub fn controls(&self) -> ComposerControls {
        (self.controls)()
    }

    pub fn available(&self) -> bool {
        if (self.voice_busy)() {
            return false;
        }
        let avail = (self.server_availability)();
        !avail.is_extension || !avail.managed || avail.status == ServerConnectionStatus::Connected
    }

    pub fn mode(&self) -> ComposerMode {
        to_composer_mode(self.editor.state().mode)
    }

    /// Projects external draft mode changes into editor interaction state without clearing retry
    /// metadata (mirrors the `createEffect` watching `adapter.ready() ? prompt.mode.current()`).
    pub fn sync_external_mode(&mut self) {
        if !(self.ready)() {
            return;
        }
        let external = self.adapter.state().mode_current();
        if self.mode() == external {
            return;
        }
        let event = match external {
            ComposerMode::Shell => ComposerInteractionEvent::ModeShell,
            ComposerMode::Normal => ComposerInteractionEvent::ModeNormal,
        };
        let _ = self.editor.dispatch(event);
        if external == ComposerMode::Shell {
            let _ = self.editor.dispatch(ComposerInteractionEvent::PopoverClose);
        }
        *self.shared_mode.lock().unwrap() = self.mode();
    }

    pub fn attachments(&self) -> Vec<ContentPart> {
        self.adapter
            .state()
            .current()
            .into_iter()
            .filter(is_attachment)
            .collect()
    }

    pub fn comment_count(&self) -> usize {
        if self.mode() == ComposerMode::Shell {
            return 0;
        }
        self.adapter
            .state()
            .context_items()
            .into_iter()
            .filter(|entry| match entry {
                ContextEntry::File { item, .. } => item
                    .comment
                    .as_deref()
                    .is_some_and(|c| !c.trim().is_empty()),
                ContextEntry::Note { item, .. } => !item.comment.trim().is_empty(),
            })
            .count()
    }

    pub fn blank(&self) -> bool {
        let text: String = self
            .adapter
            .state()
            .current()
            .iter()
            .filter_map(part_content)
            .collect();
        text.trim().is_empty() && self.attachments().is_empty() && self.comment_count() == 0
    }

    pub fn stopping(&self) -> bool {
        self.adapter.working() && self.blank()
    }

    pub fn placeholder(&self) -> String {
        compute_placeholder(
            &self.language,
            self.mode(),
            self.adapter.working(),
            self.queue.as_ref().map(|q| (q.count)()).unwrap_or(0),
        )
    }

    /// Submits the current composer prompt (or confirms a queued edit) asynchronously.
    pub async fn submit(&self, options: ComposerSubmitOptions) {
        if !self.available() {
            return;
        }
        if let Some(ref queue) = self.queue {
            if (queue.undoing)() {
                return;
            }
            if (queue.editing)().is_some() {
                (queue.confirm_edit)(if options.alternate {
                    ComposerDelivery::Steer
                } else {
                    ComposerDelivery::Queue
                });
                return;
            }
        }
        self.submission.submit(options).await;
    }

    pub async fn stop(&self) {
        self.submission.stop().await;
    }

    pub fn dispatch(&mut self, event: ComposerInteractionEvent) -> bool {
        let handled = self.editor.dispatch(event);
        *self.shared_mode.lock().unwrap() = self.mode();
        handled
    }

    pub fn dispose(&mut self) {
        if let Some(id) = self.registration_id.take() {
            self.command.lock().unwrap().unregister(id);
        }
        if let Some(ref reasoning) = self.reasoning {
            reasoning.dispose();
        }
        if let Some(ref voice) = self.voice {
            voice.dispose();
        }
    }
}

fn compute_placeholder(
    language: &LanguageContext,
    mode: ComposerMode,
    working: bool,
    queue_count: usize,
) -> String {
    if mode == ComposerMode::Shell {
        let mut params = UiI18nParams::new();
        params.insert(
            "example".to_owned(),
            UiI18nParamValue::String("git status".to_owned()),
        );
        return language.t("prompt.placeholder.shell", Some(&params));
    }

    let mut params = UiI18nParams::new();
    params.insert("slash".to_owned(), UiI18nParamValue::String("/".to_owned()));
    params.insert("at".to_owned(), UiI18nParamValue::String("@".to_owned()));
    if working || queue_count > 0 {
        language.t("ui.promptInput.placeholder.followUp", Some(&params))
    } else {
        language.t("ui.promptInput.placeholder.normal", Some(&params))
    }
}

fn capture_history_comments(
    prompt: &ComposerStateTarget,
    comments: &CommentsContext,
) -> Vec<PromptHistoryComment> {
    let all = comments.all();
    let by_id: HashMap<String, LineComment> = all
        .into_iter()
        .map(|item| (format!("{}\n{}", item.file, item.id), item))
        .collect();

    prompt
        .context_items()
        .into_iter()
        .filter_map(|entry| {
            let ContextEntry::File { item, key } = entry else {
                return None;
            };
            let comment = item.comment.as_deref()?.trim().to_owned();
            if comment.is_empty() {
                return None;
            }
            let lookup_key = item
                .comment_id
                .as_ref()
                .map(|cid| format!("{}\n{cid}", item.path));
            let matched = lookup_key.as_deref().and_then(|k| by_id.get(k));
            let selection = matched.map(|c| c.selection).or_else(|| {
                item.selection.map(|sel| SelectedLineRange {
                    start: sel.start_line,
                    end: sel.end_line,
                    side: None,
                    end_side: None,
                })
            })?;
            let time = matched.map(|c| c.time).unwrap_or_else(now_ms);
            Some(PromptHistoryComment {
                id: item.comment_id.unwrap_or(key),
                path: item.path,
                selection,
                comment,
                time,
                origin: item.comment_origin,
                preview: item.preview,
            })
        })
        .collect()
}

fn restore_history_comments(
    prompt: &ComposerStateTarget,
    comments: &CommentsContext,
    items: &[PromptHistoryComment],
) {
    let line_comments: Vec<LineComment> = items
        .iter()
        .map(|item| LineComment {
            id: item.id.clone(),
            file: item.path.clone(),
            selection: item.selection,
            comment: item.comment.clone(),
            time: item.time,
        })
        .collect();
    comments.replace(&line_comments);

    // History records file comments only; notes stay with the draft while it is browsed.
    let mut next_context: Vec<ContextItem> = prompt
        .context_items()
        .into_iter()
        .filter_map(|entry| match entry {
            ContextEntry::Note { item, .. } => Some(ContextItem::Note(NoteContextItem { ..item })),
            ContextEntry::File { .. } => None,
        })
        .collect();

    for item in items {
        next_context.push(ContextItem::File(FileContextItem {
            path: item.path.clone(),
            selection: Some(selection_from_lines(&item.selection)),
            comment: Some(item.comment.clone()),
            comment_id: Some(item.id.clone()),
            comment_origin: item.origin,
            preview: item.preview.clone(),
            name: None,
            description: None,
        }));
    }
    prompt.context_replace_comments(next_context);
}

fn build_slash_commands(
    directory: &str,
    server_commands: &ServerCommandsAccessorFn,
    command: &Arc<Mutex<CommandController>>,
) -> Vec<ComposerSlashEntry> {
    let mut out = Vec::new();
    if let Some(custom) = server_commands(directory) {
        for item in custom {
            out.push(ComposerSlashEntry {
                id: format!("custom.{}", item.name),
                trigger: item.name.clone(),
                title: item.name,
                description: item.description,
                arguments: false,
                kind: ClientSlashCommandType::Custom,
            });
        }
    }

    let options = command.lock().unwrap().options();
    for item in options {
        if item.disabled.unwrap_or(false) || item.id.starts_with("suggested.") {
            continue;
        }
        let Some(slash) = item.slash else {
            continue;
        };
        out.push(ComposerSlashEntry {
            id: item.id,
            trigger: slash,
            title: item.title,
            description: item.description,
            arguments: item.slash_arguments.unwrap_or(false),
            kind: ClientSlashCommandType::Builtin,
        });
    }
    out
}

fn build_context_suggestions(
    directory: &str,
    references_fn: &ReferencesAccessorFn,
    skills_fn: &SkillsAccessorFn,
    controls: &ComposerControls,
    opened_files: &[String],
    active_file: Option<&str>,
) -> Vec<ComposerSuggestion> {
    let mut out = Vec::new();

    for reference in references_fn(directory) {
        if reference.hidden {
            continue;
        }
        let label = format!("@{}", reference.name);
        let desc = reference
            .description
            .clone()
            .unwrap_or_else(|| reference_description(&reference).to_owned());
        out.push(ComposerSuggestion {
            id: format!("reference:{}", reference.name),
            kind: ComposerSuggestionKind::Reference,
            label: label.clone(),
            title: None,
            trigger: None,
            description: Some(desc),
            path: Some(reference.path.clone()),
            keybind: None,
            recent: None,
            mention: Some(ComposerSuggestionMention::File(Box::new(
                FileAttachmentPart {
                    content: label,
                    start: 0.0,
                    end: 0.0,
                    path: reference.path,
                    selection: None,
                    mime: Some("application/x-directory".to_owned()),
                    filename: Some(reference.name),
                    description: None,
                    url: None,
                    source: None,
                },
            ))),
        });
    }

    for skill_item in skills_fn(directory) {
        let label = format!("@{}", skill_item.id);
        out.push(ComposerSuggestion {
            id: format!("skill:{}", skill_item.id),
            kind: ComposerSuggestionKind::Skill,
            label: label.clone(),
            title: None,
            trigger: None,
            description: skill_item.description,
            path: None,
            keybind: None,
            recent: None,
            mention: Some(ComposerSuggestionMention::Skill(SkillPart {
                id: skill::ID(skill_item.id),
                name: skill::Name(skill_item.name),
                content: label,
                start: 0.0,
                end: 0.0,
            })),
        });
    }

    for agent in &controls.agents.available {
        if agent.hidden.unwrap_or(false) || agent.mode == "primary" {
            continue;
        }
        let label = format!("@{}", agent.name);
        out.push(ComposerSuggestion {
            id: format!("agent:{}", agent.name),
            kind: ComposerSuggestionKind::Agent,
            label: label.clone(),
            title: None,
            trigger: None,
            description: None,
            path: None,
            keybind: None,
            recent: None,
            mention: Some(ComposerSuggestionMention::Agent(AgentPart {
                name: agent.name.clone(),
                content: label,
                start: 0.0,
                end: 0.0,
            })),
        });
    }

    let mut recent_paths = Vec::with_capacity(opened_files.len() + 1);
    if let Some(active) = active_file {
        recent_paths.push(active.to_owned());
    }
    for path in opened_files {
        if active_file != Some(path.as_str()) {
            recent_paths.push(path.clone());
        }
    }

    for path in recent_paths {
        let label = path.clone();
        out.push(ComposerSuggestion {
            id: format!("file:{path}"),
            kind: ComposerSuggestionKind::File,
            label,
            title: None,
            trigger: None,
            description: None,
            path: Some(path.clone()),
            keybind: None,
            recent: Some(true),
            mention: Some(ComposerSuggestionMention::File(Box::new(
                FileAttachmentPart {
                    content: format!("@{path}"),
                    start: 0.0,
                    end: 0.0,
                    path,
                    selection: None,
                    mime: None,
                    filename: None,
                    description: None,
                    url: None,
                    source: None,
                },
            ))),
        });
    }

    out
}

/// Builds a [`ComposerModel`] mirroring `createComposerModel` in `composer/model.ts`.
pub fn create_composer_model(input: CreateComposerModelInput) -> ComposerModel {
    let prompt = input.adapter.state().clone();
    let initial_mode = prompt.mode_current();
    let shared_mode = Arc::new(Mutex::new(initial_mode));
    let history = create_composer_history(input.history_host.as_ref());

    let toast_fn: ToastCallbackFn = input.on_toast.unwrap_or_else(|| {
        Arc::new(|opts| {
            show_toast(opts);
        })
    });

    let voice_busy: BoolAccessorFn = input.voice_busy.unwrap_or_else(|| Arc::new(|| false));
    let server_avail = Arc::clone(&input.server_availability);
    let voice_busy_for_avail = Arc::clone(&voice_busy);
    let available_fn: BoolAccessorFn = Arc::new(move || {
        if voice_busy_for_avail() {
            return false;
        }
        let avail = server_avail();
        !avail.is_extension || !avail.managed || avail.status == ServerConnectionStatus::Connected
    });

    let comments_capture_prompt = prompt.clone();
    let comments_capture_ctx = Arc::clone(&input.comments);
    let capture_comments_fn: CaptureHistoryCommentsFn =
        Arc::new(move || capture_history_comments(&comments_capture_prompt, &comments_capture_ctx));

    let comments_restore_prompt = prompt.clone();
    let comments_restore_ctx = Arc::clone(&input.comments);
    let restore_comments_fn: RestoreHistoryCommentsFn = Arc::new(move |items| {
        restore_history_comments(&comments_restore_prompt, &comments_restore_ctx, items);
    });

    let dir_for_cmds = Arc::clone(&input.directory);
    let srv_cmds_for_list = Arc::clone(&input.server_commands);
    let cmd_for_list = Arc::clone(&input.command);
    let commands_suggestions = Arc::new(move || {
        let dir = dir_for_cmds();
        let slash = build_slash_commands(&dir, &srv_cmds_for_list, &cmd_for_list);
        let cmd_guard = cmd_for_list.lock().unwrap();
        slash
            .into_iter()
            .map(|item| ComposerSuggestion {
                keybind: Some(cmd_guard.keybind_parts(&item.id)),
                label: format!("/{}", item.trigger),
                id: item.id,
                kind: ComposerSuggestionKind::Command,
                title: Some(item.title),
                trigger: Some(item.trigger),
                description: item.description,
                path: None,
                recent: None,
                mention: None,
            })
            .collect()
    });

    let dir_for_ctx = Arc::clone(&input.directory);
    let refs_for_ctx = Arc::clone(&input.references);
    let skills_for_ctx = Arc::clone(&input.skills);
    let controls_for_ctx = Arc::clone(&input.controls);
    let opened_for_ctx = Arc::clone(&input.opened_files);
    let active_for_ctx = Arc::clone(&input.active_file);
    let context_suggestions = Arc::new(move || {
        let dir = dir_for_ctx();
        let controls = controls_for_ctx();
        let opened = opened_for_ctx();
        let active = active_for_ctx();
        build_context_suggestions(
            &dir,
            &refs_for_ctx,
            &skills_for_ctx,
            &controls,
            &opened,
            active.as_deref(),
        )
    });

    let mode_for_submit = Arc::clone(&shared_mode);
    let dir_for_submit = Arc::clone(&input.directory);
    let srv_cmds_for_submit = Arc::clone(&input.server_commands);
    let hist_add = history.clone();
    let capture_for_hist_add = Arc::clone(&capture_comments_fn);
    let hist_remove = history.clone();
    let mode_set_ref = Arc::clone(&shared_mode);
    let prompt_for_mode = prompt.clone();
    let queue_for_delivery = input.queue.clone();
    let toast_missing = Arc::clone(&toast_fn);
    let lang_missing = input.language.clone();
    let toast_unqueueable = Arc::clone(&toast_fn);
    let lang_unqueueable = input.language.clone();
    let toast_failed = Arc::clone(&toast_fn);
    let lang_failed = input.language.clone();
    let comments_clear_ctx = Arc::clone(&input.comments);
    let dir_for_client_cmd = Arc::clone(&input.directory);
    let srv_cmds_for_client = Arc::clone(&input.server_commands);
    let cmd_for_client = Arc::clone(&input.command);

    let submission = create_composer_submit(ComposerSubmitInput {
        adapter: input.adapter.clone(),
        mode: Arc::new(move || *mode_for_submit.lock().unwrap()),
        commands: Arc::new(move || {
            let dir = dir_for_submit();
            srv_cmds_for_submit(&dir).map(|items| {
                items
                    .into_iter()
                    .map(|c| ComposerCommandInfo { name: c.name })
                    .collect()
            })
        }),
        queue_scroll: Arc::new(|| {}),
        add_to_history: Arc::new(move |value, mode| {
            let comments = if mode == ComposerMode::Shell {
                Vec::new()
            } else {
                capture_for_hist_add()
            };
            hist_add.add(value, mode, &comments);
        }),
        remove_from_history: Arc::new(move |value, mode, comments| {
            let effective: &[PromptHistoryComment] =
                if mode == ComposerMode::Shell { &[] } else { comments };
            hist_remove.remove(value, mode, effective);
        }),
        reset_history: Arc::new(|| {}),
        set_mode: Arc::new(move |next| {
            *mode_set_ref.lock().unwrap() = next;
            prompt_for_mode.mode_set(next);
        }),
        close_popover: Arc::new(|| {}),
        delivery: Some(Arc::new(move |alternate| {
            let Some(ref queue) = queue_for_delivery else {
                return ComposerDelivery::Steer;
            };
            if alternate {
                (queue.alternate)().unwrap_or(ComposerDelivery::Steer)
            } else {
                (queue.delivery)()
            }
        })),
        client_command: Some(Arc::new(move |text| {
            let dir = dir_for_client_cmd();
            let slash_entries = build_slash_commands(&dir, &srv_cmds_for_client, &cmd_for_client);
            let candidates: Vec<ClientSlashCommand> = slash_entries
                .into_iter()
                .map(|e| ClientSlashCommand {
                    id: e.id,
                    trigger: e.trigger,
                    arguments: e.arguments,
                    kind: e.kind,
                })
                .collect();
            let parsed = parse_client_slash_command(&candidates, text)?;
            let cmd = Arc::clone(&cmd_for_client);
            Some(Box::new(move || -> BoxFuture<Result<(), String>> {
                Box::pin(async move {
                    cmd.lock().unwrap().trigger(
                        &parsed.id,
                        Some(CommandSource::Slash),
                        Some(&parsed.input),
                    );
                    Ok(())
                })
            }))
        })),
        notify: ComposerSubmitNotify {
            missing_selection: Arc::new(move || {
                toast_missing(AppToastOptions {
                    title: Some(lang_missing.t("prompt.toast.modelAgentRequired.title", None)),
                    description: Some(
                        lang_missing.t("prompt.toast.modelAgentRequired.description", None),
                    ),
                    ..AppToastOptions::default()
                });
            }),
            unqueueable: Arc::new(move || {
                toast_unqueueable(AppToastOptions {
                    title: Some(lang_unqueueable.t("prompt.toast.unqueueable.title", None)),
                    ..AppToastOptions::default()
                });
            }),
            failed: Arc::new(move |kind, error| {
                let title = lang_failed.t(send_failed_title_key(kind), None);
                let fallback = lang_failed.t("common.requestFailed", None);
                let description = if kind == SubmitErrorKind::Command {
                    format_server_error(&ServerErrorValue::Text(error), None, Some(&fallback))
                } else {
                    let parsed = serde_json::from_str::<Value>(&error)
                        .unwrap_or_else(|_| serde_json::json!({ "message": error }));
                    composer_error_message(&lang_failed, &parsed)
                };
                toast_failed(AppToastOptions {
                    variant: Some(ToastVariant::Error),
                    title: Some(title),
                    description: Some(description),
                    ..AppToastOptions::default()
                });
            }),
        },
        comments: ComposerSubmitComments {
            capture: Arc::clone(&capture_comments_fn),
            clear: Arc::new(move || comments_clear_ctx.clear()),
            restore: Arc::clone(&restore_comments_fn),
        },
        is_narrow_viewport: input.is_narrow_viewport.unwrap_or_else(|| Arc::new(|| false)),
        blur_editor: Arc::new(|| {}),
        focus_editor_at: Arc::new(|_| {}),
    });

    // Build view controls for ComposerEditorModel.
    let lang_ph = input.language.clone();
    let mode_ph = Arc::clone(&shared_mode);
    let adapter_ph = input.adapter.clone();
    let queue_ph = input.queue.clone();
    let placeholder_fn = Arc::new(move || {
        compute_placeholder(
            &lang_ph,
            *mode_ph.lock().unwrap(),
            adapter_ph.working(),
            queue_ph.as_ref().map(|q| (q.count)()).unwrap_or(0),
        )
    });

    let initial_controls = (input.controls)();
    let agent_control =
        if initial_controls.agents.visible && initial_controls.agents.options.len() > 1 {
            let ctrl_opts = Arc::clone(&input.controls);
            let ctrl_curr = Arc::clone(&input.controls);
            let ctrl_sel = Arc::clone(&input.controls);
            let cmd_kb = Arc::clone(&input.command);
            let cmd_match = Arc::clone(&input.command);
            let cmd_cycle = Arc::clone(&input.command);
            Some(ComposerAgentControl {
                select: ComposerSelectControl {
                    options: Arc::new(move || {
                        let c = ctrl_opts();
                        c.agents
                            .options
                            .iter()
                            .map(|name| ComposerOption {
                                id: name.clone(),
                                label: name.clone(),
                                provider_id: None,
                                color: Some((c.agents.color)(name)),
                            })
                            .collect()
                    }),
                    current: Arc::new(move || ctrl_curr().agents.current),
                    on_select: Arc::new(move |value| {
                        (ctrl_sel().agents.select)(Some(value));
                    }),
                    keybind: Some(Arc::new(move || {
                        cmd_kb.lock().unwrap().keybind_parts("agent.cycle")
                    })),
                },
                cycles: Arc::new(move |event: &ComposerKeyEvent| {
                    let kb_event = KeyboardEvent {
                        key: event.key.clone(),
                        code: String::new(),
                        ctrl_key: event.ctrl_key,
                        meta_key: event.meta_key,
                        shift_key: event.shift_key,
                        alt_key: event.alt_key,
                        editable_target: true,
                        default_prevented: event.default_prevented,
                    };
                    cmd_match.lock().unwrap().matches("agent.cycle", &kb_event)
                }),
                cycle: Arc::new(move || {
                    cmd_cycle.lock().unwrap().trigger(
                        "agent.cycle",
                        Some(CommandSource::Keybind),
                        None,
                    );
                }),
            })
        } else {
            None
        };

    let ctrl_var_opts = Arc::clone(&input.controls);
    let ctrl_var_curr = Arc::clone(&input.controls);
    let ctrl_var_sel = Arc::clone(&input.controls);
    let cmd_var_kb = Arc::clone(&input.command);
    let variant_control = ComposerSelectControl {
        options: Arc::new(move || {
            let mut list = vec![ComposerOption {
                id: "default".to_owned(),
                label: "default".to_owned(),
                provider_id: None,
                color: None,
            }];
            for v in (ctrl_var_opts().model.selection.variant.list)() {
                list.push(ComposerOption {
                    id: v.clone(),
                    label: v,
                    provider_id: None,
                    color: None,
                });
            }
            list
        }),
        current: Arc::new(move || {
            (ctrl_var_curr().model.selection.variant.current)()
                .unwrap_or_else(|| "default".to_owned())
        }),
        on_select: Arc::new(move |value| {
            let next = if value == "default" {
                None
            } else {
                Some(value)
            };
            (ctrl_var_sel().model.selection.variant.set)(next);
        }),
        keybind: Some(Arc::new(move || {
            cmd_var_kb
                .lock()
                .unwrap()
                .keybind_parts("model.variant.cycle")
        })),
    };

    let adapter_stopping = input.adapter.clone();
    let mode_stopping = Arc::clone(&shared_mode);
    let stopping_fn: BoolAccessorFn = Arc::new(move || {
        if !adapter_stopping.working() {
            return false;
        }
        let prompt_parts = adapter_stopping.state().current();
        let text: String = prompt_parts.iter().filter_map(part_content).collect();
        let has_attachments = prompt_parts.iter().any(is_attachment);
        let comment_count = if *mode_stopping.lock().unwrap() == ComposerMode::Shell {
            0
        } else {
            adapter_stopping
                .state()
                .context_items()
                .into_iter()
                .filter(|entry| match entry {
                    ContextEntry::File { item, .. } => item
                        .comment
                        .as_deref()
                        .is_some_and(|c| !c.trim().is_empty()),
                    ContextEntry::Note { item, .. } => !item.comment.trim().is_empty(),
                })
                .count()
        };
        text.trim().is_empty() && !has_attachments && comment_count == 0
    });

    let avail_submit = Arc::clone(&available_fn);
    let queue_submit = input.queue.clone();
    let sub_submit = submission.clone();
    let sub_stop = submission.clone();
    let adapter_working = input.adapter.clone();

    let submit_view = ComposerSubmitView {
        available: Some(Arc::clone(&available_fn)),
        stopping: stopping_fn,
        working: Some(Arc::new(move || adapter_working.working())),
        queue: input.queue.as_ref().map(|q| ComposerQueueControl {
            editing: Arc::clone(&q.editing),
            cancel_edit: Arc::clone(&q.cancel_edit),
        }),
        on_submit: Arc::new(move |opts: SubmitOptions| {
            if !avail_submit() {
                return;
            }
            if let Some(ref queue) = queue_submit {
                if (queue.undoing)() {
                    return;
                }
                if (queue.editing)().is_some() {
                    (queue.confirm_edit)(if opts.alternate {
                        ComposerDelivery::Steer
                    } else {
                        ComposerDelivery::Queue
                    });
                    return;
                }
            }
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                let s = sub_submit.clone();
                handle.spawn(async move {
                    s.submit(ComposerSubmitOptions {
                        alternate: opts.alternate,
                    })
                    .await;
                });
            }
        }),
        on_stop: Arc::new(move || {
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                let s = sub_stop.clone();
                handle.spawn(async move {
                    s.stop().await;
                });
            }
        }),
    };

    let search_files = Arc::clone(&input.search_files);
    let comments_remove_ctx = Arc::clone(&input.comments);
    let open_link = Arc::clone(&input.open_link);
    let load_file = Arc::clone(&input.load_file);
    let comments_open_ctx = Arc::clone(&input.comments);
    let prompt_open_ctx = prompt.clone();
    let preview_cb = input.open_image_preview.clone();
    let dir_for_select = Arc::clone(&input.directory);
    let srv_cmds_for_select = Arc::clone(&input.server_commands);
    let cmd_for_select = Arc::clone(&input.command);

    let editor = create_composer_editor(ComposerEditorInput {
        store: ComposerTargetStore::new(prompt.clone()),
        state: Some(create_composer_editor_state(to_interaction_mode(
            initial_mode,
        ))),
        history: Some(Box::new(ModelHistoryBridge {
            history: history.clone(),
            capture_comments: Arc::clone(&capture_comments_fn),
            restore_comments: Arc::clone(&restore_comments_fn),
        })),
        commands: commands_suggestions,
        context: context_suggestions,
        search_context_files: Arc::new(move |query| {
            search_files(query)
                .into_iter()
                .map(|path| ComposerSuggestion {
                    id: format!("file:{path}"),
                    kind: ComposerSuggestionKind::File,
                    label: path.clone(),
                    title: None,
                    trigger: None,
                    description: None,
                    path: Some(path.clone()),
                    keybind: None,
                    recent: None,
                    mention: Some(ComposerSuggestionMention::File(Box::new(
                        FileAttachmentPart {
                            content: format!("@{path}"),
                            start: 0.0,
                            end: 0.0,
                            path,
                            selection: None,
                            mime: None,
                            filename: None,
                            description: None,
                            url: None,
                            source: None,
                        },
                    ))),
                })
                .collect()
        }),
        open_attachment: preview_cb.map(|preview| {
            let cb: AttachmentCallback = Arc::new(move |attachment: &ComposerAttachment| {
                let ComposerAttachment::Image(img) = attachment else {
                    return;
                };
                if let Ok(handle) = tokio::runtime::Handle::try_current() {
                    let blob_id = img.blob.id.clone();
                    let blob_url = img.blob.url.clone();
                    let alt = img.filename.clone();
                    let preview_fn = Arc::clone(&preview);
                    handle.spawn(async move {
                        if let Some(src) = resolve_blob_url(&blob_id, Some(&blob_url)).await {
                            preview_fn(src, alt);
                        }
                    });
                }
            });
            cb
        }),
        open_context: Some(Arc::new(move |key: &str| {
            let item = prompt_open_ctx.context_items().into_iter().find(|entry| {
                match entry {
                    ContextEntry::File { key: k, .. } | ContextEntry::Note { key: k, .. } => {
                        k == key
                    }
                }
            });
            match item {
                Some(ContextEntry::Note { item, .. }) => {
                    let href = item.live.as_ref().and_then(|l| l.href.as_ref()).or(item.href.as_ref());
                    if let Some(href) = href {
                        open_link(ComposerLinkRequest {
                            href: href.clone(),
                            origin: Some(item.origin),
                            exact: false,
                            background: false,
                        });
                    }
                }
                Some(ContextEntry::File { item, .. }) => {
                    open_comment(&item, &open_link, &load_file, &comments_open_ctx);
                }
                None => {}
            }
        })),
        on_context_remove: Some(Arc::new(move |entry: &ContextEntry| {
            if let ContextEntry::File { item, .. } = entry
                && let Some(ref comment_id) = item.comment_id
            {
                comments_remove_ctx.remove(&item.path, comment_id);
            }
        })),
        on_suggestion_select: Some(Arc::new(move |item: &ComposerSuggestion| {
            if item.kind != ComposerSuggestionKind::Command {
                return None;
            }
            let dir = dir_for_select();
            let slash = build_slash_commands(&dir, &srv_cmds_for_select, &cmd_for_select);
            let selected = slash.into_iter().find(|entry| entry.id == item.id)?;
            if selected.kind == ClientSlashCommandType::Custom || selected.arguments {
                return None;
            }
            let cmd = Arc::clone(&cmd_for_select);
            let id = selected.id;
            Some(Box::new(move || {
                cmd.lock()
                    .unwrap()
                    .trigger(&id, Some(CommandSource::Slash), None);
            }))
        })),
        view: ComposerEditorView {
            draft_only: false,
            placeholder: Some(placeholder_fn),
            add: None,
            agent: agent_control,
            variant: Some(variant_control),
            submit: submit_view,
            shell: None,
        },
        attachments: input.attachments,
    });

    let reasoning = input.reasoning.map(create_composer_reasoning_actions);

    // Register composer-editor commands matching `command.register("composer-editor", ...)`.
    let mode_cmd = Arc::clone(&shared_mode);
    let lang_cmd = input.language.clone();
    let voice_toggle = input.on_voice_toggle;
    let prompt_shell = prompt.clone();
    let mode_shell = Arc::clone(&shared_mode);
    let prompt_normal = prompt;
    let mode_normal = Arc::clone(&shared_mode);

    let reg_id = input.command.lock().unwrap().register(
        Some("composer-editor".to_owned()),
        Arc::new(move || {
            let current_mode = *mode_cmd.lock().unwrap();
            let toggle_cb = voice_toggle.clone();
            let p_shell = prompt_shell.clone();
            let m_shell = Arc::clone(&mode_shell);
            let p_normal = prompt_normal.clone();
            let m_normal = Arc::clone(&mode_normal);

            vec![
                CommandOption {
                    id: "prompt.voice".to_owned(),
                    title: lang_cmd.t("voice.start", None),
                    category: Some(lang_cmd.t("command.category.session", None)),
                    keybind: Some("mod+shift+m".to_owned()),
                    editable: Some(true),
                    disabled: Some(current_mode != ComposerMode::Normal),
                    on_select: Some(Arc::new(move |_, _| {
                        if let Some(ref toggle) = toggle_cb {
                            toggle();
                        }
                    })),
                    ..CommandOption::default()
                },
                CommandOption {
                    id: "file.attach".to_owned(),
                    title: lang_cmd.t("prompt.action.attachFile", None),
                    category: Some(lang_cmd.t("command.category.file", None)),
                    keybind: Some("mod+u".to_owned()),
                    editable: Some(true),
                    disabled: Some(current_mode != ComposerMode::Normal),
                    ..CommandOption::default()
                },
                CommandOption {
                    id: "prompt.mode.shell".to_owned(),
                    title: lang_cmd.t("command.prompt.mode.shell", None),
                    category: Some(lang_cmd.t("command.category.session", None)),
                    keybind: Some("mod+shift+x".to_owned()),
                    disabled: Some(current_mode == ComposerMode::Shell),
                    on_select: Some(Arc::new(move |_, _| {
                        *m_shell.lock().unwrap() = ComposerMode::Shell;
                        p_shell.mode_set(ComposerMode::Shell);
                    })),
                    ..CommandOption::default()
                },
                CommandOption {
                    id: "prompt.mode.normal".to_owned(),
                    title: lang_cmd.t("command.prompt.mode.normal", None),
                    category: Some(lang_cmd.t("command.category.session", None)),
                    keybind: Some("mod+shift+e".to_owned()),
                    disabled: Some(current_mode == ComposerMode::Normal),
                    on_select: Some(Arc::new(move |_, _| {
                        *m_normal.lock().unwrap() = ComposerMode::Normal;
                        p_normal.mode_set(ComposerMode::Normal);
                    })),
                    ..CommandOption::default()
                },
            ]
        }),
    );

    ComposerModel {
        editor,
        submission,
        history,
        reasoning,
        voice: input.voice,
        controls: input.controls,
        adapter: input.adapter,
        ready: input.ready,
        queue: input.queue,
        language: input.language,
        server_availability: input.server_availability,
        voice_busy,
        command: input.command,
        registration_id: Some(reg_id),
        shared_mode,
    }
}

/// Convenience helper checking whether the editor popover is currently open.
pub fn is_popover_open(model: &ComposerModel) -> bool {
    !matches!(model.editor.state().popover, ComposerPopoverState::Closed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::adapter::{
        ComposerAgentControls, ComposerAgentInfo, ComposerModelControls, ComposerModelSelection,
        ComposerSelectedModel, ComposerVariantSelection, ModelCapabilities,
        ModelInputCapabilities,
    };
    use crate::composer::comments::NewLineComment;
    use crate::composer::schema::{LiveNote, TextPart};
    use crate::composer::submit::{
        ActiveComposerAdapter, ComposerControlsSnapshot, ComposerSession, SelectedModelInfo,
        create_memory_composer_state,
    };
    use crate::runtime::server::scope::ServerScope;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn test_language() -> LanguageContext {
        let lang = LanguageContext::default();
        lang.insert_messages([
            ("common.requestFailed", "Request failed"),
            ("prompt.placeholder.shell", "Run shell command ({{example}})"),
            (
                "ui.promptInput.placeholder.normal",
                "Ask anything ({{slash}} or {{at}})",
            ),
            (
                "ui.promptInput.placeholder.followUp",
                "Send follow-up ({{slash}} or {{at}})",
            ),
            ("voice.start", "Start voice"),
            ("prompt.action.attachFile", "Attach file"),
            ("command.prompt.mode.shell", "Shell mode"),
            ("command.prompt.mode.normal", "Normal mode"),
            ("command.category.session", "Session"),
            ("command.category.file", "File"),
        ]);
        lang
    }

    fn test_controls() -> ComposerControls {
        ComposerControls {
            agents: ComposerAgentControls {
                available: vec![
                    ComposerAgentInfo {
                        name: "build".to_owned(),
                        hidden: None,
                        mode: "primary".to_owned(),
                    },
                    ComposerAgentInfo {
                        name: "plan".to_owned(),
                        hidden: None,
                        mode: "primary".to_owned(),
                    },
                    ComposerAgentInfo {
                        name: "explore".to_owned(),
                        hidden: None,
                        mode: "subagent".to_owned(),
                    },
                ],
                options: vec!["build".to_owned(), "plan".to_owned()],
                color: Arc::new(|_| "var(--reddb-color-series-1)".to_owned()),
                current: "build".to_owned(),
                visible: true,
                select: Arc::new(|_| {}),
            },
            model: ComposerModelControls {
                selection: ComposerModelSelection {
                    ready: Arc::new(|| true),
                    current: Arc::new(|| {
                        Some(ComposerSelectedModel {
                            id: "claude-4".to_owned(),
                            provider_id: "anthropic".to_owned(),
                            connection: None,
                            capabilities: ModelCapabilities {
                                input: ModelInputCapabilities {
                                    image: true,
                                    pdf: true,
                                },
                            },
                        })
                    }),
                    variant: ComposerVariantSelection {
                        current: Arc::new(|| Some("high".to_owned())),
                        list: Arc::new(|| vec!["low".to_owned(), "high".to_owned()]),
                        set: Arc::new(|_| {}),
                    },
                    track_session_commit: None,
                },
                paid: true,
                loading: false,
            },
        }
    }

    fn test_adapter(state: ComposerStateTarget, working: Arc<Mutex<bool>>) -> ComposerAdapter {
        let w = Arc::clone(&working);
        ComposerAdapter::ActiveSession(ActiveComposerAdapter {
            state,
            controls: Arc::new(|| ComposerControlsSnapshot {
                agent_current: Some("build".to_owned()),
                model_current: Some(SelectedModelInfo {
                    id: "claude-4".to_owned(),
                    provider_id: "anthropic".to_owned(),
                    connection: None,
                }),
                variant_current: Some("high".to_owned()),
                model_loading: false,
                track_session_commit: None,
            }),
            working: Arc::new(move || *w.lock().unwrap()),
            session: Arc::new(|| ComposerSession {
                id: "ses_1".to_owned(),
                directory: "/repo".to_owned(),
                handoff: None,
                switch_agent: Arc::new(|_| Box::pin(async { Ok(()) })),
                switch_model: Arc::new(|_| Box::pin(async { Ok(()) })),
                shell: Arc::new(|_| Box::pin(async { Ok(()) })),
                command: Arc::new(|_| Box::pin(async { Ok(()) })),
                revert_commit: Arc::new(|_| Box::pin(async { Ok(()) })),
                file_list: Arc::new(|_| Box::pin(async { Ok(Vec::new()) })),
                prompt: Arc::new(|_| Box::pin(async { Ok(()) })),
                set_status: Arc::new(|_, _| {}),
                current: Arc::new(|| None),
                admitted: Arc::new(|_| false),
            }),
            interrupt: Arc::new(|_| Box::pin(async {})),
            submitted: Arc::new(|| {}),
        })
    }

    #[test]
    fn composer_error_message_extracts_message_or_data_message_with_fallback() {
        let lang = test_language();
        assert_eq!(
            composer_error_message(&lang, &json!({ "message": "Direct error" })),
            "Direct error"
        );
        assert_eq!(
            composer_error_message(&lang, &json!({ "data": { "message": "Nested detail" } })),
            "Nested detail"
        );
        assert_eq!(
            composer_error_message(&lang, &json!({ "data": { "message": "" } })),
            "Request failed"
        );
        assert_eq!(composer_error_message(&lang, &json!(42)), "Request failed");
    }

    #[tokio::test]
    async fn builds_suggestions_commands_placeholders_availability_and_queue_confirmation() {
        let target = create_memory_composer_state(None);
        let working = Arc::new(Mutex::new(false));
        let adapter = test_adapter(target.clone(), Arc::clone(&working));
        let comments = Arc::new(CommentsContext::new(ServerScope::local()));
        comments.set_route("/repo", Some("ses_1".to_owned()));
        let command = Arc::new(Mutex::new(CommandController::new()));

        let triggered_btw = Arc::new(Mutex::new(Vec::<String>::new()));
        let btw_cb = Arc::clone(&triggered_btw);
        command.lock().unwrap().register(
            Some("test-builtin".to_owned()),
            Arc::new(move || {
                let btw_cb = Arc::clone(&btw_cb);
                vec![
                    CommandOption {
                        id: "btw.ask".to_owned(),
                        title: "Ask BTW".to_owned(),
                        slash: Some("btw".to_owned()),
                        slash_arguments: Some(true),
                        on_select: Some(Arc::new(move |_, input| {
                            btw_cb
                                .lock()
                                .unwrap()
                                .push(input.unwrap_or_default().to_owned());
                        })),
                        ..CommandOption::default()
                    },
                    CommandOption {
                        id: "model.choose".to_owned(),
                        title: "Choose model".to_owned(),
                        slash: Some("model".to_owned()),
                        ..CommandOption::default()
                    },
                ]
            }),
        );

        let avail = Arc::new(Mutex::new(ComposerServerAvailability::default()));
        let avail_ref = Arc::clone(&avail);
        let confirmed_delivery = Arc::new(Mutex::new(Vec::<ComposerDelivery>::new()));
        let confirmed_cb = Arc::clone(&confirmed_delivery);
        let editing = Arc::new(Mutex::new(None::<String>));
        let editing_ref = Arc::clone(&editing);
        let opened_links = Arc::new(Mutex::new(Vec::<ComposerLinkRequest>::new()));
        let links_cb = Arc::clone(&opened_links);
        let loaded_files = Arc::new(Mutex::new(Vec::<String>::new()));
        let load_cb = Arc::clone(&loaded_files);
        let voice_toggles = Arc::new(AtomicUsize::new(0));
        let vt_cb = Arc::clone(&voice_toggles);

        let queue = ComposerQueue {
            count: Arc::new(|| 0),
            undoing: Arc::new(|| false),
            delivery: Arc::new(|| ComposerDelivery::Queue),
            alternate: Arc::new(|| Some(ComposerDelivery::Steer)),
            editing: Arc::new(move || editing_ref.lock().unwrap().clone()),
            confirm_edit: Arc::new(move |delivery| {
                confirmed_cb.lock().unwrap().push(delivery);
            }),
            cancel_edit: Arc::new(|| {}),
            edit_first: Arc::new(|| false),
        };

        let mut model = create_composer_model(CreateComposerModelInput {
            adapter,
            controls: Arc::new(test_controls),
            ready: Arc::new(|| true),
            directory: Arc::new(|| "/repo".to_owned()),
            server_availability: Arc::new(move || *avail_ref.lock().unwrap()),
            queue: Some(queue),
            reasoning: None,
            voice: None,
            voice_busy: None,
            on_voice_toggle: Some(Arc::new(move || {
                vt_cb.fetch_add(1, Ordering::SeqCst);
            })),
            comments: Arc::clone(&comments),
            command: Arc::clone(&command),
            language: test_language(),
            history_host: None,
            references: Arc::new(|_| {
                vec![ComposerReferenceInfo {
                    name: "docs".to_owned(),
                    path: "/refs/docs".to_owned(),
                    hidden: false,
                    description: None,
                    source: ComposerReferenceSource::Git {
                        repository: "https://example.com/docs.git".to_owned(),
                    },
                }]
            }),
            skills: Arc::new(|_| {
                vec![ComposerSkillInfo {
                    id: "rust".to_owned(),
                    name: "Rust".to_owned(),
                    description: Some("Rust skill".to_owned()),
                }]
            }),
            server_commands: Arc::new(|_| {
                Some(vec![ComposerSlashServerCommand {
                    name: "deploy".to_owned(),
                    description: Some("Deploy service".to_owned()),
                }])
            }),
            opened_files: Arc::new(|| vec!["src/a.rs".to_owned(), "src/b.rs".to_owned()]),
            active_file: Arc::new(|| Some("src/b.rs".to_owned())),
            search_files: Arc::new(|_| Vec::new()),
            load_file: Arc::new(move |path| {
                load_cb.lock().unwrap().push(path.to_owned());
            }),
            open_link: Arc::new(move |req| {
                links_cb.lock().unwrap().push(req);
            }),
            open_image_preview: None,
            attachments: None,
            on_toast: Some(Arc::new(|_| {})),
            is_narrow_viewport: None,
        });

        // Availability respects managed extension connection status.
        assert!(model.available());
        *avail.lock().unwrap() = ComposerServerAvailability {
            is_extension: true,
            managed: true,
            status: ServerConnectionStatus::Reconnecting,
        };
        assert!(!model.available());
        *avail.lock().unwrap() = ComposerServerAvailability::default();
        assert!(model.available());

        // Placeholders adapt to normal / follow-up / shell modes.
        assert_eq!(model.placeholder(), "Ask anything (/ or @)");
        *working.lock().unwrap() = true;
        assert!(model.stopping());
        assert_eq!(model.placeholder(), "Send follow-up (/ or @)");
        *working.lock().unwrap() = false;

        // Context suggestions include references, skills, non-primary agents, and active-first recent files.
        model.editor.open_context();
        let ctx_ids: Vec<String> = model
            .editor
            .suggestions()
            .into_iter()
            .map(|s| s.id)
            .collect();
        assert_eq!(
            ctx_ids,
            vec![
                "reference:docs",
                "skill:rust",
                "agent:explore",
                "file:src/b.rs",
                "file:src/a.rs",
            ]
        );

        // Command suggestions include custom server commands and non-suggested builtins.
        model.editor.open_commands();
        let cmd_ids: Vec<String> = model
            .editor
            .suggestions()
            .into_iter()
            .map(|s| s.id)
            .collect();
        assert!(cmd_ids.contains(&"custom.deploy".to_owned()));
        assert!(cmd_ids.contains(&"btw.ask".to_owned()));
        assert!(cmd_ids.contains(&"model.choose".to_owned()));

        // Confirming a queued edit intercepts submit with queue or steer delivery.
        *editing.lock().unwrap() = Some("inbox-1".to_owned());
        model.submit(ComposerSubmitOptions { alternate: false }).await;
        model.submit(ComposerSubmitOptions { alternate: true }).await;
        assert_eq!(
            *confirmed_delivery.lock().unwrap(),
            vec![ComposerDelivery::Queue, ComposerDelivery::Steer]
        );
        *editing.lock().unwrap() = None;

        // Client slash command `/btw hello` triggers command without hitting server prompt API.
        target.set(
            vec![ContentPart::Text(TextPart {
                content: "/btw hello world".to_owned(),
                start: 0.0,
                end: 16.0,
            })],
            Some(16),
        );
        model.submit(ComposerSubmitOptions { alternate: false }).await;
        assert_eq!(*triggered_btw.lock().unwrap(), vec!["hello world"]);

        // Opening note and file comment context items triggers links + file load + comment focus.
        let added = comments.add(NewLineComment {
            file: "src/lib.rs".to_owned(),
            selection: SelectedLineRange {
                start: 10.0,
                end: 12.0,
                side: None,
                end_side: None,
            },
            comment: "Check bounds".to_owned(),
        });
        target.context_add(ContextItem::File(FileContextItem {
            path: "src/lib.rs".to_owned(),
            selection: Some(selection_from_lines(&added.selection)),
            comment: Some("Check bounds".to_owned()),
            comment_id: Some(added.id.clone()),
            comment_origin: Some(CommentOrigin::File),
            preview: None,
            name: None,
            description: None,
        }));
        target.context_add(ContextItem::Note(NoteContextItem {
            origin: "browser".to_owned(),
            label: "Browser".to_owned(),
            icon: "globe".to_owned(),
            subject: "localhost".to_owned(),
            href: Some("https://fallback.example".to_owned()),
            live: Some(LiveNote {
                subject: "localhost".to_owned(),
                href: Some("https://live.example".to_owned()),
            }),
            comment: "Button clips".to_owned(),
            comment_id: "note-1".to_owned(),
        }));

        let items = target.context_items();
        let file_key = match &items[0] {
            ContextEntry::File { key, .. } => key.clone(),
            _ => unreachable!(),
        };
        let note_key = match &items[1] {
            ContextEntry::Note { key, .. } => key.clone(),
            _ => unreachable!(),
        };

        model.editor.toggle_context(&file_key);
        model.editor.toggle_context(&note_key);
        assert_eq!(*loaded_files.lock().unwrap(), vec!["src/lib.rs"]);
        let links = opened_links.lock().unwrap();
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].href, "src/lib.rs");
        assert!(links[0].exact);
        assert!(links[0].background);
        assert_eq!(links[1].href, "https://live.example");
        assert_eq!(links[1].origin.as_deref(), Some("browser"));

        // Registered `prompt.voice` and `prompt.mode.shell` commands fire cleanly.
        assert!(
            command
                .lock()
                .unwrap()
                .trigger("prompt.voice", Some(CommandSource::Keybind), None)
        );
        assert_eq!(voice_toggles.load(Ordering::SeqCst), 1);

        assert!(command.lock().unwrap().trigger(
            "prompt.mode.shell",
            Some(CommandSource::Keybind),
            None
        ));
        model.sync_external_mode();
        assert_eq!(model.mode(), ComposerMode::Shell);
        assert_eq!(model.placeholder(), "Run shell command (git status)");
        assert_eq!(model.comment_count(), 0);

        model.dispose();
    }
}
