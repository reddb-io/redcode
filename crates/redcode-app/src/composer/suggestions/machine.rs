//! 1:1 port of `packages/app/src/composer/suggestions/machine.ts`.

use crate::composer::prompt_parts::is_attachment;
use crate::composer::schema::ContentPart;
use crate::composer::types::{
    ComposerHistoryEntry, ComposerPersistedState, ComposerSuggestion, ComposerSuggestionKind,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ComposerInteractionMode {
    Normal,
    Shell,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum ComposerPopoverState {
    Closed,
    Context {
        query: String,
        #[serde(rename = "activeID", skip_serializing_if = "Option::is_none")]
        active_id: Option<String>,
    },
    CommandInline {
        query: String,
        #[serde(rename = "activeID", skip_serializing_if = "Option::is_none")]
        active_id: Option<String>,
    },
    CommandMenu {
        query: String,
        #[serde(rename = "activeID", skip_serializing_if = "Option::is_none")]
        active_id: Option<String>,
    },
}

impl ComposerPopoverState {
    fn active_id(&self) -> Option<&str> {
        match self {
            Self::Closed => None,
            Self::Context { active_id, .. }
            | Self::CommandInline { active_id, .. }
            | Self::CommandMenu { active_id, .. } => active_id.as_deref(),
        }
    }

    fn with_active_id(&self, next: Option<String>) -> Self {
        match self {
            Self::Closed => Self::Closed,
            Self::Context { query, .. } => Self::Context {
                query: query.clone(),
                active_id: next,
            },
            Self::CommandInline { query, .. } => Self::CommandInline {
                query: query.clone(),
                active_id: next,
            },
            Self::CommandMenu { query, .. } => Self::CommandMenu {
                query: query.clone(),
                active_id: next,
            },
        }
    }

    fn with_query_reset_active(&self, next_query: String) -> Self {
        match self {
            Self::Closed => Self::Closed,
            Self::Context { .. } => Self::Context {
                query: next_query,
                active_id: None,
            },
            Self::CommandInline { .. } => Self::CommandInline {
                query: next_query,
                active_id: None,
            },
            Self::CommandMenu { .. } => Self::CommandMenu {
                query: next_query,
                active_id: None,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ComposerDragState {
    Idle,
    Active,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ComposerFocusState {
    Editor,
    CommandSearch,
    External,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ComposerInteractionState {
    pub mode: ComposerInteractionMode,
    pub popover: ComposerPopoverState,
    pub drag: ComposerDragState,
    pub focus: ComposerFocusState,
    #[serde(rename = "activeContextID", skip_serializing_if = "Option::is_none")]
    pub active_context_id: Option<String>,
    #[serde(rename = "historyIndex")]
    pub history_index: isize,
    #[serde(rename = "savedHistory", skip_serializing_if = "Option::is_none")]
    pub saved_history: Option<ComposerHistoryEntry>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ComposerPopoverKind {
    Command,
    Context,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposerTextRange {
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ComposerInteractionEvent {
    #[serde(rename = "input.changed")]
    InputChanged {
        value: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        persist: Option<bool>,
    },
    #[serde(rename = "commands.open")]
    CommandsOpen,
    #[serde(rename = "context.open")]
    ContextOpen,
    #[serde(rename = "popover.query")]
    PopoverQuery { value: String },
    #[serde(rename = "popover.results")]
    PopoverResults { ids: Vec<String> },
    #[serde(rename = "popover.active")]
    PopoverActive { id: String },
    #[serde(rename = "popover.close")]
    PopoverClose,
    #[serde(rename = "popover.select")]
    PopoverSelect { item: Box<ComposerSuggestion> },
    #[serde(rename = "key.down")]
    KeyDown {
        key: String,
        ctrl: bool,
        composing: bool,
        ids: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        empty: Option<bool>,
    },
    #[serde(rename = "mode.shell")]
    ModeShell,
    #[serde(rename = "mode.normal")]
    ModeNormal,
    #[serde(rename = "drag.enter")]
    DragEnter,
    #[serde(rename = "drag.leave")]
    DragLeave,
    #[serde(rename = "focus.editor")]
    FocusEditor,
    #[serde(rename = "focus.external")]
    FocusExternal,
    #[serde(rename = "context.active")]
    ContextActive { id: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ComposerInteractionCommand {
    #[serde(rename = "draft.setText")]
    DraftSetText { value: String },
    #[serde(rename = "draft.addText")]
    DraftAddText { value: String },
    #[serde(rename = "draft.removeTextBefore")]
    DraftRemoveTextBefore { value: String },
    #[serde(rename = "mention.add")]
    MentionAdd {
        item: Box<ComposerSuggestion>,
        #[serde(skip_serializing_if = "Option::is_none")]
        range: Option<ComposerTextRange>,
    },
    #[serde(rename = "popover.filter")]
    PopoverFilter {
        popover: ComposerPopoverKind,
        query: String,
    },
    #[serde(rename = "suggestion.select")]
    SuggestionSelect { id: String },
    #[serde(rename = "focus.editor")]
    FocusEditor,
    #[serde(rename = "focus.command-search")]
    FocusCommandSearch,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ComposerEditorTransition {
    pub state: ComposerInteractionState,
    pub commands: Vec<ComposerInteractionCommand>,
    pub handled: bool,
}

pub fn create_composer_interaction_state() -> ComposerInteractionState {
    ComposerInteractionState {
        mode: ComposerInteractionMode::Normal,
        popover: ComposerPopoverState::Closed,
        drag: ComposerDragState::Idle,
        focus: ComposerFocusState::External,
        active_context_id: None,
        history_index: -1,
        saved_history: None,
    }
}

pub fn transition_composer(
    state: &ComposerInteractionState,
    event: ComposerInteractionEvent,
    persisted: &ComposerPersistedState,
) -> ComposerEditorTransition {
    match event {
        ComposerInteractionEvent::InputChanged { value, persist } => {
            input_changed(state, &value, persist != Some(false), persisted.cursor)
        }
        ComposerInteractionEvent::CommandsOpen => open_commands(state, persisted),
        ComposerInteractionEvent::ContextOpen => open_context(state),
        ComposerInteractionEvent::PopoverQuery { value } => query_changed(state, &value),
        ComposerInteractionEvent::PopoverResults { ids } => results_changed(state, &ids),
        ComposerInteractionEvent::PopoverActive { id } => active_changed(state, &id),
        ComposerInteractionEvent::PopoverClose => changed(
            ComposerInteractionState {
                popover: ComposerPopoverState::Closed,
                ..state.clone()
            },
            Vec::new(),
            false,
        ),
        ComposerInteractionEvent::PopoverSelect { item } => {
            suggestion_selected(state, *item, persisted)
        }
        ComposerInteractionEvent::KeyDown {
            key,
            ctrl,
            composing,
            ids,
            empty,
        } => key_down(state, &key, ctrl, composing, &ids, empty),
        ComposerInteractionEvent::ModeShell => changed(
            ComposerInteractionState {
                mode: ComposerInteractionMode::Shell,
                popover: ComposerPopoverState::Closed,
                ..state.clone()
            },
            Vec::new(),
            false,
        ),
        ComposerInteractionEvent::ModeNormal => changed(
            ComposerInteractionState {
                mode: ComposerInteractionMode::Normal,
                ..state.clone()
            },
            Vec::new(),
            false,
        ),
        ComposerInteractionEvent::DragEnter => changed(
            ComposerInteractionState {
                drag: ComposerDragState::Active,
                ..state.clone()
            },
            Vec::new(),
            false,
        ),
        ComposerInteractionEvent::DragLeave => changed(
            ComposerInteractionState {
                drag: ComposerDragState::Idle,
                ..state.clone()
            },
            Vec::new(),
            false,
        ),
        ComposerInteractionEvent::FocusEditor => changed(
            ComposerInteractionState {
                focus: ComposerFocusState::Editor,
                ..state.clone()
            },
            Vec::new(),
            false,
        ),
        ComposerInteractionEvent::ContextActive { id } => {
            let next_active = if state.active_context_id.as_deref() == Some(id.as_str()) {
                None
            } else {
                Some(id)
            };
            changed(
                ComposerInteractionState {
                    active_context_id: next_active,
                    ..state.clone()
                },
                Vec::new(),
                false,
            )
        }
        ComposerInteractionEvent::FocusExternal => changed(
            ComposerInteractionState {
                focus: ComposerFocusState::External,
                ..state.clone()
            },
            Vec::new(),
            false,
        ),
    }
}

fn slice_utf16_prefix(value: &str, cursor: Option<f64>) -> &str {
    let Some(cursor) = cursor else {
        return value;
    };
    let target = if cursor <= 0.0 { 0 } else { cursor as usize };
    let mut utf16_len = 0usize;
    for (byte_idx, ch) in value.char_indices() {
        if utf16_len >= target {
            return &value[..byte_idx];
        }
        utf16_len += ch.len_utf16();
    }
    value
}

fn match_context_mention(prefix: &str) -> Option<&str> {
    let mut at_byte: Option<usize> = None;
    for (byte_idx, ch) in prefix.char_indices().rev() {
        if ch == '@' {
            at_byte = Some(byte_idx);
            break;
        }
        if ch.is_whitespace() {
            return None;
        }
    }
    let at_idx = at_byte?;
    if at_idx > 0 {
        let prev = prefix[..at_idx].chars().next_back()?;
        if !prev.is_whitespace() {
            return None;
        }
    }
    Some(&prefix[at_idx + 1..])
}

fn match_inline_command(value: &str) -> Option<&str> {
    let rest = value.strip_prefix('/')?;
    if rest.chars().any(char::is_whitespace) {
        return None;
    }
    Some(rest)
}

fn input_changed(
    state: &ComposerInteractionState,
    value: &str,
    persist: bool,
    cursor: Option<f64>,
) -> ComposerEditorTransition {
    let set_text = if persist {
        vec![ComposerInteractionCommand::DraftSetText {
            value: value.to_string(),
        }]
    } else {
        Vec::new()
    };

    if state.mode == ComposerInteractionMode::Normal && value == "!" {
        return changed(
            ComposerInteractionState {
                mode: ComposerInteractionMode::Shell,
                popover: ComposerPopoverState::Closed,
                focus: ComposerFocusState::Editor,
                ..state.clone()
            },
            vec![ComposerInteractionCommand::DraftSetText {
                value: String::new(),
            }],
            false,
        );
    }

    let prefix = slice_utf16_prefix(value, cursor);
    if let Some(query) = match_context_mention(prefix) {
        let mut commands = set_text;
        commands.push(ComposerInteractionCommand::PopoverFilter {
            popover: ComposerPopoverKind::Context,
            query: query.to_string(),
        });
        return changed(
            ComposerInteractionState {
                popover: ComposerPopoverState::Context {
                    query: query.to_string(),
                    active_id: None,
                },
                focus: ComposerFocusState::Editor,
                ..state.clone()
            },
            commands,
            false,
        );
    }

    if let Some(query) = match_inline_command(value) {
        let mut commands = set_text;
        commands.push(ComposerInteractionCommand::PopoverFilter {
            popover: ComposerPopoverKind::Command,
            query: query.to_string(),
        });
        return changed(
            ComposerInteractionState {
                popover: ComposerPopoverState::CommandInline {
                    query: query.to_string(),
                    active_id: None,
                },
                focus: ComposerFocusState::Editor,
                ..state.clone()
            },
            commands,
            false,
        );
    }

    changed(
        ComposerInteractionState {
            popover: ComposerPopoverState::Closed,
            focus: ComposerFocusState::Editor,
            ..state.clone()
        },
        set_text,
        false,
    )
}

fn open_commands(
    state: &ComposerInteractionState,
    persisted: &ComposerPersistedState,
) -> ComposerEditorTransition {
    if matches!(
        state.popover,
        ComposerPopoverState::CommandInline { .. } | ComposerPopoverState::CommandMenu { .. }
    ) {
        let typed = matches!(state.popover, ComposerPopoverState::CommandInline { .. })
            && prompt_text(persisted) == "/";
        let mut commands = Vec::new();
        if typed {
            commands.push(ComposerInteractionCommand::DraftSetText {
                value: String::new(),
            });
        }
        commands.push(ComposerInteractionCommand::FocusEditor);
        return changed(
            ComposerInteractionState {
                popover: ComposerPopoverState::Closed,
                focus: ComposerFocusState::Editor,
                ..state.clone()
            },
            commands,
            false,
        );
    }

    if !populated(persisted) {
        return changed(
            ComposerInteractionState {
                popover: ComposerPopoverState::CommandInline {
                    query: String::new(),
                    active_id: None,
                },
                focus: ComposerFocusState::Editor,
                ..state.clone()
            },
            vec![
                ComposerInteractionCommand::DraftAddText {
                    value: "/".to_string(),
                },
                ComposerInteractionCommand::PopoverFilter {
                    popover: ComposerPopoverKind::Command,
                    query: String::new(),
                },
                ComposerInteractionCommand::FocusEditor,
            ],
            false,
        );
    }

    changed(
        ComposerInteractionState {
            popover: ComposerPopoverState::CommandMenu {
                query: String::new(),
                active_id: None,
            },
            focus: ComposerFocusState::CommandSearch,
            ..state.clone()
        },
        vec![
            ComposerInteractionCommand::PopoverFilter {
                popover: ComposerPopoverKind::Command,
                query: String::new(),
            },
            ComposerInteractionCommand::FocusCommandSearch,
        ],
        false,
    )
}

fn open_context(state: &ComposerInteractionState) -> ComposerEditorTransition {
    if let ComposerPopoverState::Context { ref query, .. } = state.popover {
        let mut commands = Vec::new();
        if query.is_empty() {
            commands.push(ComposerInteractionCommand::DraftRemoveTextBefore {
                value: "@".to_string(),
            });
        }
        commands.push(ComposerInteractionCommand::FocusEditor);
        return changed(
            ComposerInteractionState {
                popover: ComposerPopoverState::Closed,
                focus: ComposerFocusState::Editor,
                ..state.clone()
            },
            commands,
            false,
        );
    }

    changed(
        ComposerInteractionState {
            popover: ComposerPopoverState::Context {
                query: String::new(),
                active_id: None,
            },
            focus: ComposerFocusState::Editor,
            ..state.clone()
        },
        vec![
            ComposerInteractionCommand::DraftAddText {
                value: "@".to_string(),
            },
            ComposerInteractionCommand::PopoverFilter {
                popover: ComposerPopoverKind::Context,
                query: String::new(),
            },
            ComposerInteractionCommand::FocusEditor,
        ],
        false,
    )
}

fn query_changed(state: &ComposerInteractionState, query: &str) -> ComposerEditorTransition {
    if matches!(state.popover, ComposerPopoverState::Closed) {
        return unchanged(state, false, Vec::new());
    }
    let popover = if matches!(state.popover, ComposerPopoverState::Context { .. }) {
        ComposerPopoverKind::Context
    } else {
        ComposerPopoverKind::Command
    };

    changed(
        ComposerInteractionState {
            popover: state.popover.with_query_reset_active(query.to_string()),
            ..state.clone()
        },
        vec![ComposerInteractionCommand::PopoverFilter {
            popover,
            query: query.to_string(),
        }],
        false,
    )
}

fn results_changed(state: &ComposerInteractionState, ids: &[String]) -> ComposerEditorTransition {
    if matches!(state.popover, ComposerPopoverState::Closed) {
        return unchanged(state, false, Vec::new());
    }
    let current = state.popover.active_id();
    let active_id = match current {
        Some(id) if ids.iter().any(|candidate| candidate == id) => Some(id.to_string()),
        _ => ids.first().cloned(),
    };

    if active_id.as_deref() == current {
        return unchanged(state, false, Vec::new());
    }

    changed(
        ComposerInteractionState {
            popover: state.popover.with_active_id(active_id),
            ..state.clone()
        },
        Vec::new(),
        false,
    )
}

fn active_changed(state: &ComposerInteractionState, id: &str) -> ComposerEditorTransition {
    if matches!(state.popover, ComposerPopoverState::Closed)
        || state.popover.active_id() == Some(id)
    {
        return unchanged(state, false, Vec::new());
    }

    changed(
        ComposerInteractionState {
            popover: state.popover.with_active_id(Some(id.to_string())),
            ..state.clone()
        },
        Vec::new(),
        false,
    )
}

fn suggestion_selected(
    state: &ComposerInteractionState,
    item: ComposerSuggestion,
    persisted: &ComposerPersistedState,
) -> ComposerEditorTransition {
    let current = prompt_text(persisted);
    let mut commands = Vec::new();

    if item.kind == ComposerSuggestionKind::Command {
        let value = if matches!(state.popover, ComposerPopoverState::CommandMenu { .. }) {
            let trimmed = current.trim();
            if !trimmed.is_empty() {
                format!("{} {trimmed}", item.label)
            } else {
                format!("{} ", item.label)
            }
        } else {
            replace_trigger(&current, '/', &format!("{} ", item.label))
        };
        commands.push(ComposerInteractionCommand::DraftSetText { value });
    } else {
        let range = if item.kind == ComposerSuggestionKind::Skill && item.label.starts_with('/') {
            let end = if matches!(state.popover, ComposerPopoverState::CommandMenu { .. }) {
                0
            } else {
                current.encode_utf16().count()
            };
            Some(ComposerTextRange { start: 0, end })
        } else {
            None
        };
        commands.push(ComposerInteractionCommand::MentionAdd {
            item: Box::new(item),
            range,
        });
    }

    commands.push(ComposerInteractionCommand::FocusEditor);

    changed(
        ComposerInteractionState {
            popover: ComposerPopoverState::Closed,
            focus: ComposerFocusState::Editor,
            ..state.clone()
        },
        commands,
        false,
    )
}

fn key_down(
    state: &ComposerInteractionState,
    key: &str,
    ctrl: bool,
    composing: bool,
    ids: &[String],
    empty: Option<bool>,
) -> ComposerEditorTransition {
    if ctrl && key.eq_ignore_ascii_case("g") {
        if matches!(state.popover, ComposerPopoverState::Closed) {
            return unchanged(state, false, Vec::new());
        }
        return changed(
            ComposerInteractionState {
                popover: ComposerPopoverState::Closed,
                focus: ComposerFocusState::Editor,
                ..state.clone()
            },
            vec![ComposerInteractionCommand::FocusEditor],
            true,
        );
    }

    if matches!(state.popover, ComposerPopoverState::Closed) {
        if state.mode == ComposerInteractionMode::Shell
            && (key == "Escape" || (key == "Backspace" && empty == Some(true)))
        {
            return changed(
                ComposerInteractionState {
                    mode: ComposerInteractionMode::Normal,
                    ..state.clone()
                },
                Vec::new(),
                true,
            );
        }
        return unchanged(state, false, Vec::new());
    }

    if key == "Backspace"
        && let ComposerPopoverState::CommandMenu { ref query, .. } = state.popover
        && query.is_empty()
    {
        return changed(
            ComposerInteractionState {
                popover: ComposerPopoverState::Closed,
                focus: ComposerFocusState::Editor,
                ..state.clone()
            },
            vec![ComposerInteractionCommand::FocusEditor],
            true,
        );
    }

    if key == "Escape" {
        return changed(
            ComposerInteractionState {
                popover: ComposerPopoverState::Closed,
                focus: ComposerFocusState::Editor,
                ..state.clone()
            },
            vec![ComposerInteractionCommand::FocusEditor],
            true,
        );
    }

    if key == "Tab" || (key == "Enter" && !composing) {
        let Some(active_id) = state.popover.active_id() else {
            return unchanged(state, true, Vec::new());
        };
        return unchanged(
            state,
            true,
            vec![ComposerInteractionCommand::SuggestionSelect {
                id: active_id.to_string(),
            }],
        );
    }

    let direction: isize = if key == "ArrowDown" || (ctrl && key == "n") {
        1
    } else if key == "ArrowUp" || (ctrl && key == "p") {
        -1
    } else {
        0
    };

    if direction == 0 || ids.is_empty() {
        return unchanged(state, false, Vec::new());
    }

    let current = state
        .popover
        .active_id()
        .and_then(|active| ids.iter().position(|id| id == active));

    let index = match current {
        None => {
            if direction == 1 {
                0
            } else {
                ids.len() - 1
            }
        }
        Some(cur) => {
            let len = ids.len() as isize;
            ((cur as isize + direction + len) % len) as usize
        }
    };

    changed(
        ComposerInteractionState {
            popover: state.popover.with_active_id(ids.get(index).cloned()),
            ..state.clone()
        },
        Vec::new(),
        true,
    )
}

fn prompt_text(persisted: &ComposerPersistedState) -> String {
    persisted
        .prompt
        .iter()
        .filter_map(|part| match part {
            ContentPart::Text(p) => Some(p.content.as_str()),
            _ => None,
        })
        .collect()
}

fn populated(persisted: &ComposerPersistedState) -> bool {
    !prompt_text(persisted).trim().is_empty()
        || !persisted.context.items.is_empty()
        || persisted
            .prompt
            .iter()
            .any(|part| matches!(part, ContentPart::File(_)) || is_attachment(part))
}

fn replace_trigger(value: &str, trigger: char, replacement: &str) -> String {
    let index = if trigger == '/' {
        value.find(trigger)
    } else {
        value.rfind(trigger)
    };
    match index {
        None => replacement.to_string(),
        Some(idx) => format!("{}{replacement}", &value[..idx]),
    }
}

fn changed(
    state: ComposerInteractionState,
    commands: Vec<ComposerInteractionCommand>,
    handled: bool,
) -> ComposerEditorTransition {
    ComposerEditorTransition {
        state,
        commands,
        handled,
    }
}

fn unchanged(
    state: &ComposerInteractionState,
    handled: bool,
    commands: Vec<ComposerInteractionCommand>,
) -> ComposerEditorTransition {
    ComposerEditorTransition {
        state: state.clone(),
        commands,
        handled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::schema::{ComposerContext, TextPart};

    fn command_suggestion() -> ComposerSuggestion {
        ComposerSuggestion {
            id: "review".to_string(),
            kind: ComposerSuggestionKind::Command,
            label: "/review".to_string(),
            title: None,
            trigger: None,
            description: None,
            path: None,
            keybind: None,
            recent: None,
            mention: None,
        }
    }

    fn file_suggestion() -> ComposerSuggestion {
        ComposerSuggestion {
            id: "src/index.ts".to_string(),
            kind: ComposerSuggestionKind::File,
            label: "index.ts".to_string(),
            title: None,
            trigger: None,
            description: None,
            path: Some("src/index.ts".to_string()),
            keybind: None,
            recent: None,
            mention: None,
        }
    }

    fn persisted(value: &str, cursor: Option<usize>) -> ComposerPersistedState {
        let len = value.encode_utf16().count();
        ComposerPersistedState {
            prompt: vec![ContentPart::Text(TextPart {
                content: value.to_string(),
                start: 0.0,
                end: len as f64,
            })],
            cursor: Some(cursor.unwrap_or(len) as f64),
            model: None,
            mode: None,
            retry: None,
            context: ComposerContext { items: Vec::new() },
        }
    }

    fn key(
        name: &str,
        ctrl: bool,
        ids: &[&str],
        empty: Option<bool>,
    ) -> ComposerInteractionEvent {
        ComposerInteractionEvent::KeyDown {
            key: name.to_string(),
            ctrl,
            composing: false,
            ids: ids.iter().map(|s| (*s).to_string()).collect(),
            empty,
        }
    }

    fn menu_state() -> ComposerInteractionState {
        ComposerInteractionState {
            popover: ComposerPopoverState::CommandMenu {
                query: String::new(),
                active_id: None,
            },
            focus: ComposerFocusState::CommandSearch,
            ..create_composer_interaction_state()
        }
    }

    #[test]
    fn opens_searchable_command_menu_for_populated_draft() {
        let result = transition_composer(
            &create_composer_interaction_state(),
            ComposerInteractionEvent::CommandsOpen,
            &persisted("existing text", None),
        );
        assert_eq!(
            result.state.popover,
            ComposerPopoverState::CommandMenu {
                query: String::new(),
                active_id: None
            }
        );
        assert_eq!(result.state.focus, ComposerFocusState::CommandSearch);
        assert!(result
            .commands
            .contains(&ComposerInteractionCommand::FocusCommandSearch));
        assert!(!result.handled);
    }

    #[test]
    fn closes_inline_commands_on_second_press_and_removes_empty_slash() {
        let from = ComposerInteractionState {
            popover: ComposerPopoverState::CommandInline {
                query: String::new(),
                active_id: None,
            },
            ..create_composer_interaction_state()
        };
        let result = transition_composer(
            &from,
            ComposerInteractionEvent::CommandsOpen,
            &persisted("/", None),
        );
        assert_eq!(result.state.popover, ComposerPopoverState::Closed);
        assert!(result
            .commands
            .contains(&ComposerInteractionCommand::DraftSetText {
                value: String::new()
            }));
        assert!(!result.handled);
    }

    #[test]
    fn closes_inline_commands_on_second_press_and_preserves_typed_query() {
        let from = ComposerInteractionState {
            popover: ComposerPopoverState::CommandInline {
                query: "re".to_string(),
                active_id: None,
            },
            ..create_composer_interaction_state()
        };
        let result = transition_composer(
            &from,
            ComposerInteractionEvent::CommandsOpen,
            &persisted("/re", None),
        );
        assert_eq!(result.state.popover, ComposerPopoverState::Closed);
        assert!(result
            .commands
            .contains(&ComposerInteractionCommand::FocusEditor));
        assert!(!result.handled);
    }

    #[test]
    fn closes_command_menu_on_second_press() {
        let result = transition_composer(
            &menu_state(),
            ComposerInteractionEvent::CommandsOpen,
            &persisted("existing text", None),
        );
        assert_eq!(result.state.popover, ComposerPopoverState::Closed);
        assert_eq!(result.state.focus, ComposerFocusState::Editor);
        assert!(!result.handled);
    }

    #[test]
    fn closes_empty_command_search_on_backspace() {
        let result = transition_composer(
            &menu_state(),
            key("Backspace", false, &[], None),
            &persisted("existing text", None),
        );
        assert_eq!(result.state.popover, ComposerPopoverState::Closed);
        assert!(result
            .commands
            .contains(&ComposerInteractionCommand::FocusEditor));
        assert!(result.handled);
    }

    #[test]
    fn closes_context_on_second_press_and_removes_empty_at_sign() {
        let from = ComposerInteractionState {
            popover: ComposerPopoverState::Context {
                query: String::new(),
                active_id: None,
            },
            ..create_composer_interaction_state()
        };
        let result = transition_composer(
            &from,
            ComposerInteractionEvent::ContextOpen,
            &persisted("see @", None),
        );
        assert_eq!(result.state.popover, ComposerPopoverState::Closed);
        assert!(result.commands.contains(
            &ComposerInteractionCommand::DraftRemoveTextBefore {
                value: "@".to_string()
            }
        ));
        assert!(!result.handled);
    }

    #[test]
    fn opens_inline_commands_when_slash_is_entire_prompt() {
        let result = transition_composer(
            &create_composer_interaction_state(),
            ComposerInteractionEvent::InputChanged {
                value: "/re".to_string(),
                persist: None,
            },
            &persisted("", None),
        );
        assert_eq!(
            result.state.popover,
            ComposerPopoverState::CommandInline {
                query: "re".to_string(),
                active_id: None
            }
        );
        assert!(!result.handled);
    }

    #[test]
    fn keeps_inline_commands_closed_when_slash_is_not_entire_prompt() {
        let result = transition_composer(
            &create_composer_interaction_state(),
            ComposerInteractionEvent::InputChanged {
                value: "explain /re".to_string(),
                persist: None,
            },
            &persisted("", None),
        );
        assert_eq!(result.state.popover, ComposerPopoverState::Closed);
        assert!(!result.handled);
    }

    #[test]
    fn opens_nested_slash_command_names() {
        let result = transition_composer(
            &create_composer_interaction_state(),
            ComposerInteractionEvent::InputChanged {
                value: "/review/".to_string(),
                persist: None,
            },
            &persisted("", None),
        );
        assert_eq!(
            result.state.popover,
            ComposerPopoverState::CommandInline {
                query: "review/".to_string(),
                active_id: None
            }
        );
        assert!(!result.handled);
    }

    #[test]
    fn completes_nested_slash_command_names() {
        let from = ComposerInteractionState {
            popover: ComposerPopoverState::CommandInline {
                query: "review/".to_string(),
                active_id: None,
            },
            ..create_composer_interaction_state()
        };
        let mut nested = command_suggestion();
        nested.label = "/review/nested".to_string();
        let result = transition_composer(
            &from,
            ComposerInteractionEvent::PopoverSelect {
                item: Box::new(nested),
            },
            &persisted("/review/", None),
        );
        assert!(result
            .commands
            .contains(&ComposerInteractionCommand::DraftSetText {
                value: "/review/nested ".to_string()
            }));
        assert!(!result.handled);
    }

    #[test]
    fn opens_context_completion_at_cursor() {
        let result = transition_composer(
            &create_composer_interaction_state(),
            ComposerInteractionEvent::InputChanged {
                value: "alpha @sr omega".to_string(),
                persist: Some(false),
            },
            &persisted("alpha @sr omega", Some(9)),
        );
        assert_eq!(
            result.state.popover,
            ComposerPopoverState::Context {
                query: "sr".to_string(),
                active_id: None
            }
        );
        assert!(!result.handled);
    }

    #[test]
    fn enters_shell_mode_from_initial_exclamation_mark() {
        let result = transition_composer(
            &create_composer_interaction_state(),
            ComposerInteractionEvent::InputChanged {
                value: "!".to_string(),
                persist: Some(false),
            },
            &persisted("!", None),
        );
        assert_eq!(result.state.mode, ComposerInteractionMode::Shell);
        assert!(result
            .commands
            .contains(&ComposerInteractionCommand::DraftSetText {
                value: String::new()
            }));
        assert!(!result.handled);
    }

    #[test]
    fn leaves_shell_mode_with_escape() {
        let from = ComposerInteractionState {
            mode: ComposerInteractionMode::Shell,
            ..create_composer_interaction_state()
        };
        let result = transition_composer(
            &from,
            key("Escape", false, &[], None),
            &persisted("", None),
        );
        assert_eq!(result.state.mode, ComposerInteractionMode::Normal);
        assert!(result.handled);
    }

    #[test]
    fn leaves_shell_mode_with_backspace_when_empty() {
        let from = ComposerInteractionState {
            mode: ComposerInteractionMode::Shell,
            ..create_composer_interaction_state()
        };
        let result = transition_composer(
            &from,
            key("Backspace", false, &[], Some(true)),
            &persisted("", None),
        );
        assert_eq!(result.state.mode, ComposerInteractionMode::Normal);
        assert!(result.handled);
    }

    #[test]
    fn closes_popover_with_ctrl_g_before_stopping_a_run() {
        let from = ComposerInteractionState {
            popover: ComposerPopoverState::Context {
                query: String::new(),
                active_id: Some("first".to_string()),
            },
            ..create_composer_interaction_state()
        };
        let result = transition_composer(
            &from,
            key("g", true, &["first"], None),
            &persisted("", None),
        );
        assert_eq!(result.state.popover, ComposerPopoverState::Closed);
        assert!(result.handled);
    }

    #[test]
    fn prepends_menu_command_and_preserves_existing_text_as_arguments() {
        let result = transition_composer(
            &menu_state(),
            ComposerInteractionEvent::PopoverSelect {
                item: Box::new(command_suggestion()),
            },
            &persisted("existing text", None),
        );
        assert_eq!(result.state.popover, ComposerPopoverState::Closed);
        assert!(result
            .commands
            .contains(&ComposerInteractionCommand::DraftSetText {
                value: "/review existing text".to_string()
            }));
        assert!(!result.handled);
    }

    #[test]
    fn stores_selected_context_files_as_prompt_file_parts() {
        let from = ComposerInteractionState {
            popover: ComposerPopoverState::Context {
                query: "index".to_string(),
                active_id: None,
            },
            ..create_composer_interaction_state()
        };
        let file = file_suggestion();
        let result = transition_composer(
            &from,
            ComposerInteractionEvent::PopoverSelect {
                item: Box::new(file.clone()),
            },
            &persisted("@index", None),
        );
        assert!(result
            .commands
            .contains(&ComposerInteractionCommand::MentionAdd {
                item: Box::new(file),
                range: None
            }));
        assert!(!result.handled);
    }

    #[test]
    fn loops_active_popover_items_with_arrow_keys() {
        let from = ComposerInteractionState {
            popover: ComposerPopoverState::Context {
                query: String::new(),
                active_id: Some("second".to_string()),
            },
            ..create_composer_interaction_state()
        };
        let result = transition_composer(
            &from,
            key("ArrowDown", false, &["first", "second"], None),
            &persisted("", None),
        );
        assert_eq!(
            result.state.popover,
            ComposerPopoverState::Context {
                query: String::new(),
                active_id: Some("first".to_string())
            }
        );
        assert!(result.handled);
    }
}
