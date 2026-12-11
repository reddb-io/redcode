//! 1:1 port of `packages/app/src/composer/editor/interaction.ts`.

use crate::composer::editor::actions::{
    ComposerEditorActions, ComposerMention, ComposerStateStore, MentionRange,
    create_composer_editor_actions,
};
use crate::composer::prompt_parts::{clone_prompt, is_attachment, prompt_length};
use crate::composer::schema::{ComposerMode, ContentPart, ContextEntry, TextPart};
use crate::composer::suggestions::machine::{
    ComposerInteractionCommand, ComposerInteractionEvent, ComposerInteractionMode,
    ComposerInteractionState, ComposerPopoverKind, ComposerPopoverState,
    create_composer_interaction_state, transition_composer,
};
use crate::composer::types::{
    ComposerAttachment, ComposerComment, ComposerHistoryEntry, ComposerOption,
    ComposerPersistedState, ComposerPrompt, ComposerSuggestion, ComposerSuggestionKind,
    ComposerSuggestionMention,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::sync::Arc;

pub type OptionsAccessor = Arc<dyn Fn() -> Vec<ComposerOption> + Send + Sync>;
pub type StringAccessor = Arc<dyn Fn() -> String + Send + Sync>;
pub type StringListAccessor = Arc<dyn Fn() -> Vec<String> + Send + Sync>;
pub type OptionalStringAccessor = Arc<dyn Fn() -> Option<String> + Send + Sync>;
pub type BoolAccessor = Arc<dyn Fn() -> bool + Send + Sync>;
pub type SelectCallback = Arc<dyn Fn(&str) + Send + Sync>;
pub type KeyPredicate = Arc<dyn Fn(&ComposerKeyEvent) -> bool + Send + Sync>;
pub type VoidCallback = Arc<dyn Fn() + Send + Sync>;
pub type SubmitCallback = Arc<dyn Fn(SubmitOptions) + Send + Sync>;
pub type SuggestionsAccessor = Arc<dyn Fn() -> Vec<ComposerSuggestion> + Send + Sync>;
pub type SearchContextFilesFn = Arc<dyn Fn(&str) -> Vec<ComposerSuggestion> + Send + Sync>;
pub type AttachmentCallback = Arc<dyn Fn(&ComposerAttachment) + Send + Sync>;
pub type ContextKeyCallback = Arc<dyn Fn(&str) + Send + Sync>;
pub type ContextRemoveCallback = Arc<dyn Fn(&ComposerComment) + Send + Sync>;
pub type SuggestionAction = Box<dyn FnOnce() + Send>;
pub type SuggestionSelectFn =
    Arc<dyn Fn(&ComposerSuggestion) -> Option<SuggestionAction> + Send + Sync>;

/// Headless keyboard event model mirroring the DOM `KeyboardEvent` properties read by composer interaction.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ComposerKeyEvent {
    pub key: String,
    pub key_code: u32,
    pub ctrl_key: bool,
    pub meta_key: bool,
    pub alt_key: bool,
    pub shift_key: bool,
    pub is_composing: bool,
    pub default_prevented: bool,
}

impl ComposerKeyEvent {
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            ..Self::default()
        }
    }

    pub fn prevent_default(&mut self) {
        self.default_prevented = true;
    }
}

/// Headless clipboard item mirroring `DataTransferItem`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipboardItem {
    pub kind: String,
}

/// Headless clipboard payload mirroring `DataTransfer`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipboardData {
    pub types: Vec<String>,
    pub items: Vec<ClipboardItem>,
    pub text_plain: Option<String>,
}

/// Headless upload metadata mirroring `Upload` from `attachments/uploads`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposerUpload {
    pub id: String,
    pub filename: String,
    pub mime: String,
    pub size: u64,
}

/// Headless attachment controller contract consumed by `ComposerEditorModel`.
pub trait ComposerAttachmentController: Send + Sync {
    fn pending(&self) -> Vec<ComposerUpload>;
    fn cancel(&mut self, id: &str);
    fn pick(&mut self);
    fn handle_paste(&mut self, clipboard: &ClipboardData);
    fn handle_drop(&mut self);
    fn read_clipboard_image_enabled(&self) -> bool {
        false
    }
}

/// History provider contract with optional metadata capture/restore hooks.
pub trait ComposerEditorHistory {
    fn entries(&self, mode: ComposerInteractionMode) -> Vec<ComposerHistoryEntry>;
    fn add(&mut self, prompt: ComposerPrompt, mode: ComposerInteractionMode);
    fn capture(&self) -> Option<Value> {
        None
    }
    fn restore(&mut self, _metadata: Option<Value>) {}
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SubmitOptions {
    pub alternate: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryDirection {
    Up,
    Down,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PasteOutcome {
    Ignored,
    HandledAsAttachment,
    InsertedText { normalized: String, multiline: bool },
}

pub struct ComposerSelectControl {
    pub options: OptionsAccessor,
    pub current: StringAccessor,
    pub on_select: SelectCallback,
    pub keybind: Option<StringListAccessor>,
}

pub struct ComposerAgentControl {
    pub select: ComposerSelectControl,
    /// Whether the key event is one of the agent cycle's bindings.
    pub cycles: KeyPredicate,
    pub cycle: VoidCallback,
}

pub struct ComposerQueueControl {
    pub editing: OptionalStringAccessor,
    pub cancel_edit: VoidCallback,
}

pub struct ComposerSubmitView {
    pub available: Option<BoolAccessor>,
    pub stopping: BoolAccessor,
    pub working: Option<BoolAccessor>,
    pub queue: Option<ComposerQueueControl>,
    pub on_submit: SubmitCallback,
    pub on_stop: VoidCallback,
}

pub struct ComposerShellView {
    pub on_open: VoidCallback,
    pub on_close: VoidCallback,
}

pub struct ComposerAddView {
    pub on_attach: VoidCallback,
}

pub struct ComposerEditorView {
    pub draft_only: bool,
    pub placeholder: Option<StringAccessor>,
    pub add: Option<ComposerAddView>,
    pub agent: Option<ComposerAgentControl>,
    pub variant: Option<ComposerSelectControl>,
    pub submit: ComposerSubmitView,
    pub shell: Option<ComposerShellView>,
}

pub fn create_composer_editor_state(mode: ComposerInteractionMode) -> ComposerInteractionState {
    ComposerInteractionState {
        mode,
        ..create_composer_interaction_state()
    }
}

pub struct ComposerEditorInput<S: ComposerStateStore = ComposerPersistedState> {
    pub store: S,
    pub state: Option<ComposerInteractionState>,
    pub history: Option<Box<dyn ComposerEditorHistory>>,
    pub commands: SuggestionsAccessor,
    pub context: SuggestionsAccessor,
    pub search_context_files: SearchContextFilesFn,
    pub open_attachment: Option<AttachmentCallback>,
    pub open_context: Option<ContextKeyCallback>,
    pub on_context_remove: Option<ContextRemoveCallback>,
    pub on_suggestion_select: Option<SuggestionSelectFn>,
    pub view: ComposerEditorView,
    pub attachments: Option<Box<dyn ComposerAttachmentController>>,
}

const CONTEXT_GROUP_ORDER: [&str; 6] = [
    "reference",
    "skill",
    "agent",
    "resource",
    "recent",
    "file",
];

fn context_group(item: &ComposerSuggestion) -> &'static str {
    match item.kind {
        ComposerSuggestionKind::Reference => "reference",
        ComposerSuggestionKind::Skill => "skill",
        ComposerSuggestionKind::Agent => "agent",
        ComposerSuggestionKind::Resource => "resource",
        _ if item.recent == Some(true) => "recent",
        _ => "file",
    }
}

fn group_rank(category: &str) -> usize {
    CONTEXT_GROUP_ORDER
        .iter()
        .position(|&c| c == category)
        .unwrap_or(CONTEXT_GROUP_ORDER.len())
}

fn fuzzy_contains(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let needle_lower = needle.to_lowercase();
    let haystack_lower = haystack.to_lowercase();
    if haystack_lower.contains(&needle_lower) {
        return true;
    }
    let mut chars = needle_lower.chars();
    let Some(mut target) = chars.next() else {
        return true;
    };
    for ch in haystack_lower.chars() {
        if ch == target {
            match chars.next() {
                Some(next) => target = next,
                None => return true,
            }
        }
    }
    false
}

fn filter_context_suggestions(
    context: &[ComposerSuggestion],
    search_files: &SearchContextFilesFn,
    query: &str,
) -> Vec<ComposerSuggestion> {
    let fixed: Vec<ComposerSuggestion> = context
        .iter()
        .filter(|item| item.kind != ComposerSuggestionKind::File)
        .cloned()
        .collect();
    let recent: Vec<ComposerSuggestion> = context
        .iter()
        .filter(|item| item.kind == ComposerSuggestionKind::File && item.recent == Some(true))
        .cloned()
        .collect();

    let mut combined = Vec::new();
    combined.extend(fixed);
    combined.extend(recent.iter().cloned());

    let trimmed = query.trim();
    if !trimmed.is_empty() {
        let seen: HashSet<&str> = recent.iter().map(|item| item.id.as_str()).collect();
        for item in search_files(query) {
            if !seen.contains(item.id.as_str()) {
                combined.push(item);
            }
        }
    }

    let mut filtered: Vec<ComposerSuggestion> = combined
        .into_iter()
        .filter(|item| {
            let skip_filter =
                item.kind == ComposerSuggestionKind::File && item.recent != Some(true);
            skip_filter || fuzzy_contains(&item.label, query)
        })
        .collect();

    filtered.sort_by_key(|item| group_rank(context_group(item)));
    filtered
}

fn filter_command_suggestions(
    commands: &[ComposerSuggestion],
    query: &str,
) -> Vec<ComposerSuggestion> {
    commands
        .iter()
        .filter(|item| {
            if query.is_empty() {
                return true;
            }
            item.trigger
                .as_deref()
                .is_some_and(|t| fuzzy_contains(t, query))
                || item
                    .title
                    .as_deref()
                    .is_some_and(|t| fuzzy_contains(t, query))
        })
        .cloned()
        .collect()
}

fn to_interaction_mode(mode: Option<ComposerMode>) -> ComposerInteractionMode {
    match mode {
        Some(ComposerMode::Shell) => ComposerInteractionMode::Shell,
        Some(ComposerMode::Normal) | None => ComposerInteractionMode::Normal,
    }
}

fn to_composer_mode(mode: ComposerInteractionMode) -> ComposerMode {
    match mode {
        ComposerInteractionMode::Normal => ComposerMode::Normal,
        ComposerInteractionMode::Shell => ComposerMode::Shell,
    }
}

fn to_editor_mention(mention: ComposerSuggestionMention) -> ComposerMention {
    match mention {
        ComposerSuggestionMention::File(file) => ComposerMention::File(file),
        ComposerSuggestionMention::Agent(agent) => ComposerMention::Agent(agent),
        ComposerSuggestionMention::Skill(skill) => ComposerMention::Skill(skill),
    }
}

fn popover_active_id(popover: &ComposerPopoverState) -> Option<&str> {
    match popover {
        ComposerPopoverState::Closed => None,
        ComposerPopoverState::Context { active_id, .. }
        | ComposerPopoverState::CommandInline { active_id, .. }
        | ComposerPopoverState::CommandMenu { active_id, .. } => active_id.as_deref(),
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

fn normalize_paste_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(ch);
        }
    }
    out
}

pub struct ComposerEditorModel<S: ComposerStateStore = ComposerPersistedState> {
    draft: ComposerEditorActions<S>,
    state: ComposerInteractionState,
    view: ComposerEditorView,
    history: Option<Box<dyn ComposerEditorHistory>>,
    commands: SuggestionsAccessor,
    context: SuggestionsAccessor,
    search_context_files: SearchContextFilesFn,
    open_attachment: Option<AttachmentCallback>,
    open_context: Option<ContextKeyCallback>,
    on_context_remove: Option<ContextRemoveCallback>,
    on_suggestion_select: Option<SuggestionSelectFn>,
    attachments: Option<Box<dyn ComposerAttachmentController>>,
    context_query: String,
    command_query: String,
    pending_focus_cursor: Option<usize>,
    last_scrolled_suggestion_id: Option<String>,
}

pub fn create_composer_editor<S: ComposerStateStore>(
    input: ComposerEditorInput<S>,
) -> ComposerEditorModel<S> {
    let draft = create_composer_editor_actions(input.store);
    let state = input
        .state
        .unwrap_or_else(|| create_composer_editor_state(to_interaction_mode(draft.state().mode)));

    ComposerEditorModel {
        draft,
        state,
        view: input.view,
        history: input.history,
        commands: input.commands,
        context: input.context,
        search_context_files: input.search_context_files,
        open_attachment: input.open_attachment,
        open_context: input.open_context,
        on_context_remove: input.on_context_remove,
        on_suggestion_select: input.on_suggestion_select,
        attachments: input.attachments,
        context_query: String::new(),
        command_query: String::new(),
        pending_focus_cursor: None,
        last_scrolled_suggestion_id: None,
    }
}

impl<S: ComposerStateStore> ComposerEditorModel<S> {
    pub fn state(&self) -> &ComposerInteractionState {
        &self.state
    }

    pub fn view(&self) -> &ComposerEditorView {
        &self.view
    }

    pub fn draft_state(&self) -> &ComposerPersistedState {
        self.draft.state()
    }

    pub fn pending_focus_cursor(&self) -> Option<usize> {
        self.pending_focus_cursor
    }

    pub fn last_scrolled_suggestion_id(&self) -> Option<&str> {
        self.last_scrolled_suggestion_id.as_deref()
    }

    pub fn suggestions(&self) -> Vec<ComposerSuggestion> {
        if matches!(self.state.popover, ComposerPopoverState::Context { .. }) {
            let ctx = (self.context)();
            filter_context_suggestions(&ctx, &self.search_context_files, &self.context_query)
        } else {
            let cmds = (self.commands)();
            filter_command_suggestions(&cmds, &self.command_query)
        }
    }

    pub fn add_part(&mut self, part: ContentPart) -> bool {
        if is_attachment(&part) {
            return false;
        }
        match part {
            ContentPart::File(file) => {
                self.draft.add_mention(ComposerMention::File(file), None);
                true
            }
            ContentPart::Agent(agent) => {
                self.draft.add_mention(ComposerMention::Agent(agent), None);
                true
            }
            ContentPart::Skill(skill) => {
                self.draft.add_mention(ComposerMention::Skill(skill), None);
                true
            }
            ContentPart::Text(text) => {
                self.draft.add_text(&text.content);
                true
            }
            ContentPart::Image(_) | ContentPart::Path(_) => false,
        }
    }

    fn execute(&mut self, command: ComposerInteractionCommand) {
        match command {
            ComposerInteractionCommand::DraftSetText { value } => {
                self.draft.set_text(&value);
            }
            ComposerInteractionCommand::DraftAddText { value } => {
                self.draft.add_text(&value);
            }
            ComposerInteractionCommand::DraftRemoveTextBefore { value } => {
                self.draft.remove_text_before(&value);
            }
            ComposerInteractionCommand::MentionAdd { item, range } => {
                if let Some(mention) = item.mention {
                    let mention_range = range.map(|r| MentionRange {
                        start: r.start,
                        end: r.end,
                    });
                    self.draft
                        .add_mention(to_editor_mention(mention), mention_range);
                }
            }
            ComposerInteractionCommand::PopoverFilter { popover, query } => match popover {
                ComposerPopoverKind::Command => self.command_query = query,
                ComposerPopoverKind::Context => self.context_query = query,
            },
            ComposerInteractionCommand::SuggestionSelect { id } => {
                if let Some(item) = self.suggestions().into_iter().find(|entry| entry.id == id) {
                    self.dispatch(ComposerInteractionEvent::PopoverSelect {
                        item: Box::new(item),
                    });
                }
            }
            ComposerInteractionCommand::FocusEditor => {
                let cursor = self
                    .draft
                    .state()
                    .cursor
                    .map(|c| c.max(0.0) as usize)
                    .unwrap_or_else(|| prompt_length(&self.draft.state().prompt));
                self.pending_focus_cursor = Some(cursor);
            }
            ComposerInteractionCommand::FocusCommandSearch => {}
        }
    }

    fn sync_popover_results(&mut self) {
        if matches!(self.state.popover, ComposerPopoverState::Closed) {
            return;
        }
        let ids: Vec<String> = self.suggestions().into_iter().map(|i| i.id).collect();
        let active = popover_active_id(&self.state.popover);
        let in_sync = match active {
            Some(id) => ids.iter().any(|candidate| candidate == id),
            None => ids.is_empty(),
        };
        if !in_sync {
            let result = transition_composer(
                &self.state,
                ComposerInteractionEvent::PopoverResults { ids },
                self.draft.state(),
            );
            self.state = result.state;
        }
    }

    pub fn dispatch(&mut self, event: ComposerInteractionEvent) -> bool {
        let prev_mode = self.state.mode;
        let prev_is_command_menu =
            matches!(self.state.popover, ComposerPopoverState::CommandMenu { .. });

        let select_info = match &event {
            ComposerInteractionEvent::PopoverSelect { item } => Some(item.as_ref().clone()),
            _ => None,
        };

        let result = transition_composer(&self.state, event, self.draft.state());
        let action = select_info
            .as_ref()
            .and_then(|item| self.on_suggestion_select.as_ref().and_then(|f| f(item)));

        if let Some(item) = select_info.as_ref() {
            if action.is_none() {
                for command in result.commands.clone() {
                    self.execute(command);
                }
            }
            if action.is_some()
                && item.kind == ComposerSuggestionKind::Command
                && !prev_is_command_menu
            {
                let kept: ComposerPrompt = self
                    .draft
                    .state()
                    .prompt
                    .iter()
                    .filter(|part| is_attachment(part))
                    .cloned()
                    .collect();
                self.draft.set_prompt(kept, Some(0));
            }
        }

        self.state = result.state;

        if prev_mode != self.state.mode {
            self.draft.set_mode(to_composer_mode(self.state.mode));
        }

        if select_info.is_none() {
            for command in result.commands {
                self.execute(command);
            }
        }

        if prev_mode != self.state.mode {
            if self.state.mode == ComposerInteractionMode::Shell
                && let Some(shell) = self.view.shell.as_ref()
            {
                (shell.on_open)();
            }
            if self.state.mode == ComposerInteractionMode::Normal
                && let Some(shell) = self.view.shell.as_ref()
            {
                (shell.on_close)();
            }
        }

        self.sync_popover_results();

        if let Some(run) = action {
            run();
        }

        result.handled
    }

    pub fn on_key_down(&mut self, event: &mut ComposerKeyEvent) -> bool {
        // Escape, Enter and Tab cancel, confirm or cycle IME candidates; Safari can report them as keyCode 229.
        if event.is_composing
            || (event.key_code == 229
                && matches!(event.key.as_str(), "Escape" | "Enter" | "Tab"))
        {
            return true;
        }

        if self.state.mode == ComposerInteractionMode::Normal
            && (event.meta_key || event.ctrl_key)
            && !event.alt_key
            && !event.shift_key
            && event.key.eq_ignore_ascii_case("u")
        {
            event.prevent_default();
            self.attach();
            return true;
        }

        let ids: Vec<String> = self.suggestions().into_iter().map(|i| i.id).collect();
        let empty = self
            .draft
            .state()
            .prompt
            .iter()
            .all(|part| part_content(part).is_none_or(str::is_empty));

        let handled = self.dispatch(ComposerInteractionEvent::KeyDown {
            key: event.key.clone(),
            ctrl: event.ctrl_key && !event.meta_key && !event.alt_key && !event.shift_key,
            composing: event.is_composing,
            ids,
            empty: Some(empty),
        });

        if handled {
            event.prevent_default();
        }

        if handled
            && event.key != "Enter"
            && event.key != "Tab"
            && !matches!(self.state.popover, ComposerPopoverState::Closed)
        {
            self.last_scrolled_suggestion_id =
                Some(popover_active_id(&self.state.popover).unwrap_or("").to_owned());
        }

        if handled {
            return true;
        }

        if cycles_agent(
            event,
            &self.state,
            self.view
                .agent
                .as_ref()
                .map(|a| move |e: &ComposerKeyEvent| (a.cycles)(e)),
        ) {
            event.prevent_default();
            if let Some(agent) = self.view.agent.as_ref() {
                (agent.cycle)();
            }
            return true;
        }

        if event.key == "Escape"
            && let Some(queue) = self.view.submit.queue.as_ref()
            && (queue.editing)().is_some()
        {
            event.prevent_default();
            (queue.cancel_edit)();
            return true;
        }

        let working = self
            .view
            .submit
            .working
            .as_ref()
            .is_some_and(|w| w());
        let stop = working
            && ((event.ctrl_key
                && !event.meta_key
                && !event.alt_key
                && !event.shift_key
                && event.key.eq_ignore_ascii_case("g"))
                || event.key == "Escape");

        if stop {
            event.prevent_default();
            (self.view.submit.on_stop)();
            return true;
        }

        if !event.alt_key && !event.ctrl_key && !event.meta_key {
            let direction = match event.key.as_str() {
                "ArrowUp" => Some(HistoryDirection::Up),
                "ArrowDown" => Some(HistoryDirection::Down),
                _ => None,
            };
            if let Some(dir) = direction
                && self.navigate_history(dir, None)
            {
                event.prevent_default();
                return true;
            }
        }

        event.default_prevented
    }

    pub fn restore_focus(&mut self, cursor: Option<usize>) {
        let next = cursor.unwrap_or_else(|| {
            self.draft
                .state()
                .cursor
                .map(|c| c.max(0.0) as usize)
                .unwrap_or_else(|| prompt_length(&self.draft.state().prompt))
        });
        self.pending_focus_cursor = Some(next);
    }

    fn apply_history(&mut self, entry: ComposerHistoryEntry, to_start: bool) {
        if let Some(history) = self.history.as_mut() {
            history.restore(entry.metadata);
        }
        let cursor = if to_start {
            0
        } else {
            prompt_length(&entry.prompt)
        };
        self.draft.set_prompt(clone_prompt(&entry.prompt), Some(cursor));
        self.restore_focus(Some(cursor));
    }

    pub fn navigate_history(
        &mut self,
        direction: HistoryDirection,
        cursor_override: Option<usize>,
    ) -> bool {
        if self.history.is_none() {
            return false;
        }
        let text = self.value();
        let cursor = cursor_override.unwrap_or_else(|| {
            self.draft
                .state()
                .cursor
                .map(|c| c.max(0.0) as usize)
                .unwrap_or_else(|| text.encode_utf16().count())
        });

        if !can_navigate_history(direction, &text, cursor, self.state.history_index >= 0) {
            return false;
        }

        let entries = self
            .history
            .as_ref()
            .map(|h| h.entries(self.state.mode))
            .unwrap_or_default();

        if direction == HistoryDirection::Up {
            if entries.is_empty() || self.state.history_index >= entries.len() as isize - 1 {
                return false;
            }
            if self.state.history_index == -1 {
                let metadata = self.history.as_ref().and_then(|h| h.capture());
                self.state.saved_history = Some(ComposerHistoryEntry {
                    prompt: clone_prompt(&self.draft.state().prompt),
                    metadata,
                });
            }
            let index = (self.state.history_index + 1) as usize;
            self.state.history_index = index as isize;
            let entry = entries[index].clone();
            self.apply_history(entry, true);
            return true;
        }

        if self.state.history_index < 0 {
            return false;
        }

        if self.state.history_index > 0 {
            let index = (self.state.history_index - 1) as usize;
            self.state.history_index = index as isize;
            let entry = entries[index].clone();
            self.apply_history(entry, false);
            return true;
        }

        let saved = self.state.saved_history.take().unwrap_or(ComposerHistoryEntry {
            prompt: vec![ContentPart::Text(TextPart {
                content: String::new(),
                start: 0.0,
                end: 0.0,
            })],
            metadata: None,
        });
        self.state.history_index = -1;
        self.apply_history(saved, false);
        true
    }

    pub fn value(&self) -> String {
        self.draft
            .state()
            .prompt
            .iter()
            .filter_map(part_content)
            .collect()
    }

    pub fn parts(&self) -> &[ContentPart] {
        &self.draft.state().prompt
    }

    pub fn context_item(&self, id: &str) -> Option<&ComposerComment> {
        self.draft
            .state()
            .context
            .items
            .iter()
            .find(|item| context_entry_key(item) == id)
    }

    pub fn comments(&self) -> Vec<&ComposerComment> {
        self.draft
            .state()
            .context
            .items
            .iter()
            .filter(|item| context_entry_has_comment(item))
            .collect()
    }

    pub fn files(&self) -> Vec<&ComposerComment> {
        self.draft
            .state()
            .context
            .items
            .iter()
            .filter(|item| {
                matches!(item, ContextEntry::File { .. }) && !context_entry_has_comment(item)
            })
            .collect()
    }

    pub fn attachments(&self) -> Vec<ComposerAttachment> {
        self.draft
            .state()
            .prompt
            .iter()
            .filter_map(|part| match part {
                ContentPart::Image(img) => Some(ComposerAttachment::Image(img.clone())),
                ContentPart::Path(path) => Some(ComposerAttachment::Path(path.clone())),
                _ => None,
            })
            .collect()
    }

    pub fn uploads(&self) -> Vec<ComposerUpload> {
        self.attachments
            .as_ref()
            .map(|a| a.pending())
            .unwrap_or_default()
    }

    pub fn cancel_upload(&mut self, id: &str) {
        if let Some(attachments) = self.attachments.as_mut() {
            attachments.cancel(id);
        }
    }

    pub fn toggle_context(&mut self, id: &str) {
        self.dispatch(ComposerInteractionEvent::ContextActive { id: id.to_owned() });
        if let Some(open) = self.open_context.as_ref() {
            open(id);
        }
    }

    pub fn remove_context(&mut self, id: &str) {
        let item = self.context_item(id).cloned();
        if let Some(entry) = item.as_ref()
            && let Some(on_remove) = self.on_context_remove.as_ref()
        {
            on_remove(entry);
        }
        self.draft.remove_context(id);
        if self.state.active_context_id.as_deref() == Some(id) {
            self.dispatch(ComposerInteractionEvent::ContextActive { id: id.to_owned() });
        }
    }

    pub fn open_attachment(&self, attachment: &ComposerAttachment) {
        if let Some(open) = self.open_attachment.as_ref() {
            open(attachment);
        }
    }

    pub fn remove_attachment(&mut self, id: &str) {
        self.draft.remove_attachment(id);
    }

    pub fn can_submit(&self) -> bool {
        if self
            .view
            .submit
            .available
            .as_ref()
            .is_some_and(|avail| !avail())
        {
            return false;
        }
        if self.view.draft_only {
            return false;
        }
        if self
            .attachments
            .as_ref()
            .is_some_and(|a| !a.pending().is_empty())
        {
            return false;
        }
        let persisted = self.draft.state();
        if self.state.mode == ComposerInteractionMode::Shell {
            return persisted
                .prompt
                .iter()
                .any(|part| part_content(part).is_some_and(|c| !c.trim().is_empty()));
        }
        if persisted.prompt.iter().any(is_attachment) {
            return true;
        }
        if persisted.context.items.iter().any(context_entry_has_comment) {
            return true;
        }
        persisted
            .prompt
            .iter()
            .any(|part| part_content(part).is_some_and(|c| !c.trim().is_empty()))
    }

    pub fn on_input(
        &mut self,
        value: &str,
        prompt: Option<ComposerPrompt>,
        cursor: Option<usize>,
    ) {
        let had_prompt = prompt.is_some();
        if let Some(next_prompt) = prompt {
            self.draft.set_prompt(next_prompt, cursor);
        }
        if self.view.draft_only {
            return;
        }
        self.dispatch(ComposerInteractionEvent::InputChanged {
            value: value.to_owned(),
            persist: Some(!had_prompt),
        });
    }

    pub fn on_cursor(&mut self, cursor: usize) {
        self.draft.set_cursor(cursor);
    }

    pub fn open_commands(&mut self) {
        self.dispatch(ComposerInteractionEvent::CommandsOpen);
    }

    pub fn open_context(&mut self) {
        self.dispatch(ComposerInteractionEvent::ContextOpen);
    }

    pub fn open_shell(&mut self) {
        self.dispatch(ComposerInteractionEvent::ModeShell);
    }

    pub fn submit(&mut self, options: SubmitOptions) {
        if self
            .view
            .submit
            .available
            .as_ref()
            .is_some_and(|avail| !avail())
        {
            return;
        }
        if self.view.draft_only {
            return;
        }
        if self
            .attachments
            .as_ref()
            .is_some_and(|a| !a.pending().is_empty())
        {
            return;
        }
        (self.view.submit.on_submit)(options);
        self.dispatch(ComposerInteractionEvent::PopoverClose);
    }

    pub fn stop(&self) {
        (self.view.submit.on_stop)();
    }

    pub fn add_history(&mut self, prompt: ComposerPrompt, mode: ComposerInteractionMode) {
        if let Some(history) = self.history.as_mut() {
            history.add(prompt, mode);
        }
        self.state.history_index = -1;
        self.state.saved_history = None;
    }

    pub fn reset_history(&mut self) {
        self.state.history_index = -1;
        self.state.saved_history = None;
    }

    pub fn on_paste(&mut self, clipboard: Option<&ClipboardData>) -> PasteOutcome {
        if let Some(attachments) = self.attachments.as_mut()
            && should_handle_paste_as_attachment(clipboard, attachments.read_clipboard_image_enabled())
        {
            if let Some(cb) = clipboard {
                attachments.handle_paste(cb);
            }
            return PasteOutcome::HandledAsAttachment;
        }

        let Some(text) = clipboard.and_then(|cb| cb.text_plain.as_deref()) else {
            return PasteOutcome::Ignored;
        };
        if text.is_empty() {
            return PasteOutcome::Ignored;
        }

        let normalized = normalize_paste_text(text);
        let multiline = normalized.contains('\n');
        self.draft.add_text(&normalized);
        PasteOutcome::InsertedText {
            normalized,
            multiline,
        }
    }

    pub fn on_drag_enter(&mut self) {
        self.dispatch(ComposerInteractionEvent::DragEnter);
    }

    pub fn on_drag_over(&self) {}

    pub fn on_drag_leave(&mut self) {
        self.dispatch(ComposerInteractionEvent::DragLeave);
    }

    pub fn on_drop(&mut self) {
        self.dispatch(ComposerInteractionEvent::DragLeave);
        if let Some(attachments) = self.attachments.as_mut() {
            attachments.handle_drop();
        }
    }

    pub fn attach(&mut self) {
        if let Some(attachments) = self.attachments.as_mut() {
            attachments.pick();
            self.restore_focus(None);
            return;
        }
        if let Some(add) = self.view.add.as_ref() {
            (add.on_attach)();
        }
    }

    pub fn set_query(&mut self, value: &str) {
        self.dispatch(ComposerInteractionEvent::PopoverQuery {
            value: value.to_owned(),
        });
    }
}

pub fn should_handle_paste_as_attachment(
    clipboard: Option<&ClipboardData>,
    read_clipboard_image: bool,
) -> bool {
    if let Some(cb) = clipboard {
        if cb.items.iter().any(|item| item.kind == "file") {
            return true;
        }
        if cb.types.iter().any(|t| t.starts_with("text/")) {
            return false;
        }
    }
    read_clipboard_image
}

/// The agent cycle's Tab bindings (Shift+Tab by default) act only in the editor, in normal mode,
/// and only while no suggestion list takes Tab, so everywhere else Tab and Shift+Tab keep moving focus.
pub fn cycles_agent<F>(
    event: &ComposerKeyEvent,
    state: &ComposerInteractionState,
    cycles: Option<F>,
) -> bool
where
    F: FnOnce(&ComposerKeyEvent) -> bool,
{
    if event.key != "Tab"
        || event.is_composing
        || state.mode != ComposerInteractionMode::Normal
        || !matches!(state.popover, ComposerPopoverState::Closed)
    {
        return false;
    }
    cycles.is_some_and(|f| f(event))
}

pub fn can_navigate_history(
    direction: HistoryDirection,
    text: &str,
    cursor: usize,
    in_history: bool,
) -> bool {
    let len = text.encode_utf16().count();
    let position = cursor.min(len);

    if in_history {
        return position == 0 || position == len;
    }
    if direction == HistoryDirection::Up {
        return position == 0 && len == 0;
    }
    position == len
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn clipboard(types: &[&str], items: &[&str]) -> ClipboardData {
        ClipboardData {
            types: types.iter().map(|s| (*s).to_owned()).collect(),
            items: items
                .iter()
                .map(|kind| ClipboardItem {
                    kind: (*kind).to_owned(),
                })
                .collect(),
            text_plain: None,
        }
    }

    #[test]
    fn cycles_the_agent_on_its_tab_binding_only_while_the_editor_owns_tab() {
        let shift_tab = ComposerKeyEvent {
            key: "Tab".to_owned(),
            shift_key: true,
            ..Default::default()
        };
        let cycles = |event: &ComposerKeyEvent| event.key == "Tab" && event.shift_key;
        let idle = create_composer_editor_state(ComposerInteractionMode::Normal);

        assert!(cycles_agent(&shift_tab, &idle, Some(cycles)));

        // Tab alone is not bound, so it keeps moving focus.
        let plain_tab = ComposerKeyEvent::new("Tab");
        assert!(!cycles_agent(&plain_tab, &idle, Some(cycles)));

        // An open suggestion list takes Tab; shell mode has no agent; a hidden picker binds nothing.
        let mut with_command_popover = idle.clone();
        with_command_popover.popover = ComposerPopoverState::CommandInline {
            query: String::new(),
            active_id: None,
        };
        assert!(!cycles_agent(&shift_tab, &with_command_popover, Some(cycles)));

        let shell = create_composer_editor_state(ComposerInteractionMode::Shell);
        assert!(!cycles_agent(&shift_tab, &shell, Some(cycles)));

        assert!(!cycles_agent(
            &shift_tab,
            &idle,
            None::<fn(&ComposerKeyEvent) -> bool>
        ));

        // Mod+. is handled by the global keymap, not here.
        let mod_dot = ComposerKeyEvent {
            key: ".".to_owned(),
            ctrl_key: true,
            ..Default::default()
        };
        assert!(!cycles_agent(&mod_dot, &idle, Some(|_: &ComposerKeyEvent| true)));
    }

    #[test]
    fn handles_clipboard_files_and_native_images_only_when_the_clipboard_has_no_text() {
        assert!(!should_handle_paste_as_attachment(
            Some(&clipboard(&[], &[])),
            false
        ));
        assert!(should_handle_paste_as_attachment(
            Some(&clipboard(&[], &[])),
            true
        ));
        assert!(!should_handle_paste_as_attachment(
            Some(&clipboard(&["text/plain"], &[])),
            true
        ));
        assert!(should_handle_paste_as_attachment(
            Some(&clipboard(&[], &["file"])),
            false
        ));
    }

    #[test]
    fn composer_editor_handles_submit_shell_history_and_paste() {
        let submitted = Arc::new(AtomicUsize::new(0));
        let stopped = Arc::new(AtomicUsize::new(0));
        let submitted_ref = submitted.clone();
        let stopped_ref = stopped.clone();

        let mut editor = create_composer_editor(ComposerEditorInput {
            store: ComposerPersistedState::default(),
            state: None,
            history: None,
            commands: Arc::new(Vec::new),
            context: Arc::new(Vec::new),
            search_context_files: Arc::new(|_| Vec::new()),
            open_attachment: None,
            open_context: None,
            on_context_remove: None,
            on_suggestion_select: None,
            view: ComposerEditorView {
                draft_only: false,
                placeholder: None,
                add: None,
                agent: None,
                variant: None,
                submit: ComposerSubmitView {
                    available: None,
                    stopping: Arc::new(|| false),
                    working: Some(Arc::new(|| true)),
                    queue: None,
                    on_submit: Arc::new(move |_| {
                        submitted_ref.fetch_add(1, Ordering::SeqCst);
                    }),
                    on_stop: Arc::new(move || {
                        stopped_ref.fetch_add(1, Ordering::SeqCst);
                    }),
                },
                shell: None,
            },
            attachments: None,
        });

        assert!(!editor.can_submit());

        let paste_cb = ClipboardData {
            types: vec!["text/plain".to_owned()],
            items: Vec::new(),
            text_plain: Some("line1\r\nline2".to_owned()),
        };
        assert_eq!(
            editor.on_paste(Some(&paste_cb)),
            PasteOutcome::InsertedText {
                normalized: "line1\nline2".to_owned(),
                multiline: true,
            }
        );
        assert!(editor.can_submit());
        assert_eq!(editor.value(), "line1\nline2");

        editor.submit(SubmitOptions::default());
        assert_eq!(submitted.load(Ordering::SeqCst), 1);

        let mut esc = ComposerKeyEvent::new("Escape");
        assert!(editor.on_key_down(&mut esc));
        assert!(esc.default_prevented);
        assert_eq!(stopped.load(Ordering::SeqCst), 1);

        assert!(can_navigate_history(HistoryDirection::Up, "", 0, false));
        assert!(!can_navigate_history(HistoryDirection::Up, "abc", 0, false));
        assert!(can_navigate_history(HistoryDirection::Up, "abc", 0, true));
        assert!(can_navigate_history(HistoryDirection::Down, "abc", 3, false));
    }
}
