//! 1:1 port of `packages/session-ui/src/timeline/projection.ts`.

use crate::schema::model;
use crate::schema::session_error;
use crate::schema::session_message::{
    Assistant, AssistantContent, AssistantTool, Compaction, Idle, IdleOutcome, Info, Shell,
    ToolState, User,
};
use crate::schema::shell;
use crate::session_ui::message::current_tool_state::{
    current_content_default_open, current_tool_failed, current_tool_grouped_read,
    current_tool_has_loaded_files,
};
use crate::session_ui::timeline::detail::{
    TimelineCategory, TimelineDetail, TimelinePlacement, timeline_category,
    timeline_notice_required,
};
pub use crate::session_ui::timeline::timeline_row::{
    self, AssistantPartSpacing, PartGroup, PartRef, TimelineRow, TimelineRowMap,
};
use crate::session_ui::timeline::turn::{TurnRowInput, project_turn_rows, turn_edited};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionRetryAction {
    pub reason: String,
    pub provider: String,
    pub title: String,
    pub message: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

/// Client-level session status (mirrors `@opencode/client/promise` `SessionStatus`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum SessionStatus {
    Idle,
    Busy,
    Retry {
        attempt: u64,
        message: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        action: Option<SessionRetryAction>,
        next: f64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReasoningMode {
    Hidden,
    Compact,
    Full,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserContext {
    pub agent: String,
    pub model: model::Ref,
}

#[derive(Clone, Debug)]
pub struct ContentEntry<'a> {
    pub id: String,
    pub content: &'a AssistantContent,
}

#[derive(Clone, Debug)]
pub enum Entry<'a> {
    Assistant(&'a Assistant),
    Notice(&'a Info),
    Idle(&'a Idle),
}

#[derive(Clone, Debug)]
pub struct TimelineProjectionInput<'a> {
    pub session_messages: &'a [Info],
    pub status: SessionStatus,
    pub reasoning_mode: ReasoningMode,
    pub shell_tool_default_open: bool,
    pub edit_tool_default_open: bool,
    pub timeline_detail: Option<TimelineDetail>,
    pub pending_input_ids: Option<&'a HashSet<String>>,
    pub queued_compaction_ids: &'a [String],
    pub previous_rows: Option<&'a [TimelineRow]>,
}

impl<'a> TimelineProjectionInput<'a> {
    pub fn new(
        session_messages: &'a [Info],
        status: SessionStatus,
        reasoning_mode: ReasoningMode,
    ) -> Self {
        Self {
            session_messages,
            status,
            reasoning_mode,
            shell_tool_default_open: false,
            edit_tool_default_open: false,
            timeline_detail: None,
            pending_input_ids: None,
            queued_compaction_ids: &[],
            previous_rows: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct TimelineProjection {
    pub active_message_id: Option<String>,
    pub assistant_messages_by_parent: HashMap<String, Vec<Assistant>>,
    pub last_assistant_group_key: HashMap<String, String>,
    pub message_by_id: HashMap<String, Info>,
    pub message_row_index: HashMap<String, usize>,
    pub message_last_row_index: HashMap<String, usize>,
    pub row_by_key: HashMap<String, TimelineRow>,
    pub rows: Vec<TimelineRow>,
    pub session_message_by_id: HashMap<String, Info>,
    pub user_context_by_id: HashMap<String, UserContext>,
}

pub struct TurnDisclosure<'a> {
    pub open: &'a dyn Fn(&str) -> Option<bool>,
}

pub struct ReactiveTimelineProjectionInput<'a> {
    pub session_messages: &'a [Info],
    pub status: SessionStatus,
    pub reasoning_mode: ReasoningMode,
    pub shell_tool_default_open: bool,
    pub edit_tool_default_open: bool,
    pub timeline_detail: Option<TimelineDetail>,
    pub pending_input_ids: Option<&'a HashSet<String>>,
    pub queued_compaction_ids: &'a [String],
    pub previous_rows: Option<&'a [TimelineRow]>,
    pub turns: Option<TurnDisclosure<'a>>,
}

#[derive(Clone, Debug)]
pub struct ReactiveTimelineProjection {
    pub active_message_id: Option<String>,
    pub assistant_messages_by_parent: HashMap<String, Vec<Assistant>>,
    pub last_assistant_group_key: HashMap<String, String>,
    pub message_by_id: HashMap<String, Info>,
    pub message_row_index: HashMap<String, usize>,
    pub message_last_row_index: HashMap<String, usize>,
    pub row_by_key: HashMap<String, TimelineRow>,
    pub rows: Vec<TimelineRow>,
    pub session_message_by_id: HashMap<String, Info>,
    pub turn_steps: HashSet<String>,
    pub user_context_by_id: HashMap<String, UserContext>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConstructedRows {
    pub active_message_id: Option<String>,
    pub rows: Vec<TimelineRow>,
}

pub fn create_timeline_projection(input: &TimelineProjectionInput<'_>) -> TimelineProjection {
    let session_message_by_id: HashMap<String, Info> = input
        .session_messages
        .iter()
        .map(|message| (info_id(message).to_owned(), message.clone()))
        .collect();

    let projection = construct_session_message_rows(
        input.session_messages,
        input.reasoning_mode != ReasoningMode::Hidden,
        &input.status,
        input.pending_input_ids,
        input.shell_tool_default_open,
        input.edit_tool_default_open,
        renderable,
        input.timeline_detail.as_ref(),
        input.queued_compaction_ids,
    );

    let rows = reuse_timeline_rows(input.previous_rows, projection.rows);
    let row_by_key: HashMap<String, TimelineRow> = rows
        .iter()
        .map(|row| (timeline_row::key(row), row.clone()))
        .collect();
    let mut message_row_index = HashMap::new();
    let mut message_last_row_index = HashMap::new();
    let mut last_assistant_group_key = HashMap::new();

    for (index, row) in rows.iter().enumerate() {
        let user_id = row.user_message_id();
        message_row_index
            .entry(user_id.to_owned())
            .or_insert(index);
        message_last_row_index.insert(user_id.to_owned(), index);
        if let TimelineRow::AssistantPart { group, .. } = row {
            last_assistant_group_key.insert(user_id.to_owned(), group.key().to_owned());
        }
    }

    TimelineProjection {
        active_message_id: projection.active_message_id,
        assistant_messages_by_parent: index_assistant_messages(input.session_messages),
        last_assistant_group_key,
        message_by_id: session_message_by_id.clone(),
        message_row_index,
        message_last_row_index,
        row_by_key,
        rows,
        session_message_by_id,
        user_context_by_id: index_user_context(input.session_messages),
    }
}

pub fn create_reactive_timeline_projection(
    input: &ReactiveTimelineProjectionInput<'_>,
) -> ReactiveTimelineProjection {
    let session_message_by_id: HashMap<String, Info> = input
        .session_messages
        .iter()
        .map(|message| (info_id(message).to_owned(), message.clone()))
        .collect();
    let user_context_by_id = index_user_context(input.session_messages);
    let assistant_messages_by_parent = index_assistant_messages(input.session_messages);

    let projection = construct_session_message_rows(
        input.session_messages,
        input.reasoning_mode != ReasoningMode::Hidden,
        &input.status,
        input.pending_input_ids,
        input.shell_tool_default_open,
        input.edit_tool_default_open,
        renderable,
        input.timeline_detail.as_ref(),
        input.queued_compaction_ids,
    );

    let active_message_id = projection.active_message_id;
    let (projected_rows, turn_steps) = match &input.turns {
        None => (projection.rows, HashSet::new()),
        Some(turns) => {
            let is_not_idle = !matches!(input.status, SessionStatus::Idle);
            let active_ref = active_message_id.as_deref();
            let working = |id: &str| is_not_idle && active_ref == Some(id);
            let open = |id: &str| (turns.open)(id).unwrap_or_else(|| working(id));
            let edited = |id: &str| {
                assistant_messages_by_parent
                    .get(id)
                    .is_some_and(|msgs| turn_edited(msgs))
            };
            let answer = |row: &TimelineRow| match row {
                TimelineRow::AssistantPart {
                    group: PartGroup::Part { r#ref, .. },
                    ..
                } => matches!(
                    resolve_content(session_message_by_id.get(&r#ref.message_id), &r#ref.part_id),
                    Some(AssistantContent::Text(_))
                ),
                _ => false,
            };
            let turn_input = TurnRowInput {
                open: &open,
                answer: &answer,
                working: &working,
                edited: &edited,
            };
            let result = project_turn_rows(&projection.rows, &turn_input);
            (result.rows, result.steps.into_iter().collect())
        }
    };

    let rows = reuse_timeline_rows(input.previous_rows, projected_rows);
    let row_by_key: HashMap<String, TimelineRow> = rows
        .iter()
        .map(|row| (timeline_row::key(row), row.clone()))
        .collect();
    let mut message_row_index = HashMap::new();
    let mut message_last_row_index = HashMap::new();
    let mut last_assistant_group_key = HashMap::new();

    for (index, row) in rows.iter().enumerate() {
        let user_id = row.user_message_id();
        message_row_index
            .entry(user_id.to_owned())
            .or_insert(index);
        message_last_row_index.insert(user_id.to_owned(), index);
        if let TimelineRow::AssistantPart { group, .. } = row {
            last_assistant_group_key.insert(user_id.to_owned(), group.key().to_owned());
        }
    }

    ReactiveTimelineProjection {
        active_message_id,
        assistant_messages_by_parent,
        last_assistant_group_key,
        message_by_id: session_message_by_id.clone(),
        message_row_index,
        message_last_row_index,
        row_by_key,
        rows,
        session_message_by_id,
        turn_steps,
        user_context_by_id,
    }
}

pub mod timeline {
    pub use super::{
        construct_message_rows, construct_session_message_rows, content_entries, resolve_content,
    };
}

#[allow(clippy::too_many_arguments)]
pub fn construct_session_message_rows<F>(
    messages: &[Info],
    show_reasoning: bool,
    status: &SessionStatus,
    pending_input_ids: Option<&HashSet<String>>,
    shell_tool_default_open: bool,
    edit_tool_default_open: bool,
    is_renderable: F,
    detail: Option<&TimelineDetail>,
    queued_compaction_ids: &[String],
) -> ConstructedRows
where
    F: Fn(&AssistantContent, bool, Option<&TimelineDetail>) -> bool,
{
    struct Turn<'a> {
        id: String,
        user: Option<&'a User>,
        shell: Option<&'a Shell>,
        entries: Vec<Entry<'a>>,
    }

    let mut turns: Vec<Turn<'_>> = Vec::new();
    let mut turn_by_user_id: HashSet<String> = HashSet::new();
    let mut leading: Vec<&Info> = Vec::new();
    let mut current: Option<usize> = None;

    for message in messages {
        if is_notice(message) {
            if let Some(idx) = current {
                turns[idx].entries.push(Entry::Notice(message));
            } else {
                leading.push(message);
            }
            continue;
        }

        match message {
            Info::Shell(shell_msg) => {
                turns.push(Turn {
                    id: shell_msg.id.as_str().to_owned(),
                    user: None,
                    shell: Some(shell_msg),
                    entries: Vec::new(),
                });
                current = Some(turns.len() - 1);
            }
            Info::User(user_msg) => {
                let id = user_msg.id.as_str().to_owned();
                if turn_by_user_id.contains(&id) {
                    continue;
                }
                turn_by_user_id.insert(id.clone());
                turns.push(Turn {
                    id,
                    user: Some(user_msg),
                    shell: None,
                    entries: Vec::new(),
                });
                current = Some(turns.len() - 1);
            }
            Info::Idle(idle) if is_failed_idle(idle) => {
                if let Some(idx) = current {
                    if let Some(Entry::Notice(Info::Compaction(compaction))) =
                        turns[idx].entries.last()
                        && let Compaction::Failed(failed) = compaction.as_ref()
                        && !is_interrupted(Some(&failed.error))
                    {
                        continue;
                    }

                    let last_step = turns[idx]
                        .entries
                        .iter()
                        .rev()
                        .find(|entry| matches!(entry, Entry::Assistant(_) | Entry::Idle(_)));
                    if let Some(Entry::Assistant(assistant)) = last_step
                        && assistant
                            .error
                            .as_ref()
                            .is_some_and(|error| !is_interrupted(Some(error)))
                    {
                        continue;
                    }

                    if turns[idx].shell.is_none() {
                        turns[idx].entries.push(Entry::Idle(idle));
                        continue;
                    }
                }

                turns.push(Turn {
                    id: idle.id.as_str().to_owned(),
                    user: None,
                    shell: None,
                    entries: vec![Entry::Idle(idle)],
                });
                current = Some(turns.len() - 1);
            }
            Info::Assistant(assistant) => {
                if let Some(idx) = current {
                    if turns[idx].user.is_some() {
                        turns[idx].entries.push(Entry::Assistant(assistant));
                        continue;
                    }
                    if turns[idx].user.is_none() && turns[idx].shell.is_none() {
                        turns[idx].entries.push(Entry::Assistant(assistant));
                        continue;
                    }
                }

                turns.push(Turn {
                    id: assistant.id.as_str().to_owned(),
                    user: None,
                    shell: None,
                    entries: vec![Entry::Assistant(assistant)],
                });
                current = Some(turns.len() - 1);
            }
            _ => {}
        }
    }

    let active_message_id = turns
        .iter()
        .rev()
        .find(|turn| {
            pending_input_ids.is_none_or(|ids| !ids.contains(&turn.id))
                || turn
                    .entries
                    .iter()
                    .any(|entry| matches!(entry, Entry::Idle(_)))
        })
        .or_else(|| turns.last())
        .map(|turn| turn.id.clone());

    let visible_notice = |message: &Info| {
        detail.is_none_or(|d| {
            d.notices.placement != TimelinePlacement::Hidden || timeline_notice_required(message)
        })
    };

    let visible_turns: Vec<&Turn<'_>> = match detail {
        Some(d) => turns
            .iter()
            .filter(|turn| {
                if turn.user.is_some() {
                    return true;
                }
                if let Some(sh) = turn.shell
                    && (d.shell.placement != TimelinePlacement::Hidden || shell_failed(sh))
                {
                    return true;
                }
                turn.entries.iter().any(|entry| match entry {
                    Entry::Notice(notice) => visible_notice(notice),
                    Entry::Idle(_) => true,
                    Entry::Assistant(assistant) => {
                        assistant.error.is_some()
                            || assistant.retry.is_some()
                            || assistant
                                .content
                                .iter()
                                .any(|content| is_renderable(content, show_reasoning, detail))
                    }
                })
            })
            .collect(),
        None => turns.iter().collect(),
    };

    let mut rows: Vec<TimelineRow> = Vec::new();
    let first_turn_id = turns.first().map(|t| t.id.as_str());
    for message in leading {
        if visible_notice(message) {
            let msg_id = info_id(message).to_owned();
            rows.push(TimelineRow::Notice {
                user_message_id: first_turn_id.unwrap_or(&msg_id).to_owned(),
                message_id: msg_id,
            });
        }
    }

    for (index, turn) in visible_turns.iter().enumerate() {
        if let Some(sh) = turn.shell {
            if index > 0 {
                rows.push(TimelineRow::TurnGap {
                    user_message_id: turn.id.clone(),
                });
            }
            if detail.is_none_or(|d| {
                d.shell.placement != TimelinePlacement::Hidden || shell_failed(sh)
            }) {
                rows.push(TimelineRow::Shell {
                    user_message_id: turn.id.clone(),
                    message_id: sh.id.as_str().to_owned(),
                });
            }
            for entry in &turn.entries {
                if let Entry::Notice(notice) = entry
                    && visible_notice(notice)
                {
                    rows.push(TimelineRow::Notice {
                        user_message_id: turn.id.clone(),
                        message_id: info_id(notice).to_owned(),
                    });
                }
            }
            continue;
        }

        let turn_rows = construct_message_rows(
            turn.user,
            &turn.id,
            &turn.entries,
            index,
            show_reasoning,
            status,
            active_message_id.as_deref() == Some(turn.id.as_str()),
            shell_tool_default_open,
            edit_tool_default_open,
            &is_renderable,
            detail,
        );
        rows.extend(turn_rows);
    }

    // Like the TUI, a queued compaction waits after the active turn and ahead of every undelivered input:
    // steers, which own turns, and synthetic notices, which ride at the end of the active one.
    let pending_at = rows.iter().position(|row| {
        let user_pending = pending_input_ids.is_some_and(|ids| ids.contains(row.user_message_id()));
        let notice_pending = matches!(row, TimelineRow::Notice { message_id, .. } if pending_input_ids.is_some_and(|ids| ids.contains(message_id)));
        user_pending || notice_pending
    });

    if !queued_compaction_ids.is_empty() {
        let insert_at = pending_at.unwrap_or(rows.len());
        let queued_rows = queued_compaction_ids.iter().map(|inbox_id| {
            TimelineRow::CompactionQueued {
                user_message_id: active_message_id
                    .clone()
                    .unwrap_or_else(|| inbox_id.clone()),
                inbox_id: inbox_id.clone(),
            }
        });
        rows.splice(insert_at..insert_at, queued_rows);
    }

    let final_rows = match detail {
        Some(d) => {
            let separate: HashSet<String> = messages
                .iter()
                .filter_map(|message| match message {
                    Info::Compaction(_) | Info::ModelSwitched(_) | Info::LocationSwitched(_) => {
                        Some(info_id(message).to_owned())
                    }
                    _ => None,
                })
                .collect();
            group_messages(rows, d, &separate)
        }
        None => rows,
    };

    ConstructedRows {
        active_message_id,
        rows: final_rows,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn construct_message_rows<F>(
    user_message: Option<&User>,
    turn_id: &str,
    entries: &[Entry<'_>],
    index: usize,
    show_reasoning: bool,
    status: &SessionStatus,
    is_active: bool,
    shell_tool_default_open: bool,
    edit_tool_default_open: bool,
    is_renderable: F,
    detail: Option<&TimelineDetail>,
) -> Vec<TimelineRow>
where
    F: Fn(&AssistantContent, bool, Option<&TimelineDetail>) -> bool,
{
    let mut rows: Vec<TimelineRow> = Vec::new();
    let assistant_messages: Vec<(usize, &Assistant)> = entries
        .iter()
        .enumerate()
        .filter_map(|(i, entry)| match entry {
            Entry::Assistant(msg) => Some((i, *msg)),
            _ => None,
        })
        .collect();
    let last_assistant_entry = assistant_messages.last().copied();
    let last_assistant = last_assistant_entry.map(|(_, msg)| msg);
    let last_step_index = entries
        .iter()
        .rposition(|entry| matches!(entry, Entry::Assistant(_) | Entry::Idle(_)));
    let last_step = last_step_index.map(|i| &entries[i]);
    let previous_user_message = index > 0;
    let compaction = entries
        .iter()
        .any(|entry| matches!(entry, Entry::Notice(Info::Compaction(_))));
    let last_content_index = last_assistant.and_then(|msg| msg.content.len().checked_sub(1));
    let last_content = last_assistant.and_then(|msg| msg.content.last());

    let working = is_active
        && matches!(status, SessionStatus::Busy)
        && matches!(last_step, Some(Entry::Assistant(_)))
        && last_assistant.is_some_and(|msg| {
            msg.time.completed.is_none() && msg.error.is_none() && msg.retry.is_none()
        });

    let thinking = working
        && detail.map_or(show_reasoning, |d| {
            d.thinking.placement == TimelinePlacement::Separate
        })
        && matches!(
            last_content,
            Some(AssistantContent::Reasoning(reasoning))
                if reasoning.time.is_none_or(|t| t.completed.is_none())
        );

    let thought_only = working
        && detail.is_some_and(|d| d.thinking.placement == TimelinePlacement::Grouped)
        && assistant_messages.iter().all(|(_, message)| {
            message.content.iter().all(|content| {
                matches!(content, AssistantContent::Reasoning(_))
                    || !is_renderable(content, show_reasoning, detail)
            })
        });

    if previous_user_message {
        rows.push(TimelineRow::TurnGap {
            user_message_id: turn_id.to_owned(),
        });
    }

    if user_message.is_some() {
        rows.push(TimelineRow::UserMessage {
            user_message_id: turn_id.to_owned(),
        });
    }

    let mut assistant_group_index: usize = 0;
    let mut previous_assistant_tool = false;

    // An assistant message can produce several rows because its content parts are
    // rendered separately. Notices end a segment so none of those rows cross it.
    let mut append_assistant_segment =
        |rows: &mut Vec<TimelineRow>, segment: &[(usize, &Assistant)]| {
            if thought_only {
                return;
            }

            let mut refs: Vec<ContentItem<'_>> = Vec::new();
            for (message_index, (entry_idx, message)) in segment.iter().enumerate() {
                let is_last_assistant_msg =
                    last_assistant_entry.is_some_and(|(last_idx, _)| last_idx == *entry_idx);
                for (content_idx, entry) in content_entries(message).into_iter().enumerate() {
                    let is_live_last_content = thinking
                        && is_last_assistant_msg
                        && last_content_index == Some(content_idx);
                    if is_renderable(entry.content, show_reasoning, detail)
                        && !is_live_last_content
                    {
                        refs.push(ContentItem {
                            message_id: message.id.as_str().to_owned(),
                            message_index,
                            part_id: entry.id,
                            content: entry.content,
                        });
                    }
                }
            }

            let interrupted_at = segment
                .iter()
                .position(|(_, message)| is_interrupted(message.error.as_ref()));

            let (before, after): (Vec<ContentItem<'_>>, Vec<ContentItem<'_>>) = match interrupted_at
            {
                None => (refs, Vec::new()),
                Some(at) => refs
                    .into_iter()
                    .partition(|item| item.message_index <= at),
            };

            let mut append_groups = |rows: &mut Vec<TimelineRow>, items: &[ContentItem<'_>]| {
                let mut offset = 0usize;
                for group in
                    group_content(items, shell_tool_default_open, edit_tool_default_open, detail)
                {
                    let tool = !matches!(group, PartGroup::Part { .. })
                        || items.get(offset).is_none_or(|item| {
                            !matches!(item.content, AssistantContent::Text(_))
                        });
                    offset += match &group {
                        PartGroup::Part { .. } => 1,
                        PartGroup::Context { refs, .. }
                        | PartGroup::File { refs, .. }
                        | PartGroup::Read { refs, .. } => refs.len(),
                    };
                    let spacing = if assistant_group_index > 0 {
                        Some(if previous_assistant_tool && tool {
                            AssistantPartSpacing::Tool
                        } else {
                            AssistantPartSpacing::Content
                        })
                    } else {
                        None
                    };
                    rows.push(TimelineRow::AssistantPart {
                        user_message_id: turn_id.to_owned(),
                        group,
                        previous_assistant_part: assistant_group_index > 0,
                        spacing,
                    });
                    assistant_group_index += 1;
                    previous_assistant_tool = tool;
                }
            };

            append_groups(rows, &before);

            if interrupted_at.is_some() {
                if !compaction
                    && detail.is_none_or(|d| d.notices.placement != TimelinePlacement::Hidden)
                {
                    rows.push(TimelineRow::TurnDivider {
                        user_message_id: turn_id.to_owned(),
                    });
                }
                append_groups(rows, &after);
            }

            let segment_ends_with_last = segment.last().map(|(i, _)| *i)
                == last_assistant_entry.map(|(i, _)| i);
            if !segment_ends_with_last {
                return;
            }

            // The live reasoning row closes its own step, so notices that arrive meanwhile follow it.
            if thinking
                && let Some(last_msg) = last_assistant
                && let Some(last_entry) = content_entries(last_msg).last()
            {
                rows.push(TimelineRow::Thinking {
                    user_message_id: turn_id.to_owned(),
                    r#ref: PartRef {
                        message_id: last_msg.id.as_str().to_owned(),
                        part_id: last_entry.id.clone(),
                    },
                });
            }

            if !matches!(last_step, Some(Entry::Assistant(_))) {
                return;
            }

            if is_active && last_assistant.is_some_and(|msg| msg.retry.is_some()) {
                rows.push(TimelineRow::Retry {
                    user_message_id: turn_id.to_owned(),
                });
            } else if let Some(error) = last_assistant.and_then(|msg| msg.error.as_ref())
                && !is_interrupted(Some(error))
            {
                rows.push(TimelineRow::Error {
                    user_message_id: turn_id.to_owned(),
                    text: unwrap_error_message(&error.message),
                });
            }
        };

    let mut assistant_segment: Vec<(usize, &Assistant)> = Vec::new();
    for (entry_idx, entry) in entries.iter().enumerate() {
        match entry {
            Entry::Assistant(msg) => {
                assistant_segment.push((entry_idx, msg));
            }
            Entry::Idle(idle) => {
                append_assistant_segment(&mut rows, &assistant_segment);
                assistant_segment.clear();
                if last_step_index == Some(entry_idx)
                    && let Some(error) = idle.error.as_ref()
                {
                    rows.push(TimelineRow::Error {
                        user_message_id: turn_id.to_owned(),
                        text: unwrap_error_message(&error.message),
                    });
                }
            }
            Entry::Notice(notice) => {
                if detail.is_some_and(|d| d.notices.placement == TimelinePlacement::Hidden)
                    && !timeline_notice_required(notice)
                {
                    continue;
                }
                append_assistant_segment(&mut rows, &assistant_segment);
                assistant_segment.clear();
                rows.push(TimelineRow::Notice {
                    user_message_id: turn_id.to_owned(),
                    message_id: info_id(notice).to_owned(),
                });
            }
        }
    }
    append_assistant_segment(&mut rows, &assistant_segment);

    rows
}

pub fn resolve_content<'a>(message: Option<&'a Info>, part_id: &str) -> Option<&'a AssistantContent> {
    let Info::Assistant(assistant) = message? else {
        return None;
    };
    resolve_assistant_content(assistant, part_id)
}

pub fn resolve_assistant_content<'a>(
    message: &'a Assistant,
    part_id: &str,
) -> Option<&'a AssistantContent> {
    let mut text_ordinal = 0usize;
    let mut reasoning_ordinal = 0usize;

    for content in &message.content {
        let matches = match content {
            AssistantContent::Tool(tool) => tool.id == part_id,
            AssistantContent::Text(_) => {
                let id = format!("{}:text:{text_ordinal}", message.id.as_str());
                text_ordinal += 1;
                id == part_id
            }
            AssistantContent::Reasoning(_) => {
                let id = format!("{}:reasoning:{reasoning_ordinal}", message.id.as_str());
                reasoning_ordinal += 1;
                id == part_id
            }
        };
        if matches {
            return Some(content);
        }
    }
    None
}

pub fn content_entries(message: &Assistant) -> Vec<ContentEntry<'_>> {
    let mut text_ordinal = 0usize;
    let mut reasoning_ordinal = 0usize;

    message
        .content
        .iter()
        .map(|content| {
            let id = match content {
                AssistantContent::Tool(tool) => tool.id.clone(),
                AssistantContent::Text(_) => {
                    let id = format!("{}:text:{text_ordinal}", message.id.as_str());
                    text_ordinal += 1;
                    id
                }
                AssistantContent::Reasoning(_) => {
                    let id = format!("{}:reasoning:{reasoning_ordinal}", message.id.as_str());
                    reasoning_ordinal += 1;
                    id
                }
            };
            ContentEntry { id, content }
        })
        .collect()
}

fn info_id(message: &Info) -> &str {
    match message {
        Info::AgentSwitched(m) => m.id.as_str(),
        Info::ModelSwitched(m) => m.id.as_str(),
        Info::LocationSwitched(m) => m.id.as_str(),
        Info::User(m) => m.id.as_str(),
        Info::Synthetic(m) => m.id.as_str(),
        Info::System(m) => m.id.as_str(),
        Info::Skill(m) => m.id.as_str(),
        Info::Shell(m) => m.id.as_str(),
        Info::Assistant(m) => m.id.as_str(),
        Info::Compaction(m) => match m.as_ref() {
            Compaction::Running(c) => c.id.as_str(),
            Compaction::Completed(c) => c.id.as_str(),
            Compaction::Failed(c) => c.id.as_str(),
        },
        Info::Idle(m) => m.id.as_str(),
    }
}

fn is_interrupted(error: Option<&session_error::Error>) -> bool {
    let Some(error) = error else {
        return false;
    };
    let lower = error.r#type.to_ascii_lowercase();
    lower.contains("abort") || lower.contains("interrupt")
}

fn is_failed_idle(idle: &Idle) -> bool {
    idle.outcome == IdleOutcome::Failed && idle.error.is_some()
}

fn shell_failed(message: &Shell) -> bool {
    message.status == shell::Status::Timeout
        || (message.status == shell::Status::Exited && message.exit.is_some_and(|code| code != 0.0))
}

fn group_messages(
    rows: Vec<TimelineRow>,
    detail: &TimelineDetail,
    separate: &HashSet<String>,
) -> Vec<TimelineRow> {
    let mut result: Vec<TimelineRow> = Vec::with_capacity(rows.len());

    for row in rows {
        let prev_is_assistant_part =
            matches!(result.last(), Some(TimelineRow::AssistantPart { .. }));
        let prev_is_assistant_or_error = matches!(
            result.last(),
            Some(TimelineRow::AssistantPart { .. } | TimelineRow::Error { .. })
        );

        let current = match &row {
            TimelineRow::Notice {
                user_message_id,
                message_id,
            } if detail.notices.placement == TimelinePlacement::Grouped
                && !separate.contains(message_id) =>
            {
                TimelineRow::AssistantPart {
                    user_message_id: user_message_id.clone(),
                    previous_assistant_part: prev_is_assistant_part,
                    spacing: if prev_is_assistant_or_error {
                        Some(AssistantPartSpacing::Tool)
                    } else {
                        None
                    },
                    group: PartGroup::Context {
                        key: format!("message:{message_id}"),
                        refs: vec![PartRef {
                            message_id: message_id.clone(),
                            part_id: message_id.clone(),
                        }],
                    },
                }
            }
            TimelineRow::Shell {
                user_message_id,
                message_id,
            } if detail.shell.placement == TimelinePlacement::Grouped
                && !separate.contains(message_id) =>
            {
                TimelineRow::AssistantPart {
                    user_message_id: user_message_id.clone(),
                    previous_assistant_part: prev_is_assistant_part,
                    spacing: if prev_is_assistant_or_error {
                        Some(AssistantPartSpacing::Tool)
                    } else {
                        None
                    },
                    group: PartGroup::Context {
                        key: format!("message:{message_id}"),
                        refs: vec![PartRef {
                            message_id: message_id.clone(),
                            part_id: message_id.clone(),
                        }],
                    },
                }
            }
            _ => row,
        };

        let merged = if let (
            Some(TimelineRow::AssistantPart {
                user_message_id: prev_user,
                group: PartGroup::Context { refs: prev_refs, .. },
                ..
            }),
            TimelineRow::AssistantPart {
                user_message_id: curr_user,
                group: PartGroup::Context { refs: curr_refs, .. },
                ..
            },
        ) = (result.last_mut(), &current)
            && prev_user == curr_user
        {
            prev_refs.extend(curr_refs.iter().cloned());
            true
        } else {
            false
        };

        if !merged {
            result.push(current);
        }
    }

    result
}

struct PriorGroup<'a> {
    index: usize,
    row: &'a TimelineRow,
    group_key: &'a str,
}

pub fn reuse_timeline_rows(
    previous: Option<&[TimelineRow]>,
    rows: Vec<TimelineRow>,
) -> Vec<TimelineRow> {
    let Some(previous) = previous.filter(|p| !p.is_empty()) else {
        return rows;
    };

    let by_key: HashMap<String, &TimelineRow> = previous
        .iter()
        .map(|row| (timeline_row::key(row), row))
        .collect();

    let mut group_by_part: HashMap<String, PriorGroup<'_>> = HashMap::new();
    for (index, row) in previous.iter().enumerate() {
        if let TimelineRow::AssistantPart { group, .. } = row {
            let refs = match group {
                PartGroup::Part { .. } => continue,
                PartGroup::Context { refs, .. }
                | PartGroup::File { refs, .. }
                | PartGroup::Read { refs, .. } => refs,
            };
            let group_key = group.key();
            for part_ref in refs {
                group_by_part.insert(
                    group_part_key(part_ref),
                    PriorGroup {
                        index,
                        row,
                        group_key,
                    },
                );
            }
        }
    }

    let mut reserved: HashMap<String, usize> = HashMap::new();
    for (index, row) in rows.iter().enumerate() {
        if let TimelineRow::AssistantPart { group, .. } = row {
            if matches!(group, PartGroup::Part { .. }) {
                continue;
            }
            let key = timeline_row::key(row);
            if by_key.contains_key(&key) {
                reserved.entry(key).or_insert(index);
            }
        }
    }

    let mut claimed: HashSet<String> = HashSet::new();
    let next: Vec<TimelineRow> = rows
        .into_iter()
        .enumerate()
        .map(|(index, input)| {
            let row = stabilize_group_key(&group_by_part, &reserved, input, index, &mut claimed);
            let key = timeline_row::key(&row);
            match by_key.get(&key) {
                Some(&existing) if timeline_row::equals(existing, &row) => existing.clone(),
                _ => row,
            }
        })
        .collect();

    if previous.len() == next.len() && previous.iter().zip(next.iter()).all(|(a, b)| a == b) {
        return previous.to_vec();
    }

    next
}

fn decode_local_agent(metadata: Option<&Map<String, Value>>) -> Option<String> {
    metadata?
        .get("agent")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

fn decode_local_model(metadata: Option<&Map<String, Value>>) -> Option<model::Ref> {
    let model_obj = metadata?.get("model")?.as_object()?;
    let provider_id = model_obj.get("providerID")?.as_str()?;
    let id = model_obj
        .get("id")
        .and_then(Value::as_str)
        .or_else(|| model_obj.get("modelID").and_then(Value::as_str))?;
    let variant = model_obj
        .get("variant")
        .and_then(Value::as_str)
        .map(|s| model::VariantID(s.to_owned()));
    Some(model::Ref {
        id: crate::schema::model::ID::make(id),
        provider_id: crate::schema::provider::ID::make(provider_id),
        connection: None,
        variant,
    })
}

fn index_user_context(messages: &[Info]) -> HashMap<String, UserContext> {
    let mut result = HashMap::new();
    let mut agent = String::new();
    let mut model = model::Ref {
        id: crate::schema::model::ID::make(""),
        provider_id: crate::schema::provider::ID::make(""),
        connection: None,
        variant: None,
    };
    let mut user_id: Option<String> = None;

    for message in messages {
        match message {
            Info::AgentSwitched(switched) => {
                agent = switched.agent.as_str().to_owned();
            }
            Info::ModelSwitched(switched) => {
                model = switched.model.clone();
            }
            Info::User(user) => {
                let id = user.id.as_str().to_owned();
                user_id = Some(id.clone());
                let resolved_agent =
                    decode_local_agent(user.metadata.as_ref()).unwrap_or_else(|| agent.clone());
                let resolved_model =
                    decode_local_model(user.metadata.as_ref()).unwrap_or_else(|| model.clone());
                result.insert(
                    id,
                    UserContext {
                        agent: resolved_agent,
                        model: resolved_model,
                    },
                );
            }
            Info::Shell(_) => {
                user_id = None;
            }
            Info::Assistant(assistant) => {
                agent = assistant.agent.as_str().to_owned();
                model = assistant.model.clone();
                if let Some(ref uid) = user_id {
                    result.insert(
                        uid.clone(),
                        UserContext {
                            agent: agent.clone(),
                            model: model.clone(),
                        },
                    );
                }
            }
            _ => {}
        }
    }

    result
}

fn index_assistant_messages(messages: &[Info]) -> HashMap<String, Vec<Assistant>> {
    let mut result: HashMap<String, Vec<Assistant>> = HashMap::new();
    let mut user_id: Option<String> = None;

    for message in messages {
        match message {
            Info::User(user) => {
                user_id = Some(user.id.as_str().to_owned());
            }
            Info::Shell(_) => {
                user_id = None;
            }
            Info::Assistant(assistant) => {
                let uid = user_id.get_or_insert_with(|| assistant.id.as_str().to_owned());
                result
                    .entry(uid.clone())
                    .or_default()
                    .push((**assistant).clone());
            }
            _ => {}
        }
    }

    result
}

fn stabilize_group_key(
    group_by_part: &HashMap<String, PriorGroup<'_>>,
    reserved: &HashMap<String, usize>,
    row: TimelineRow,
    row_index: usize,
    claimed: &mut HashSet<String>,
) -> TimelineRow {
    let TimelineRow::AssistantPart {
        user_message_id,
        group,
        previous_assistant_part,
        spacing,
    } = row
    else {
        return row;
    };

    let refs = match &group {
        PartGroup::Part { .. } => {
            return TimelineRow::AssistantPart {
                user_message_id,
                group,
                previous_assistant_part,
                spacing,
            };
        }
        PartGroup::Context { refs, .. }
        | PartGroup::File { refs, .. }
        | PartGroup::Read { refs, .. } => refs,
    };

    let mut existing: Option<&PriorGroup<'_>> = None;
    for part_ref in refs {
        let Some(candidate) = group_by_part.get(&group_part_key(part_ref)) else {
            continue;
        };
        let candidate_key = timeline_row::key(candidate.row);
        if claimed.contains(&candidate_key) {
            continue;
        }
        if let Some(&owner) = reserved.get(&candidate_key)
            && owner != row_index
        {
            continue;
        }
        if existing.is_none_or(|best| candidate.index < best.index) {
            existing = Some(candidate);
        }
    }

    let Some(existing) = existing else {
        return TimelineRow::AssistantPart {
            user_message_id,
            group,
            previous_assistant_part,
            spacing,
        };
    };

    claimed.insert(timeline_row::key(existing.row));
    if group.key() == existing.group_key {
        return TimelineRow::AssistantPart {
            user_message_id,
            group,
            previous_assistant_part,
            spacing,
        };
    }

    let new_key = existing.group_key.to_owned();
    let updated_group = match group {
        PartGroup::Part { .. } => unreachable!(),
        PartGroup::Context { refs, .. } => PartGroup::Context { key: new_key, refs },
        PartGroup::File { refs, .. } => PartGroup::File { key: new_key, refs },
        PartGroup::Read { refs, .. } => PartGroup::Read { key: new_key, refs },
    };

    TimelineRow::AssistantPart {
        user_message_id,
        group: updated_group,
        previous_assistant_part,
        spacing,
    }
}

// Part refs are globally unique; keying by the turn would break reuse when a
// page-boundary turn regroups under its real user message after a history prepend.
fn group_part_key(part_ref: &PartRef) -> String {
    format!("{}:{}", part_ref.message_id, part_ref.part_id)
}

fn detail_placement(detail: &TimelineDetail, category: TimelineCategory) -> TimelinePlacement {
    match category {
        TimelineCategory::Shell => detail.shell.placement,
        TimelineCategory::Edit => detail.edit.placement,
        TimelineCategory::Thinking => detail.thinking.placement,
        TimelineCategory::Subagents => detail.subagents.placement,
        TimelineCategory::Notices => detail.notices.placement,
        TimelineCategory::Tools => detail.tools.placement,
    }
}

fn renderable(
    content: &AssistantContent,
    show_reasoning: bool,
    detail: Option<&TimelineDetail>,
) -> bool {
    match content {
        AssistantContent::Text(text) => !js_trim(&text.text).is_empty(),
        AssistantContent::Reasoning(reasoning) => {
            let allowed = detail.map_or(show_reasoning, |d| {
                d.thinking.placement != TimelinePlacement::Hidden
            });
            allowed && !js_trim(&reasoning.text).is_empty()
        }
        AssistantContent::Tool(tool) => {
            if detail.is_some() && current_tool_failed(tool) {
                return true;
            }
            if tool.name == "todowrite" {
                return false;
            }
            if tool.name == "question" {
                return !matches!(tool.state, ToolState::Streaming(_) | ToolState::Running(_));
            }
            if let Some(d) = detail
                && let Some(cat) = timeline_category(content)
                && detail_placement(d, cat) == TimelinePlacement::Hidden
            {
                return false;
            }
            true
        }
    }
}

struct ContentItem<'a> {
    message_id: String,
    message_index: usize,
    part_id: String,
    content: &'a AssistantContent,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GroupKind {
    Context,
    File,
    Read,
}

struct AdjacentGroup {
    kind: GroupKind,
    refs: Vec<PartRef>,
    tools: bool,
}

fn group_content(
    items: &[ContentItem<'_>],
    shell_tool_default_open: bool,
    edit_tool_default_open: bool,
    detail: Option<&TimelineDetail>,
) -> Vec<PartGroup> {
    let mut groups: Vec<PartGroup> = Vec::new();
    let mut adjacent: Option<AdjacentGroup> = None;

    let flush = |adjacent: &mut Option<AdjacentGroup>, groups: &mut Vec<PartGroup>| {
        let Some(current) = adjacent.take() else {
            return;
        };
        let Some(first) = current.refs.first() else {
            return;
        };

        if !current.tools && detail.is_none() {
            for part_ref in current.refs {
                groups.push(PartGroup::Part {
                    key: format!("part:{}:{}", part_ref.message_id, part_ref.part_id),
                    r#ref: part_ref,
                });
            }
            return;
        }

        let key = match current.kind {
            GroupKind::Context => format!("context:{}:{}", first.message_id, first.part_id),
            GroupKind::File | GroupKind::Read => {
                format!("part:{}:{}", first.message_id, first.part_id)
            }
        };
        let group = match current.kind {
            GroupKind::Context => PartGroup::Context {
                key,
                refs: current.refs,
            },
            GroupKind::File => PartGroup::File {
                key,
                refs: current.refs,
            },
            GroupKind::Read => PartGroup::Read {
                key,
                refs: current.refs,
            },
        };
        groups.push(group);
    };

    for item in items {
        let has_context_group = adjacent
            .as_ref()
            .is_some_and(|adj| adj.kind == GroupKind::Context && adj.tools);
        let kind = content_group_type(
            item.content,
            shell_tool_default_open,
            edit_tool_default_open,
            has_context_group,
            detail,
        );

        if let Some(kind) = kind {
            if adjacent.as_ref().is_some_and(|adj| adj.kind != kind) {
                flush(&mut adjacent, &mut groups);
            }
            let entry = adjacent.get_or_insert_with(|| AdjacentGroup {
                kind,
                refs: Vec::new(),
                tools: false,
            });
            entry.tools |= matches!(item.content, AssistantContent::Tool(_));
            entry.refs.push(PartRef {
                message_id: item.message_id.clone(),
                part_id: item.part_id.clone(),
            });
            continue;
        }

        flush(&mut adjacent, &mut groups);
        groups.push(PartGroup::Part {
            key: format!("part:{}:{}", item.message_id, item.part_id),
            r#ref: PartRef {
                message_id: item.message_id.clone(),
                part_id: item.part_id.clone(),
            },
        });
    }
    flush(&mut adjacent, &mut groups);

    groups
}

fn content_group_type(
    content: &AssistantContent,
    shell_expanded: bool,
    edit_expanded: bool,
    has_context_group: bool,
    detail: Option<&TimelineDetail>,
) -> Option<GroupKind> {
    match content {
        AssistantContent::Tool(tool) => tool_group_type(
            content,
            tool,
            shell_expanded,
            edit_expanded,
            has_context_group,
            detail,
        ),
        AssistantContent::Reasoning(_) => {
            if detail.is_some_and(|d| d.thinking.placement != TimelinePlacement::Grouped) {
                None
            } else {
                Some(GroupKind::Context)
            }
        }
        AssistantContent::Text(_) => None,
    }
}

fn tool_group_type(
    content: &AssistantContent,
    tool: &AssistantTool,
    shell_expanded: bool,
    edit_expanded: bool,
    has_context_group: bool,
    detail: Option<&TimelineDetail>,
) -> Option<GroupKind> {
    if let Some(d) = detail {
        if tool.name == "question" && !current_tool_failed(tool) {
            return None;
        }
        let category = timeline_category(content)?;
        if detail_placement(d, category) == TimelinePlacement::Grouped {
            return Some(GroupKind::Context);
        }
        if current_tool_grouped_read(tool) {
            return Some(GroupKind::Read);
        }
        if current_tool_failed(tool) {
            return None;
        }
        if matches!(tool.name.as_str(), "patch" | "edit" | "write") {
            return Some(GroupKind::File);
        }
        return None;
    }

    if tool.name == "question" || current_tool_has_loaded_files(tool) {
        return None;
    }

    if matches!(tool.state, ToolState::Error(_)) {
        if matches!(tool.name.as_str(), "shell" | "execute") && shell_expanded {
            return None;
        }
        if matches!(tool.name.as_str(), "edit" | "write" | "patch") && edit_expanded {
            return None;
        }
        return Some(GroupKind::Context);
    }

    let metadata_running = match &tool.state {
        ToolState::Running(s) => s.metadata.get("status").and_then(Value::as_str) == Some("running"),
        ToolState::Completed(s) => s
            .metadata
            .as_ref()
            .and_then(|m| m.get("status"))
            .and_then(Value::as_str)
            == Some("running"),
        ToolState::Error(s) => s
            .metadata
            .as_ref()
            .and_then(|m| m.get("status"))
            .and_then(Value::as_str)
            == Some("running"),
        ToolState::Streaming(_) => false,
    };

    if !has_context_group
        && (!matches!(tool.state, ToolState::Completed(_)) || metadata_running)
        && matches!(tool.name.as_str(), "shell" | "execute" | "subagent")
    {
        return None;
    }

    if current_content_default_open(content, shell_expanded, edit_expanded) != Some(true) {
        return Some(GroupKind::Context);
    }

    if matches!(tool.name.as_str(), "patch" | "edit" | "write") {
        return Some(GroupKind::File);
    }

    None
}

#[derive(Clone, Debug)]
struct HeadingMatch {
    index: usize,
    value: String,
}

static CRLF_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\r\n?").unwrap());
static HTML_HEADING_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<h[1-6][^>]*>(.*?)</h[1-6]>").unwrap());
static HTML_TAG_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]+>").unwrap());
static ATX_HEADING_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^[ \t\f\v\u{00A0}]{0,3}#{1,6}[ \t]+(.+?)(?:[ \t]+#+[ \t]*)?$").unwrap());
static SETEXT_HEADING_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^([^\n]+)\n(?:=+|-+)[ \t\f\v\u{00A0}]*$").unwrap());
static CODE_SPAN_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"`([^`]+)`").unwrap());
static MD_LINK_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^\]]+)\]\([^)]+\)").unwrap());
static EMPHASIS_CHARS_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[*_~]+").unwrap());
static ERROR_PREFIX_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^Error:\s*").unwrap());

pub fn reasoning_heading(text: &str) -> Option<String> {
    let markdown = CRLF_RE.replace_all(text, "\n");
    let html = last_heading(&markdown, &HTML_HEADING_RE, Some(|v: &str| {
        HTML_TAG_RE.replace_all(v, " ").into_owned()
    }));
    let atx = last_heading(&markdown, &ATX_HEADING_RE, None::<fn(&str) -> String>);
    let setext = last_heading(&markdown, &SETEXT_HEADING_RE, None::<fn(&str) -> String>);
    let strong = last_strong_heading(&markdown);

    let mut latest: Option<HeadingMatch> = None;
    for candidate in [html, atx, strong].into_iter().flatten() {
        if latest
            .as_ref()
            .is_none_or(|best| candidate.index >= best.index)
        {
            latest = Some(candidate);
        }
    }

    latest.or(setext).map(|m| m.value)
}

fn last_heading<F>(markdown: &str, pattern: &Regex, transform: Option<F>) -> Option<HeadingMatch>
where
    F: Fn(&str) -> String,
{
    let mut best: Option<HeadingMatch> = None;
    for captures in pattern.captures_iter(markdown) {
        let Some(whole) = captures.get(0) else {
            continue;
        };
        let raw = captures
            .get(1)
            .or_else(|| captures.get(2))
            .map_or("", |m| m.as_str());
        let transformed = match &transform {
            Some(f) => f(raw),
            None => raw.to_owned(),
        };
        let value = clean_heading(&transformed);
        if !value.is_empty() {
            best = Some(HeadingMatch {
                index: whole.start(),
                value,
            });
        }
    }
    best
}

fn last_strong_heading(markdown: &str) -> Option<HeadingMatch> {
    let mut best: Option<HeadingMatch> = None;
    let mut offset = 0usize;

    for raw_line in markdown.split('\n') {
        let line_start = offset;
        offset += raw_line.len() + 1;
        let trimmed = js_trim(raw_line);
        let inner = trimmed
            .strip_prefix("**")
            .and_then(|s| s.strip_suffix("**"))
            .filter(|s| !s.is_empty() && !s.contains("**"))
            .or_else(|| {
                trimmed
                    .strip_prefix("__")
                    .and_then(|s| s.strip_suffix("__"))
                    .filter(|s| !s.is_empty() && !s.contains("__"))
            });
        if let Some(raw) = inner {
            let value = clean_heading(raw);
            if !value.is_empty() {
                best = Some(HeadingMatch {
                    index: line_start,
                    value,
                });
            }
        }
    }

    best
}

fn clean_heading(value: &str) -> String {
    let no_code = CODE_SPAN_RE.replace_all(value, "$1");
    let no_links = MD_LINK_RE.replace_all(&no_code, "$1");
    let no_emph = EMPHASIS_CHARS_RE.replace_all(&no_links, "");
    js_trim(&no_emph).to_owned()
}

pub fn unwrap_error_message(message: &str) -> String {
    let stripped = ERROR_PREFIX_RE.replace(message, "");
    let text = js_trim(&stripped);

    let parse = |value: &str| serde_json::from_str::<Value>(value).ok();
    // A JSON string that itself holds JSON is unwrapped once.
    let read = |value: &str| {
        let first = parse(value)?;
        match first {
            Value::String(inner) => parse(js_trim(&inner)),
            other => Some(other),
        }
    };

    let whole = read(text);
    let json = match whole {
        Some(v) => Some(v),
        None => match (text.find('{'), text.rfind('}')) {
            (Some(start), Some(end)) if end > start => read(&text[start..=end]),
            _ => None,
        },
    };

    let Some(Value::Object(envelope)) = json else {
        return message.to_owned();
    };

    let envelope_error = envelope.get("error");
    let envelope_message = envelope
        .get("message")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());

    if let Some(Value::Object(error)) = envelope_error {
        let err_type = error
            .get("type")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty());
        let err_message = error
            .get("message")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty());
        let err_code = error
            .get("code")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty());

        if let (Some(t), Some(m)) = (err_type, err_message) {
            return format!("{t}: {m}");
        }
        if let Some(m) = err_message {
            return m.to_owned();
        }
        if let Some(t) = err_type {
            return t.to_owned();
        }
        if let Some(c) = err_code {
            return c.to_owned();
        }
    }

    if let Some(m) = envelope_message {
        return m.to_owned();
    }

    if let Some(s) = envelope_error
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        return s.to_owned();
    }

    message.to_owned()
}

fn is_notice(message: &Info) -> bool {
    match message {
        Info::User(_) | Info::Assistant(_) | Info::Shell(_) | Info::Idle(_) => false,
        Info::Synthetic(synthetic) => {
            // A Design approval hands the session to Plan without a description; it still marks the turn.
            synthetic
                .description
                .as_deref()
                .is_some_and(|d| !js_trim(d).is_empty())
                || synthetic
                    .metadata
                    .as_ref()
                    .and_then(|m| m.get("source"))
                    .and_then(Value::as_str)
                    == Some("design.approval")
                || timeline_notice_required(message)
        }
        _ => true,
    }
}

fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'..='\u{000D}'
            | '\u{0020}'
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
            | '\u{FEFF}'
    )
}

fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::agent;
    use crate::schema::provider;
    use crate::schema::schema::DateTimeUtcFromMillis;
    use crate::schema::session_message::{
        self, AgentSelected, AssistantReasoning, AssistantText, AssistantTime, AssistantToolTime,
        CreatedTime, ModelSelected, SpanTime, Synthetic, ToolStateRunning,
    };
    use serde_json::json;

    fn context(
        key: &str,
        part_ids: &[&str],
        user_message_id: Option<&str>,
        message_id: Option<&str>,
    ) -> TimelineRow {
        TimelineRow::AssistantPart {
            user_message_id: user_message_id.unwrap_or("user-1").to_owned(),
            group: PartGroup::Context {
                key: key.to_owned(),
                refs: part_ids
                    .iter()
                    .map(|part_id| PartRef {
                        message_id: message_id.unwrap_or("assistant-1").to_owned(),
                        part_id: (*part_id).to_owned(),
                    })
                    .collect(),
            },
            previous_assistant_part: false,
            spacing: None,
        }
    }

    fn patch(key: &str, part_ids: &[&str], user_message_id: &str) -> TimelineRow {
        TimelineRow::AssistantPart {
            user_message_id: user_message_id.to_owned(),
            group: PartGroup::File {
                key: key.to_owned(),
                refs: part_ids
                    .iter()
                    .map(|part_id| PartRef {
                        message_id: "assistant-1".to_owned(),
                        part_id: (*part_id).to_owned(),
                    })
                    .collect(),
            },
            previous_assistant_part: false,
            spacing: None,
        }
    }

    fn part(key: &str, part_id: &str) -> TimelineRow {
        TimelineRow::AssistantPart {
            user_message_id: "user-1".to_owned(),
            group: PartGroup::Part {
                key: key.to_owned(),
                r#ref: PartRef {
                    message_id: "assistant-1".to_owned(),
                    part_id: part_id.to_owned(),
                },
            },
            previous_assistant_part: false,
            spacing: None,
        }
    }

    fn user_row(user_message_id: &str) -> TimelineRow {
        TimelineRow::UserMessage {
            user_message_id: user_message_id.to_owned(),
        }
    }

    fn keys(rows: &[TimelineRow]) -> Vec<String> {
        rows.iter().map(timeline_row::key).collect()
    }

    fn assistant_msg(id: &str, content: Vec<AssistantContent>, created: i64, completed: Option<i64>) -> Assistant {
        Assistant {
            id: session_message::ID::make(id),
            metadata: None,
            agent: agent::ID::make("build"),
            model: model::Ref {
                id: model::ID::make("model"),
                provider_id: provider::ID::make("provider"),
                connection: None,
                variant: None,
            },
            content,
            snapshot: None,
            finish: None,
            raw_finish: None,
            provider_state: None,
            cost: None,
            cost_assessment: None,
            tokens: None,
            error: None,
            retry: None,
            time: AssistantTime {
                created: DateTimeUtcFromMillis(created),
                first: None,
                streamed: None,
                completed: completed.map(DateTimeUtcFromMillis),
            },
        }
    }

    fn running_read_tool(id: &str) -> AssistantContent {
        AssistantContent::Tool(Box::new(AssistantTool {
            id: id.to_owned(),
            name: "read".to_owned(),
            executed: None,
            provider_state: None,
            provider_result_state: None,
            state: ToolState::Running(ToolStateRunning {
                input: Map::new(),
                metadata: Map::new(),
            }),
            time: AssistantToolTime {
                created: DateTimeUtcFromMillis(0),
                ran: None,
                completed: None,
            },
        }))
    }

    fn text_part(text: &str) -> AssistantContent {
        AssistantContent::Text(AssistantText {
            text: text.to_owned(),
            state: None,
        })
    }

    fn reasoning_part(text: &str) -> AssistantContent {
        AssistantContent::Reasoning(AssistantReasoning {
            text: text.to_owned(),
            state: None,
            time: Some(SpanTime {
                created: DateTimeUtcFromMillis(0),
                completed: None,
            }),
        })
    }

    #[test]
    fn resolve_content_resolves_interleaved_ordinals_and_current_store_references() {
        let mut msg = assistant_msg(
            "assistant",
            vec![
                text_part(""),
                reasoning_part(""),
                running_read_tool("read"),
                text_part("answer"),
                reasoning_part("thought"),
            ],
            0,
            None,
        );

        assert_eq!(
            resolve_assistant_content(&msg, "assistant:text:0"),
            Some(&msg.content[0])
        );
        assert_eq!(
            resolve_assistant_content(&msg, "assistant:reasoning:0"),
            Some(&msg.content[1])
        );
        assert_eq!(
            resolve_assistant_content(&msg, "read"),
            Some(&msg.content[2])
        );
        assert_eq!(
            resolve_assistant_content(&msg, "assistant:text:1"),
            Some(&msg.content[3])
        );
        assert_eq!(
            resolve_assistant_content(&msg, "assistant:reasoning:1"),
            Some(&msg.content[4])
        );

        msg.content[3] = text_part("updated");
        assert_eq!(
            resolve_assistant_content(&msg, "assistant:text:1"),
            Some(&text_part("updated"))
        );

        msg.content = vec![text_part("replacement"), running_read_tool("replacement-tool")];
        assert_eq!(
            resolve_assistant_content(&msg, "assistant:text:0"),
            Some(&msg.content[0])
        );
        assert_eq!(
            resolve_assistant_content(&msg, "replacement-tool"),
            Some(&msg.content[1])
        );
        assert_eq!(resolve_assistant_content(&msg, "read"), None);
        assert_eq!(resolve_assistant_content(&msg, "assistant:text:1"), None);
    }

    #[test]
    fn resolve_content_stops_reading_as_soon_as_part_is_found() {
        let msg = assistant_msg(
            "assistant",
            vec![running_read_tool("first"), text_part("later")],
            0,
            None,
        );
        assert_eq!(
            resolve_assistant_content(&msg, "first"),
            Some(&msg.content[0])
        );
    }

    #[test]
    fn reuse_timeline_rows_cases() {
        struct Case {
            name: &'static str,
            previous: Vec<TimelineRow>,
            rows: Vec<TimelineRow>,
            expected: Vec<&'static str>,
            reused: Vec<(usize, usize)>,
        }

        let cases = vec![
            Case {
                name: "reuses an unchanged context group",
                previous: vec![context("context:a", &["a", "b"], None, None)],
                rows: vec![context("context:a", &["a", "b"], None, None)],
                expected: vec!["assistant-part:context:context:a"],
                reused: vec![(0, 0)],
            },
            Case {
                name: "preserves the group key when a member is appended",
                previous: vec![context("context:a", &["a"], None, None)],
                rows: vec![context("context:a", &["a", "b"], None, None)],
                expected: vec!["assistant-part:context:context:a"],
                reused: vec![],
            },
            Case {
                name: "preserves a patch group key when a member is appended",
                previous: vec![patch("patch:a", &["a"], "user-1")],
                rows: vec![patch("patch:a", &["a", "b"], "user-1")],
                expected: vec!["assistant-part:file:patch:a"],
                reused: vec![],
            },
            Case {
                name: "preserves the group key when the first member is removed",
                previous: vec![context("context:a", &["a", "b"], None, None)],
                rows: vec![context("context:b", &["b"], None, None)],
                expected: vec!["assistant-part:context:context:a"],
                reused: vec![],
            },
            Case {
                name: "lets only the natural owner retain an old key after a split",
                previous: vec![context("context:a", &["a", "b"], None, None)],
                rows: vec![
                    context("context:a", &["a"], None, None),
                    context("context:b", &["b"], None, None),
                ],
                expected: vec![
                    "assistant-part:context:context:a",
                    "assistant-part:context:context:b",
                ],
                reused: vec![],
            },
            Case {
                name: "preserves the file group identity when its first member becomes standalone",
                previous: vec![patch("part:a", &["a", "b"], "user-1")],
                rows: vec![part("part:a", "a"), patch("part:b", &["b"], "user-1")],
                expected: vec![
                    "assistant-part:part:part:a",
                    "assistant-part:file:part:a",
                ],
                reused: vec![],
            },
            Case {
                name: "preserves the file group identity before a later standalone member",
                previous: vec![patch("part:a", &["a", "b"], "user-1")],
                rows: vec![patch("part:b", &["b"], "user-1"), part("part:a", "a")],
                expected: vec![
                    "assistant-part:file:part:a",
                    "assistant-part:part:part:a",
                ],
                reused: vec![],
            },
            Case {
                name: "chooses the earliest prior key when groups merge",
                previous: vec![
                    context("context:a", &["a"], None, None),
                    context("context:b", &["b"], None, None),
                ],
                rows: vec![context("context:b", &["b", "a"], None, None)],
                expected: vec!["assistant-part:context:context:a"],
                reused: vec![],
            },
            Case {
                name: "reserves an old key for its natural owner when two new groups compete",
                previous: vec![context("context:a", &["a", "b"], None, None)],
                rows: vec![
                    context("context:b", &["b"], None, None),
                    context("context:a", &["a"], None, None),
                ],
                expected: vec![
                    "assistant-part:context:context:b",
                    "assistant-part:context:context:a",
                ],
                reused: vec![],
            },
            Case {
                name: "reuses context identity when the same parts move to another user message",
                previous: vec![context("context:a", &["a", "b"], Some("user-1"), None)],
                rows: vec![context("context:b", &["b"], Some("user-2"), None)],
                expected: vec!["assistant-part:context:context:a"],
                reused: vec![],
            },
            Case {
                name: "does not reuse context identity across assistant messages",
                previous: vec![context(
                    "context:assistant-1:a",
                    &["a"],
                    None,
                    Some("assistant-1"),
                )],
                rows: vec![context(
                    "context:assistant-2:a",
                    &["a"],
                    None,
                    Some("assistant-2"),
                )],
                expected: vec!["assistant-part:context:context:assistant-2:a"],
                reused: vec![],
            },
            Case {
                name: "reuses an unaffected ordinary row",
                previous: vec![user_row("user-1")],
                rows: vec![user_row("user-1")],
                expected: vec!["user-message:user-1"],
                reused: vec![(0, 0)],
            },
            Case {
                name: "does not create accidental key collisions",
                previous: vec![context("context:a", &["a", "b", "c"], None, None)],
                rows: vec![
                    context("context:b", &["b"], None, None),
                    context("context:a", &["a"], None, None),
                    context("context:c", &["c"], None, None),
                ],
                expected: vec![
                    "assistant-part:context:context:b",
                    "assistant-part:context:context:a",
                    "assistant-part:context:context:c",
                ],
                reused: vec![],
            },
        ];

        for case in cases {
            let result = reuse_timeline_rows(Some(&case.previous), case.rows);
            let actual_keys = keys(&result);
            assert_eq!(actual_keys, case.expected, "case: {}", case.name);
            let unique: HashSet<&String> = actual_keys.iter().collect();
            assert_eq!(unique.len(), result.len(), "case: {}", case.name);
            for (result_idx, prev_idx) in case.reused {
                assert_eq!(result[result_idx], case.previous[prev_idx], "case: {}", case.name);
            }
        }
    }

    #[test]
    fn create_timeline_projection_builds_indexes() {
        let selected_model = model::Ref {
            id: model::ID::make("selected"),
            provider_id: provider::ID::make("provider"),
            connection: None,
            variant: None,
        };
        let assistant_model = model::Ref {
            id: model::ID::make("assistant"),
            provider_id: provider::ID::make("provider"),
            connection: None,
            variant: Some(model::VariantID("fast".to_owned())),
        };

        let mut assistant_one = assistant_msg("assistant-1", vec![text_part("answer")], 4, Some(5));
        assistant_one.model = assistant_model.clone();

        let user2_meta = json!({
            "agent": "review",
            "model": { "modelID": "override", "providerID": "custom", "variant": "precise" }
        })
        .as_object()
        .cloned();

        let messages = vec![
            Info::AgentSwitched(AgentSelected {
                id: session_message::ID::make("agent"),
                metadata: None,
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(1),
                },
                agent: agent::ID::make("explore"),
                previous: None,
            }),
            Info::ModelSwitched(ModelSelected {
                id: session_message::ID::make("model"),
                metadata: None,
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(2),
                },
                model: selected_model,
                previous: None,
            }),
            Info::User(User {
                id: session_message::ID::make("user-1"),
                metadata: None,
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(3),
                },
                text: "first".to_owned(),
                files: None,
                agents: None,
                skills: None,
            }),
            Info::Assistant(Box::new(assistant_one)),
            Info::User(User {
                id: session_message::ID::make("user-2"),
                metadata: user2_meta,
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(6),
                },
                text: "second".to_owned(),
                files: None,
                agents: None,
                skills: None,
            }),
        ];

        let result = create_timeline_projection(&TimelineProjectionInput::new(
            &messages,
            SessionStatus::Busy,
            ReasoningMode::Full,
        ));

        assert_eq!(result.active_message_id.as_deref(), Some("user-2"));
        assert_eq!(result.message_by_id, result.session_message_by_id);
        assert_eq!(result.session_message_by_id.get("assistant-1"), Some(&messages[3]));
        assert_eq!(
            result
                .assistant_messages_by_parent
                .get("user-1")
                .map(|list| list.iter().map(|m| m.id.as_str()).collect::<Vec<_>>()),
            Some(vec!["assistant-1"])
        );
        assert!(!result.assistant_messages_by_parent.contains_key("user-2"));
        assert_eq!(
            result.user_context_by_id.get("user-1"),
            Some(&UserContext {
                agent: "build".to_owned(),
                model: assistant_model,
            })
        );
        assert_eq!(
            result.user_context_by_id.get("user-2"),
            Some(&UserContext {
                agent: "review".to_owned(),
                model: model::Ref {
                    id: model::ID::make("override"),
                    provider_id: provider::ID::make("custom"),
                    connection: None,
                    variant: Some(model::VariantID("precise".to_owned())),
                },
            })
        );
        assert_eq!(result.message_row_index.get("user-1"), Some(&0));
        assert_eq!(result.message_last_row_index.get("user-1"), Some(&3));
        assert_eq!(
            result
                .last_assistant_group_key
                .get("user-1")
                .map(String::as_str),
            Some("part:assistant-1:assistant-1:text:0")
        );
        assert_eq!(result.row_by_key.get("user-message:user-1"), Some(&result.rows[2]));
    }

    #[test]
    fn create_timeline_projection_reuses_stable_projected_row_array() {
        let messages = vec![
            Info::User(User {
                id: session_message::ID::make("user-1"),
                metadata: None,
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(1),
                },
                text: "first".to_owned(),
                files: None,
                agents: None,
                skills: None,
            }),
            Info::Assistant(Box::new(assistant_msg(
                "assistant-1",
                vec![text_part("answer")],
                2,
                Some(3),
            ))),
        ];

        let first = create_timeline_projection(&TimelineProjectionInput::new(
            &messages,
            SessionStatus::Idle,
            ReasoningMode::Full,
        ));
        let mut second_input = TimelineProjectionInput::new(
            &messages,
            SessionStatus::Idle,
            ReasoningMode::Full,
        );
        second_input.previous_rows = Some(&first.rows);
        let second = create_timeline_projection(&second_input);

        assert_eq!(second.rows, first.rows);
        assert_eq!(second.rows[0], first.rows[0]);
        assert_eq!(second.rows[1], first.rows[1]);
    }

    #[test]
    fn create_timeline_projection_indexes_leading_partial_assistant_turn() {
        let messages = vec![
            Info::Assistant(Box::new(assistant_msg(
                "assistant-1",
                vec![text_part("partial answer")],
                2,
                Some(3),
            ))),
            Info::Assistant(Box::new(assistant_msg(
                "assistant-2",
                vec![text_part("final answer")],
                4,
                Some(5),
            ))),
        ];

        let result = create_timeline_projection(&TimelineProjectionInput::new(
            &messages,
            SessionStatus::Idle,
            ReasoningMode::Full,
        ));

        assert_eq!(
            result
                .assistant_messages_by_parent
                .get("assistant-1")
                .map(|list| list.iter().map(|m| m.id.as_str()).collect::<Vec<_>>()),
            Some(vec!["assistant-1", "assistant-2"])
        );
    }

    #[test]
    fn create_timeline_projection_keeps_undescribed_design_approval_as_notice() {
        let approval_meta = json!({
            "source": "design.approval",
            "designID": "design_login",
            "revision": "rev_1"
        })
        .as_object()
        .cloned();

        let messages = vec![
            Info::User(User {
                id: session_message::ID::make("user-1"),
                metadata: None,
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(1),
                },
                text: "design a login page".to_owned(),
                files: None,
                agents: None,
                skills: None,
            }),
            Info::Synthetic(Synthetic {
                id: session_message::ID::make("approval"),
                metadata: approval_meta,
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(2),
                },
                text: "Design Login, revision rev_1, approved. Continue in Plan.".to_owned(),
                description: None,
            }),
            Info::Synthetic(Synthetic {
                id: session_message::ID::make("silent"),
                metadata: None,
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(3),
                },
                text: "internal continuation".to_owned(),
                description: None,
            }),
        ];

        let result = create_timeline_projection(&TimelineProjectionInput::new(
            &messages,
            SessionStatus::Idle,
            ReasoningMode::Full,
        ));
        let notices: Vec<&str> = result
            .rows
            .iter()
            .filter_map(|row| match row {
                TimelineRow::Notice { message_id, .. } => Some(message_id.as_str()),
                _ => None,
            })
            .collect();

        assert_eq!(notices, vec!["approval"]);
    }

    #[test]
    fn reasoning_heading_returns_most_recent_thinking_summary_as_sections_stream() {
        let sections = [
            "**Designing Interactive Experience**\nI'm focusing on crafting a fun, tactile, and interactive visual toy.",
            "**Analyzing Reading Recommendations**\nI'm currently dissecting whether Luke Parker should read the *Throne of Glass* series.",
            "**Constructing Reader Tools**\nI'm now building out interactive tools.",
        ];

        assert_eq!(
            reasoning_heading(sections[0]).as_deref(),
            Some("Designing Interactive Experience")
        );
        assert_eq!(
            reasoning_heading(&sections[..2].join("\n\n")).as_deref(),
            Some("Analyzing Reading Recommendations")
        );
        assert_eq!(
            reasoning_heading(&sections.join("\n\n")).as_deref(),
            Some("Constructing Reader Tools")
        );
    }

    #[test]
    fn reasoning_heading_keeps_previous_heading_while_next_bold_heading_streams() {
        let text = [
            "**Designing Interactive Experience**\nI'm focusing on crafting a fun, tactile, and interactive visual toy.",
            "**Analyzing Reading",
        ]
        .join("\n\n");

        assert_eq!(
            reasoning_heading(&text).as_deref(),
            Some("Designing Interactive Experience")
        );
    }

    #[test]
    fn reasoning_heading_handles_all_markdown_heading_styles_and_ignores_inline_bold() {
        assert_eq!(
            reasoning_heading("## First step\n\nDetails.\n\n## Second step\n\nMore details.")
                .as_deref(),
            Some("Second step")
        );
        assert_eq!(
            reasoning_heading("<h2>First step</h2>\n<p>Body</p>\n<h3>Second step</h3>").as_deref(),
            Some("Second step")
        );
        assert_eq!(
            reasoning_heading("First step\n===\n\nSecond step\n---").as_deref(),
            Some("Second step")
        );
        assert_eq!(
            reasoning_heading(
                "**Designing Interactive Experience**\n\n**Note** that this line ends with **bold**"
            )
            .as_deref(),
            Some("Designing Interactive Experience")
        );
    }
}
