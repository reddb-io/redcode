//! Canonical timeline projection bridge for RedCode Desktop (GPUI).
//!
//! Converts wire `redcode_client::SessionMessage` items into canonical
//! `redcode_app::schema::session_message::Info` records, runs the 1:1 ported
//! `redcode_app::session_ui::timeline::projection::create_timeline_projection`
//! and `redcode_app::session_ui::timeline::turn::project_turn_rows` pipeline,
//! and maps every emitted `TimelineRow` into typed `CanonicalTimelineEntry` items
//! for the GPUI session timeline renderer.

use crate::engine::{format_elapsed_ms, redact_sensitive_text, resolve_timeline_detail};
use crate::state::{ToolStep, truncate_chars};
use redcode_app::schema::{
    agent, location, model, money, provider,
    schema::{AbsolutePath, DateTimeUtcFromMillis, NonNegativeInt, PositiveInt, RelativePath},
    session_error::{self, ErrorResponseBody},
    session_message::{
        AgentSelected, Assistant, AssistantContent, AssistantReasoning, AssistantRetry,
        AssistantSnapshot, AssistantText, AssistantTime, AssistantTool, AssistantToolTime,
        Compaction, CompactionCompleted, CompactionFailed, CompactionReason, CompactionRunning,
        CreatedTime, ID as MessageId, Idle, IdleOutcome, Info, LocationSwitched, ModelSelected,
        Shell, Skill, SpanTime, Synthetic, System, ToolState, ToolStateCompleted, ToolStateError,
        ToolStateRunning, ToolStateStreaming, User,
    },
    shell, skill, snapshot,
    tool::{self, FileContent, TextContent},
    workspace_id::WorkspaceID,
};
use redcode_app::session_ui::message::current_tool_state::{
    current_tool_failed, current_tool_input,
};
use redcode_app::session_ui::timeline::detail::{
    TimelineExpansion, TimelinePlacement, timeline_notice_required,
};
use redcode_app::session_ui::timeline::projection::{
    PartGroup, PartRef, ReasoningMode, SessionRetryAction, SessionStatus, TimelineProjection,
    TimelineProjectionInput, TimelineRow, create_timeline_projection, resolve_assistant_content,
    resolve_content, unwrap_error_message,
};
use redcode_app::session_ui::timeline::turn::{
    TurnRowInput, edited_files, project_turn_rows, turn_edited, turn_tools,
};
use redcode_client::{
    AssistantContent as ClientAssistantContent, MessageTime, ModelRef as ClientModelRef,
    SessionMessage,
};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CanonicalTimelineEntry {
    User {
        id: String,
        text: String,
        attachments: Vec<String>,
        comments: Vec<String>,
    },
    Shell {
        id: String,
        command: String,
        status: String,
        exit_code: Option<i32>,
        output: Option<String>,
    },
    Notice {
        id: String,
        kind: String, // "agent-switched" | "model-switched" | "location-switched" | "skill" | "system" | "synthetic" | "restricted"
        title: String,
        detail: String,
        restricted: bool,
    },
    TurnDivider {
        id: String,
    },
    Thinking {
        id: String,
        text: String,
        active: bool,
    },
    WorkSummary {
        id: String,
        summary: String,
        failed_count: usize,
        steps: Vec<ToolStep>,
    },
    AssistantReply {
        id: String,
        text: String,
        footer: String,
    },
    Error {
        id: String,
        text: String,
    },
    Retry {
        id: String,
        attempt: u64,
        message: String,
        next_ms: Option<u64>,
        action_title: Option<String>,
        action_label: Option<String>,
        action_link: Option<String>,
    },
    Compaction {
        id: String,
        status: String, // "running" | "completed" | "failed" | "queued"
        reason: String, // "auto" | "manual"
        summary: String,
    },
    TurnChanges {
        id: String,
        files: Vec<String>,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CanonicalTimeline {
    pub entries: Vec<CanonicalTimelineEntry>,
    pub hidden_system_count: usize,
    pub has_active_retry: bool,
}

#[derive(Clone, Debug)]
struct RetryMeta {
    attempt: u64,
    message: String,
    next_ms: Option<u64>,
    action: Option<SessionRetryAction>,
}

struct ConvertedMessages {
    infos: Vec<Info>,
    retry_meta_by_id: HashMap<String, RetryMeta>,
    user_meta_by_id: HashMap<String, (Vec<String>, Vec<String>)>,
    pre_hidden_system_count: usize,
}

struct WorkBuffer {
    steps: Vec<ToolStep>,
    first_id: Option<String>,
    start_ms: Option<i64>,
    end_ms: Option<i64>,
}

impl WorkBuffer {
    fn new() -> Self {
        Self {
            steps: Vec::new(),
            first_id: None,
            start_ms: None,
            end_ms: None,
        }
    }

    fn push_tool(&mut self, assistant: &Assistant, tool: &AssistantTool) {
        if self.first_id.is_none() {
            self.first_id = Some(tool.id.clone());
        }
        let tool_start = tool
            .time
            .ran
            .map(|t| t.0)
            .filter(|&ms| ms > 0)
            .or_else(|| (tool.time.created.0 > 0).then_some(tool.time.created.0))
            .or_else(|| (assistant.time.created.0 > 0).then_some(assistant.time.created.0));
        if let Some(s) = tool_start {
            self.start_ms = Some(self.start_ms.map_or(s, |prev| prev.min(s)));
        }
        let tool_end = tool
            .time
            .completed
            .map(|t| t.0)
            .filter(|&ms| ms > 0)
            .or_else(|| assistant.time.completed.map(|t| t.0).filter(|&ms| ms > 0));
        if let Some(e) = tool_end {
            self.end_ms = Some(self.end_ms.map_or(e, |prev| prev.max(e)));
        }
        self.steps.push(tool_to_step(tool));
    }

    fn flush(
        &mut self,
        entries: &mut Vec<CanonicalTimelineEntry>,
        is_running: bool,
        now_ms: u64,
    ) {
        if self.steps.is_empty() {
            return;
        }
        let id = self.first_id.take().unwrap_or_else(|| "work".to_owned());
        let failed_count = self.steps.iter().filter(|s| s.status == "error").count();
        let duration_ms = match (self.start_ms, self.end_ms) {
            (Some(s), Some(e)) if e > s => Some(e - s),
            (Some(s), None) if is_running && s > 0 && (now_ms as i64) > s => {
                Some((now_ms as i64) - s)
            }
            _ => None,
        };
        let duration_label = duration_ms.map(format_elapsed_ms);
        let summary = summarize_tool_steps(&self.steps, duration_label.as_deref());
        entries.push(CanonicalTimelineEntry::WorkSummary {
            id,
            summary,
            failed_count,
            steps: std::mem::take(&mut self.steps),
        });
        self.start_ms = None;
        self.end_ms = None;
    }
}

/// Projects raw daemon `SessionMessage` history into canonical desktop timeline entries via
/// `redcode_app::session_ui::timeline::projection::create_timeline_projection`.
pub fn project_canonical_timeline(
    messages: &[SessionMessage],
    timeline_detail_preset: &str,
    show_system_notices: bool,
    is_running: bool,
    queued_compaction_ids: &[String],
    now_ms: u64,
) -> CanonicalTimeline {
    let converted = convert_client_messages(messages, show_system_notices);
    let detail = resolve_timeline_detail(timeline_detail_preset);
    let reasoning_mode = if detail.thinking.placement == TimelinePlacement::Hidden {
        ReasoningMode::Hidden
    } else {
        ReasoningMode::Full
    };

    let latest_retry = find_latest_assistant_retry(&converted.infos, &converted.retry_meta_by_id);
    let status = if !is_running {
        SessionStatus::Idle
    } else if let Some(ref retry) = latest_retry {
        SessionStatus::Retry {
            attempt: retry.attempt,
            message: retry.message.clone(),
            action: retry.action.clone(),
            next: retry.next_ms.unwrap_or(0) as f64,
        }
    } else {
        SessionStatus::Busy
    };

    let projection_input = TimelineProjectionInput {
        session_messages: &converted.infos,
        status,
        reasoning_mode,
        shell_tool_default_open: detail.shell.details == TimelineExpansion::Expanded,
        edit_tool_default_open: detail.edit.details == TimelineExpansion::Expanded,
        timeline_detail: Some(detail),
        pending_input_ids: None,
        queued_compaction_ids,
        previous_rows: None,
    };

    let projection = create_timeline_projection(&projection_input);

    let active_ref = projection.active_message_id.as_deref();
    let working = |id: &str| is_running && active_ref == Some(id);
    let open = |_id: &str| true;
    let edited = |id: &str| {
        projection
            .assistant_messages_by_parent
            .get(id)
            .is_some_and(|msgs| turn_edited(msgs) || has_snapshot_files(msgs))
    };
    let answer = |row: &TimelineRow| match row {
        TimelineRow::AssistantPart {
            group: PartGroup::Part { r#ref, .. },
            ..
        } => matches!(
            resolve_content(
                projection.session_message_by_id.get(&r#ref.message_id),
                &r#ref.part_id,
            ),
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
    let projected_rows = project_turn_rows(&projection.rows, &turn_input).rows;

    let mut entries = Vec::new();
    let mut hidden_system_count = converted.pre_hidden_system_count;
    let mut has_active_retry = false;
    let mut emitted_notice_ids: HashSet<String> = HashSet::new();
    let mut work = WorkBuffer::new();

    for row in &projected_rows {
        match row {
            TimelineRow::TurnGap { .. } => {
                work.flush(&mut entries, is_running, now_ms);
            }
            TimelineRow::UserMessage { user_message_id } => {
                work.flush(&mut entries, is_running, now_ms);
                if let Some(Info::User(user)) =
                    projection.session_message_by_id.get(user_message_id)
                {
                    let (attachments, comments) = converted
                        .user_meta_by_id
                        .get(user.id.as_str())
                        .cloned()
                        .unwrap_or_default();
                    entries.push(CanonicalTimelineEntry::User {
                        id: user.id.as_str().to_owned(),
                        text: user.text.clone(),
                        attachments,
                        comments,
                    });
                }
            }
            TimelineRow::Shell { message_id, .. } => {
                work.flush(&mut entries, is_running, now_ms);
                if let Some(Info::Shell(sh)) = projection.session_message_by_id.get(message_id) {
                    entries.push(shell_info_to_entry(sh));
                }
            }
            TimelineRow::Notice { message_id, .. } => {
                work.flush(&mut entries, is_running, now_ms);
                if let Some(info) = projection.session_message_by_id.get(message_id) {
                    emit_notice_info(
                        info,
                        show_system_notices,
                        &mut entries,
                        &mut hidden_system_count,
                        &mut emitted_notice_ids,
                    );
                }
            }
            TimelineRow::TurnDivider { user_message_id } => {
                work.flush(&mut entries, is_running, now_ms);
                entries.push(CanonicalTimelineEntry::TurnDivider {
                    id: user_message_id.clone(),
                });
            }
            TimelineRow::Thinking { r#ref, .. } => {
                work.flush(&mut entries, is_running, now_ms);
                if let Some(AssistantContent::Reasoning(reasoning)) = resolve_content(
                    projection.session_message_by_id.get(&r#ref.message_id),
                    &r#ref.part_id,
                ) {
                    entries.push(CanonicalTimelineEntry::Thinking {
                        id: r#ref.part_id.clone(),
                        text: reasoning.text.clone(),
                        active: true,
                    });
                }
            }
            TimelineRow::AssistantPart { group, .. } => {
                map_assistant_part_group(
                    group,
                    &projection,
                    show_system_notices,
                    is_running,
                    now_ms,
                    &mut work,
                    &mut entries,
                    &mut hidden_system_count,
                    &mut emitted_notice_ids,
                );
            }
            TimelineRow::Error {
                user_message_id,
                text,
            } => {
                work.flush(&mut entries, is_running, now_ms);
                entries.push(CanonicalTimelineEntry::Error {
                    id: format!("error:{user_message_id}"),
                    text: redact_sensitive_text(text),
                });
            }
            TimelineRow::Retry { user_message_id } => {
                work.flush(&mut entries, is_running, now_ms);
                let retry_entry = build_retry_entry(
                    user_message_id,
                    &projection,
                    &converted.retry_meta_by_id,
                    latest_retry.as_ref(),
                );
                entries.push(retry_entry);
                has_active_retry = true;
            }
            TimelineRow::TurnSummary { .. } => {
                // Step rows remain expanded into grouped `WorkSummary` entries per turn.
            }
            TimelineRow::TurnChanges { user_message_id } => {
                work.flush(&mut entries, is_running, now_ms);
                let files = collect_turn_changed_files(user_message_id, &projection);
                if !files.is_empty() {
                    entries.push(CanonicalTimelineEntry::TurnChanges {
                        id: user_message_id.clone(),
                        files,
                    });
                }
            }
            TimelineRow::CompactionQueued { inbox_id, .. } => {
                work.flush(&mut entries, is_running, now_ms);
                entries.push(CanonicalTimelineEntry::Compaction {
                    id: inbox_id.clone(),
                    status: "queued".to_owned(),
                    reason: "manual".to_owned(),
                    summary: "Compaction queued — waiting for current turn to finish.".to_owned(),
                });
            }
        }
    }

    work.flush(&mut entries, is_running, now_ms);

    // Guarantee restricted (`vault.withhold`) notices are NEVER hidden, even in `quiet`/`text-only` presets.
    for info in &converted.infos {
        if let Some(entry) = restricted_notice_entry_if_missing(info, &emitted_notice_ids) {
            emitted_notice_ids.insert(info_id(info).to_owned());
            entries.push(entry);
        }
    }

    CanonicalTimeline {
        entries,
        hidden_system_count,
        has_active_retry,
    }
}

/// Formats a live retry countdown label from target epoch milliseconds `next_ms` and `now_ms`.
pub fn format_retry_countdown(next_ms: Option<u64>, now_ms: u64) -> Option<String> {
    let next = next_ms?;
    if next > now_ms {
        let secs = (next - now_ms).div_ceil(1000);
        Some(format!("Retrying in {secs}s"))
    } else {
        Some("Retrying now…".to_owned())
    }
}

#[allow(clippy::too_many_arguments)]
fn map_assistant_part_group(
    group: &PartGroup,
    projection: &TimelineProjection,
    show_system_notices: bool,
    is_running: bool,
    now_ms: u64,
    work: &mut WorkBuffer,
    entries: &mut Vec<CanonicalTimelineEntry>,
    hidden_system_count: &mut usize,
    emitted_notice_ids: &mut HashSet<String>,
) {
    match group {
        PartGroup::Part { r#ref, .. } => {
            map_single_part_ref(
                r#ref,
                projection,
                show_system_notices,
                is_running,
                now_ms,
                work,
                entries,
                hidden_system_count,
                emitted_notice_ids,
            );
        }
        PartGroup::Context { refs, .. }
        | PartGroup::File { refs, .. }
        | PartGroup::Read { refs, .. } => {
            for part_ref in refs {
                map_single_part_ref(
                    part_ref,
                    projection,
                    show_system_notices,
                    is_running,
                    now_ms,
                    work,
                    entries,
                    hidden_system_count,
                    emitted_notice_ids,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn map_single_part_ref(
    part_ref: &PartRef,
    projection: &TimelineProjection,
    show_system_notices: bool,
    is_running: bool,
    now_ms: u64,
    work: &mut WorkBuffer,
    entries: &mut Vec<CanonicalTimelineEntry>,
    hidden_system_count: &mut usize,
    emitted_notice_ids: &mut HashSet<String>,
) {
    let Some(info) = projection.session_message_by_id.get(&part_ref.message_id) else {
        return;
    };

    match info {
        Info::Assistant(assistant) => {
            let Some(content) = resolve_assistant_content(assistant, &part_ref.part_id) else {
                return;
            };
            match content {
                AssistantContent::Text(text_part) => {
                    work.flush(entries, is_running, now_ms);
                    let id = if part_ref.part_id.ends_with(":text:0") {
                        assistant.id.as_str().to_owned()
                    } else {
                        part_ref.part_id.clone()
                    };
                    entries.push(CanonicalTimelineEntry::AssistantReply {
                        id,
                        text: text_part.text.clone(),
                        footer: format_assistant_footer(assistant),
                    });
                }
                AssistantContent::Reasoning(reasoning) => {
                    let active = is_running
                        && assistant.time.completed.is_none()
                        && reasoning.time.is_none_or(|t| t.completed.is_none());
                    if active {
                        work.flush(entries, is_running, now_ms);
                        entries.push(CanonicalTimelineEntry::Thinking {
                            id: part_ref.part_id.clone(),
                            text: reasoning.text.clone(),
                            active: true,
                        });
                    } else if !work.steps.is_empty() {
                        // Do not fragment an ongoing tool-work sequence with completed intermediate
                        // reasoning bursts — keep all consecutive tool work of the turn grouped into
                        // a single compact `Worked for ...` summary (matching Electron).
                    } else if let Some(CanonicalTimelineEntry::Thinking {
                        text: prev_text,
                        active: false,
                        ..
                    }) = entries.last_mut()
                    {
                        // Coalesce consecutive completed thinking parts into one row instead of
                        // stacking repeated "Thought process" disclosures.
                        let next_trimmed = reasoning.text.trim();
                        if !next_trimmed.is_empty() {
                            if !prev_text.trim().is_empty() {
                                prev_text.push_str("\n\n");
                            }
                            prev_text.push_str(next_trimmed);
                        }
                    } else {
                        entries.push(CanonicalTimelineEntry::Thinking {
                            id: part_ref.part_id.clone(),
                            text: reasoning.text.clone(),
                            active: false,
                        });
                    }
                }
                AssistantContent::Tool(tool) => {
                    work.push_tool(assistant, tool);
                }
            }
        }
        Info::Shell(sh) => {
            work.flush(entries, is_running, now_ms);
            entries.push(shell_info_to_entry(sh));
        }
        other => {
            work.flush(entries, is_running, now_ms);
            emit_notice_info(
                other,
                show_system_notices,
                entries,
                hidden_system_count,
                emitted_notice_ids,
            );
        }
    }
}

fn convert_client_messages(
    messages: &[SessionMessage],
    show_system_notices: bool,
) -> ConvertedMessages {
    let mut infos = Vec::with_capacity(messages.len());
    let mut retry_meta_by_id = HashMap::new();
    let mut user_meta_by_id: HashMap<String, (Vec<String>, Vec<String>)> = HashMap::new();
    let mut pre_hidden_system_count = 0usize;

    for message in messages {
        match message {
            SessionMessage::User {
                id,
                text,
                attachments,
                files,
                comments,
            } => {
                let mut att_labels: Vec<String> = attachments
                    .iter()
                    .map(|a| {
                        if !a.name.trim().is_empty() {
                            a.name.clone()
                        } else {
                            a.path.clone()
                        }
                    })
                    .collect();
                for f in files {
                    if let Some(label) = f
                        .get("name")
                        .or_else(|| f.get("path"))
                        .or_else(|| f.get("filename"))
                        .and_then(Value::as_str)
                        && !att_labels.iter().any(|existing| existing == label)
                    {
                        att_labels.push(label.to_owned());
                    }
                }
                let comment_labels: Vec<String> = comments
                    .iter()
                    .filter_map(|c| {
                        let file = c.get("file").or_else(|| c.get("path")).and_then(Value::as_str);
                        let body = c
                            .get("comment")
                            .or_else(|| c.get("body"))
                            .or_else(|| c.get("text"))
                            .and_then(Value::as_str);
                        match (file, body) {
                            (Some(f), Some(b)) => Some(format!("{f}: {}", truncate_chars(b, 64))),
                            (None, Some(b)) => Some(truncate_chars(b, 64)),
                            (Some(f), None) => Some(f.to_owned()),
                            (None, None) => None,
                        }
                    })
                    .collect();
                if !att_labels.is_empty() || !comment_labels.is_empty() {
                    user_meta_by_id.insert(id.clone(), (att_labels, comment_labels));
                }
                infos.push(Info::User(User {
                    id: MessageId::make(id.clone()),
                    metadata: None,
                    time: CreatedTime {
                        created: DateTimeUtcFromMillis::from_millis(0),
                    },
                    text: text.clone(),
                    files: None,
                    agents: None,
                    skills: None,
                }));
            }
            SessionMessage::Assistant {
                id,
                agent,
                model,
                cost,
                time,
                content,
                error,
                retry,
                snapshot,
                ..
            } => {
                let created_ms = time
                    .as_ref()
                    .and_then(|t| t.created)
                    .map(|ms| ms as i64)
                    .unwrap_or(0);
                let completed_ms = time
                    .as_ref()
                    .and_then(|t| t.completed)
                    .map(|ms| DateTimeUtcFromMillis::from_millis(ms as i64));
                let default_time = DateTimeUtcFromMillis::from_millis(created_ms);

                let converted_content: Vec<AssistantContent> = content
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, part)| convert_assistant_content(part, default_time, idx))
                    .collect();

                let converted_error = error.as_ref().and_then(parse_session_error);
                let converted_retry = retry.as_ref().and_then(|val| {
                    let (parsed_retry, meta) = parse_assistant_retry(val)?;
                    retry_meta_by_id.insert(id.clone(), meta);
                    Some(parsed_retry)
                });
                let converted_snapshot = snapshot.as_ref().and_then(parse_assistant_snapshot);

                infos.push(Info::Assistant(Box::new(Assistant {
                    id: MessageId::make(id.clone()),
                    metadata: None,
                    agent: agent::ID::make(agent.as_deref().unwrap_or("")),
                    model: convert_model_ref(model.as_ref()),
                    content: converted_content,
                    snapshot: converted_snapshot,
                    finish: None,
                    raw_finish: None,
                    provider_state: None,
                    cost: cost.map(money::USD),
                    cost_assessment: None,
                    tokens: None,
                    error: converted_error,
                    retry: converted_retry,
                    time: AssistantTime {
                        created: default_time,
                        first: None,
                        streamed: None,
                        completed: completed_ms,
                    },
                })));
            }
            SessionMessage::System {
                id,
                text,
                description,
                metadata,
                ..
            } => {
                let meta_map = value_as_map(metadata.as_ref());
                let restricted =
                    is_restricted_notice(text, description.as_deref(), meta_map.as_ref());
                let resolved_desc = if restricted && description.is_none() {
                    Some("Restricted content withheld".to_owned())
                } else {
                    description.clone()
                };
                infos.push(Info::System(System {
                    id: MessageId::make(id.clone()),
                    metadata: meta_map,
                    time: CreatedTime {
                        created: DateTimeUtcFromMillis::from_millis(0),
                    },
                    text: text.clone(),
                    description: resolved_desc,
                }));
            }
            SessionMessage::Synthetic {
                id,
                text,
                description,
                metadata,
                ..
            } => {
                let meta_map = value_as_map(metadata.as_ref());
                let restricted =
                    is_restricted_notice(text, description.as_deref(), meta_map.as_ref());
                let has_desc = description
                    .as_deref()
                    .is_some_and(|d| !d.trim().is_empty());
                let resolved_desc = if restricted && !has_desc {
                    Some("Restricted content withheld".to_owned())
                } else if !has_desc && !text.trim().is_empty() {
                    if show_system_notices {
                        Some(truncate_chars(text.trim(), 140))
                    } else {
                        pre_hidden_system_count += 1;
                        None
                    }
                } else {
                    description.clone()
                };
                infos.push(Info::Synthetic(Synthetic {
                    id: MessageId::make(id.clone()),
                    metadata: meta_map,
                    time: CreatedTime {
                        created: DateTimeUtcFromMillis::from_millis(0),
                    },
                    text: text.clone(),
                    description: resolved_desc,
                }));
            }
            SessionMessage::Shell {
                id,
                command,
                status,
                exit,
                output,
                ..
            } => {
                let shell_id = shell::ID::parse(format!("sh_{id}"))
                    .unwrap_or_else(|_| shell::ID::create());
                infos.push(Info::Shell(Shell {
                    id: MessageId::make(id.clone()),
                    metadata: None,
                    shell_id,
                    command: command.clone(),
                    status: parse_shell_status(status.as_deref()),
                    exit: *exit,
                    output: output.as_ref().and_then(parse_shell_output),
                    time: SpanTime {
                        created: DateTimeUtcFromMillis::from_millis(0),
                        completed: None,
                    },
                }));
            }
            SessionMessage::AgentSwitched {
                id,
                agent: agent_id,
                previous,
                time,
                ..
            } => {
                infos.push(Info::AgentSwitched(AgentSelected {
                    id: MessageId::make(id.clone()),
                    metadata: None,
                    time: convert_created_time(time.as_ref()),
                    agent: agent::ID::make(agent_id.clone()),
                    previous: previous.as_ref().map(|p| agent::ID::make(p.clone())),
                }));
            }
            SessionMessage::ModelSwitched {
                id,
                model,
                previous,
                time,
                ..
            } => {
                infos.push(Info::ModelSwitched(ModelSelected {
                    id: MessageId::make(id.clone()),
                    metadata: None,
                    time: convert_created_time(time.as_ref()),
                    model: convert_model_ref(model.as_ref()),
                    previous: previous.as_ref().map(|p| convert_model_ref(Some(p))),
                }));
            }
            SessionMessage::LocationSwitched {
                id,
                location,
                subpath,
                time,
                ..
            } => {
                infos.push(Info::LocationSwitched(LocationSwitched {
                    id: MessageId::make(id.clone()),
                    metadata: None,
                    time: convert_created_time(time.as_ref()),
                    location: parse_location_ref(location.as_ref()),
                    project_id: None,
                    subpath: subpath
                        .as_deref()
                        .filter(|s| !s.is_empty())
                        .map(RelativePath::new),
                    previous: None,
                }));
            }
            SessionMessage::Skill {
                id,
                name,
                text,
                time,
                ..
            } => {
                infos.push(Info::Skill(Skill {
                    id: MessageId::make(id.clone()),
                    metadata: None,
                    time: convert_created_time(time.as_ref()),
                    skill: skill::ID(name.clone()),
                    name: skill::Name(name.clone()),
                    text: text.clone(),
                }));
            }
            SessionMessage::Compaction {
                id,
                status,
                reason,
                summary,
                error,
                time,
                ..
            } => {
                let parsed_reason = parse_compaction_reason(reason.as_deref());
                let created = convert_created_time(time.as_ref());
                let summary_text = summary.clone().unwrap_or_default();
                let compaction = match status
                    .as_deref()
                    .unwrap_or("completed")
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "running" => Compaction::Running(CompactionRunning {
                        id: MessageId::make(id.clone()),
                        metadata: None,
                        time: created,
                        reason: parsed_reason,
                        summary: summary_text,
                        recent: String::new(),
                    }),
                    "failed" | "error" => Compaction::Failed(CompactionFailed {
                        id: MessageId::make(id.clone()),
                        metadata: None,
                        time: created,
                        reason: parsed_reason,
                        error: error
                            .as_ref()
                            .and_then(parse_session_error)
                            .unwrap_or_else(|| session_error::Error {
                                r#type: "CompactionError".to_owned(),
                                message: if summary_text.is_empty() {
                                    "Context compaction failed.".to_owned()
                                } else {
                                    summary_text
                                },
                                status: None,
                                response: None,
                                provider: None,
                                model: None,
                                url: None,
                            }),
                        cost: None,
                        tokens: None,
                    }),
                    _ => Compaction::Completed(Box::new(CompactionCompleted {
                        id: MessageId::make(id.clone()),
                        metadata: None,
                        time: created,
                        reason: parsed_reason,
                        model: None,
                        provider_state: None,
                        summary: summary_text,
                        recent: String::new(),
                        provider_context: None,
                        cost: None,
                        tokens: None,
                    })),
                };
                infos.push(Info::Compaction(Box::new(compaction)));
            }
            SessionMessage::Idle {
                id,
                outcome,
                error,
                time,
                ..
            } => {
                infos.push(Info::Idle(Idle {
                    id: MessageId::make(id.clone()),
                    metadata: None,
                    time: convert_created_time(time.as_ref()),
                    outcome: parse_idle_outcome(outcome.as_deref()),
                    error: error.as_ref().and_then(parse_session_error),
                }));
            }
            SessionMessage::Other => {}
        }
    }

    ConvertedMessages {
        infos,
        retry_meta_by_id,
        user_meta_by_id,
        pre_hidden_system_count,
    }
}

fn convert_assistant_content(
    part: &ClientAssistantContent,
    default_time: DateTimeUtcFromMillis,
    ordinal: usize,
) -> Option<AssistantContent> {
    match part {
        ClientAssistantContent::Text { text } => Some(AssistantContent::Text(AssistantText {
            text: text.clone(),
            state: None,
        })),
        ClientAssistantContent::Reasoning { text } => {
            Some(AssistantContent::Reasoning(AssistantReasoning {
                text: text.clone(),
                state: None,
                time: None,
            }))
        }
        ClientAssistantContent::Tool { id, name, state } => {
            let tool_id = if id.is_empty() {
                format!("tool_{ordinal}")
            } else {
                id.clone()
            };
            let tool_time = parse_tool_time(state, default_time);
            Some(AssistantContent::Tool(Box::new(AssistantTool {
                id: tool_id,
                name: name.clone(),
                executed: None,
                provider_state: None,
                provider_result_state: None,
                state: parse_tool_state(state),
                time: tool_time,
            })))
        }
        ClientAssistantContent::Other => None,
    }
}

fn convert_created_time(time: Option<&MessageTime>) -> CreatedTime {
    let ms = time.and_then(|t| t.created).map(|v| v as i64).unwrap_or(0);
    CreatedTime {
        created: DateTimeUtcFromMillis::from_millis(ms),
    }
}

fn convert_model_ref(model_ref: Option<&ClientModelRef>) -> model::Ref {
    match model_ref {
        Some(m) => model::Ref {
            id: model::ID::make(m.model_id.as_deref().unwrap_or("")),
            provider_id: provider::ID::make(m.provider_id.as_deref().unwrap_or("")),
            variant: m
                .variant
                .as_deref()
                .filter(|v| !v.is_empty())
                .map(model::VariantID::make),
            connection: None,
        },
        None => model::Ref {
            id: model::ID::make(""),
            provider_id: provider::ID::make(""),
            variant: None,
            connection: None,
        },
    }
}

fn value_as_map(val: Option<&Value>) -> Option<Map<String, Value>> {
    val.and_then(Value::as_object)
        .filter(|m| !m.is_empty())
        .cloned()
}

fn json_i64(val: &Value) -> Option<i64> {
    val.as_i64()
        .or_else(|| val.as_u64().and_then(|u| i64::try_from(u).ok()))
        .or_else(|| val.as_f64().map(|f| f as i64))
}

fn parse_location_ref(val: Option<&Value>) -> location::Ref {
    match val {
        Some(Value::String(dir)) => location::Ref {
            directory: AbsolutePath::new(dir.clone()),
            workspace_id: None,
        },
        Some(Value::Object(map)) => {
            let dir = map
                .get("directory")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let workspace_id = map
                .get("workspaceID")
                .or_else(|| map.get("workspace_id"))
                .and_then(Value::as_str)
                .and_then(|id| WorkspaceID::ascending(Some(id)).ok());
            location::Ref {
                directory: AbsolutePath::new(dir),
                workspace_id,
            }
        }
        _ => location::Ref {
            directory: AbsolutePath::new(""),
            workspace_id: None,
        },
    }
}

fn parse_session_error(val: &Value) -> Option<session_error::Error> {
    match val {
        Value::Null => None,
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(session_error::Error {
                    r#type: "Error".to_owned(),
                    message: trimmed.to_owned(),
                    status: None,
                    response: None,
                    provider: None,
                    model: None,
                    url: None,
                })
            }
        }
        Value::Object(map) => {
            let err_type = map
                .get("type")
                .or_else(|| map.get("name"))
                .or_else(|| map.get("kind"))
                .and_then(Value::as_str)
                .unwrap_or("Error")
                .to_owned();
            let mut message = map
                .get("message")
                .or_else(|| map.get("error"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let response = map
                .get("response")
                .and_then(|r| r.get("body"))
                .and_then(Value::as_str)
                .map(|body| ErrorResponseBody {
                    body: body.to_owned(),
                });
            if message.is_empty()
                && let Some(ref body) = response
            {
                message = body.body.clone();
            }
            if message.is_empty() && err_type == "Error" {
                return None;
            }
            Some(session_error::Error {
                r#type: err_type,
                message,
                status: map
                    .get("status")
                    .and_then(Value::as_u64)
                    .and_then(|s| u16::try_from(s).ok()),
                response,
                provider: map
                    .get("provider")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                model: map.get("model").and_then(Value::as_str).map(str::to_owned),
                url: map.get("url").and_then(Value::as_str).map(str::to_owned),
            })
        }
        _ => None,
    }
}

fn parse_retry_action(val: &Value) -> Option<SessionRetryAction> {
    let obj = val.as_object()?;
    let title = obj
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let label = obj
        .get("label")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let link = obj
        .get("link")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if title.is_empty() && label.is_empty() && link.is_none() {
        return None;
    }
    Some(SessionRetryAction {
        reason: obj
            .get("reason")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        provider: obj
            .get("provider")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        title,
        message: obj
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        label,
        link,
    })
}

fn parse_assistant_retry(val: &Value) -> Option<(AssistantRetry, RetryMeta)> {
    let obj = val.as_object()?;
    let attempt_i64 = obj.get("attempt").and_then(json_i64).unwrap_or(1).max(1);
    let attempt_pos = PositiveInt::new(attempt_i64).ok()?;
    let next_ms_raw = obj
        .get("at")
        .or_else(|| obj.get("next"))
        .or_else(|| obj.get("nextMs"))
        .or_else(|| obj.get("next_ms"))
        .and_then(json_i64);
    let at_ms = next_ms_raw.unwrap_or(0);
    let next_ms = next_ms_raw.and_then(|ms| u64::try_from(ms).ok());

    let error = obj
        .get("error")
        .and_then(parse_session_error)
        .or_else(|| {
            obj.get("message")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(|msg| session_error::Error {
                    r#type: "RetryError".to_owned(),
                    message: msg.to_owned(),
                    status: None,
                    response: None,
                    provider: None,
                    model: None,
                    url: None,
                })
        })
        .unwrap_or_else(|| session_error::Error {
            r#type: "RetryError".to_owned(),
            message: "Retrying request".to_owned(),
            status: None,
            response: None,
            provider: None,
            model: None,
            url: None,
        });

    let action = obj.get("action").and_then(parse_retry_action);
    let message = redact_sensitive_text(&unwrap_error_message(&error.message));

    let retry = AssistantRetry {
        attempt: attempt_pos,
        at: DateTimeUtcFromMillis::from_millis(at_ms),
        error,
    };
    let meta = RetryMeta {
        attempt: attempt_i64 as u64,
        message,
        next_ms,
        action,
    };
    Some((retry, meta))
}

fn parse_assistant_snapshot(val: &Value) -> Option<AssistantSnapshot> {
    let obj = val.as_object()?;
    let start = obj
        .get("start")
        .and_then(Value::as_str)
        .map(snapshot::ID::new);
    let end = obj.get("end").and_then(Value::as_str).map(snapshot::ID::new);
    let files = obj.get("files").and_then(Value::as_array).map(|arr| {
        arr.iter()
            .filter_map(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(RelativePath::new)
            .collect::<Vec<_>>()
    });
    if start.is_none() && end.is_none() && files.is_none() {
        return None;
    }
    Some(AssistantSnapshot { start, end, files })
}

fn parse_tool_time(state: &Value, default_time: DateTimeUtcFromMillis) -> AssistantToolTime {
    let time_obj = state.get("time").and_then(Value::as_object);
    let created = time_obj
        .and_then(|t| t.get("created"))
        .and_then(json_i64)
        .map(DateTimeUtcFromMillis::from_millis)
        .unwrap_or(default_time);
    let ran = time_obj
        .and_then(|t| t.get("ran").or_else(|| t.get("start")))
        .and_then(json_i64)
        .map(DateTimeUtcFromMillis::from_millis);
    let completed = time_obj
        .and_then(|t| t.get("completed").or_else(|| t.get("end")))
        .and_then(json_i64)
        .map(DateTimeUtcFromMillis::from_millis);
    AssistantToolTime {
        created,
        ran,
        completed,
    }
}

fn parse_tool_content_list(val: &Value) -> Vec<tool::Content> {
    match val {
        Value::String(s) => vec![tool::Content::Text(TextContent { text: s.clone() })],
        Value::Array(arr) => arr
            .iter()
            .filter_map(|item| match item {
                Value::String(s) => Some(tool::Content::Text(TextContent { text: s.clone() })),
                Value::Object(obj) => match obj.get("type").and_then(Value::as_str) {
                    Some("file") => Some(tool::Content::File(FileContent {
                        uri: obj
                            .get("uri")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned(),
                        mime: obj
                            .get("mime")
                            .and_then(Value::as_str)
                            .unwrap_or("application/octet-stream")
                            .to_owned(),
                        name: obj.get("name").and_then(Value::as_str).map(str::to_owned),
                    })),
                    _ => obj.get("text").and_then(Value::as_str).map(|text| {
                        tool::Content::Text(TextContent {
                            text: text.to_owned(),
                        })
                    }),
                },
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn parse_tool_state(state: &Value) -> ToolState {
    let status = state
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("running");
    match status {
        "streaming" => {
            let input = match state.get("input") {
                Some(Value::String(s)) => s.clone(),
                Some(other) => other.to_string(),
                None => String::new(),
            };
            ToolState::Streaming(ToolStateStreaming { input })
        }
        "completed" => {
            let input = state
                .get("input")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            let mut content = state
                .get("content")
                .map(parse_tool_content_list)
                .or_else(|| state.get("output").map(parse_tool_content_list))
                .unwrap_or_default();
            if content.is_empty() {
                content.push(tool::Content::Text(TextContent {
                    text: String::new(),
                }));
            }
            let metadata = state.get("metadata").and_then(Value::as_object).cloned();
            ToolState::Completed(ToolStateCompleted {
                input,
                content,
                metadata,
            })
        }
        "error" | "failed" => {
            let input = state
                .get("input")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            let error = state
                .get("error")
                .and_then(parse_session_error)
                .unwrap_or_else(|| session_error::Error {
                    r#type: "ToolError".to_owned(),
                    message: "Tool execution failed".to_owned(),
                    status: None,
                    response: None,
                    provider: None,
                    model: None,
                    url: None,
                });
            let content = state
                .get("content")
                .map(parse_tool_content_list)
                .filter(|v| !v.is_empty());
            let metadata = state.get("metadata").and_then(Value::as_object).cloned();
            ToolState::Error(ToolStateError {
                input,
                error,
                content,
                metadata,
            })
        }
        _ => {
            let input = state
                .get("input")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            let metadata = state
                .get("metadata")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            ToolState::Running(ToolStateRunning { input, metadata })
        }
    }
}

fn parse_shell_status(status: Option<&str>) -> shell::Status {
    match status
        .unwrap_or("exited")
        .to_ascii_lowercase()
        .as_str()
    {
        "running" => shell::Status::Running,
        "timeout" => shell::Status::Timeout,
        "killed" => shell::Status::Killed,
        _ => shell::Status::Exited,
    }
}

fn parse_shell_output(val: &Value) -> Option<shell::Output> {
    match val {
        Value::String(text) => {
            let len = NonNegativeInt::new(text.len() as i64).unwrap_or_default();
            Some(shell::Output {
                output: text.clone(),
                cursor: len,
                size: len,
                truncated: false,
            })
        }
        Value::Object(map) => {
            let output = map
                .get("output")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let default_len = output.len() as i64;
            let cursor = NonNegativeInt::new(
                map.get("cursor")
                    .and_then(json_i64)
                    .unwrap_or(default_len)
                    .max(0),
            )
            .unwrap_or_default();
            let size = NonNegativeInt::new(
                map.get("size")
                    .and_then(json_i64)
                    .unwrap_or(default_len)
                    .max(0),
            )
            .unwrap_or_default();
            let truncated = map
                .get("truncated")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            Some(shell::Output {
                output,
                cursor,
                size,
                truncated,
            })
        }
        _ => None,
    }
}

fn parse_compaction_reason(reason: Option<&str>) -> CompactionReason {
    match reason
        .unwrap_or("auto")
        .to_ascii_lowercase()
        .as_str()
    {
        "manual" => CompactionReason::Manual,
        _ => CompactionReason::Auto,
    }
}

fn parse_idle_outcome(outcome: Option<&str>) -> IdleOutcome {
    match outcome
        .unwrap_or("succeeded")
        .to_ascii_lowercase()
        .as_str()
    {
        "failed" => IdleOutcome::Failed,
        "interrupted" => IdleOutcome::Interrupted,
        _ => IdleOutcome::Succeeded,
    }
}

fn find_latest_assistant_retry(
    infos: &[Info],
    retry_meta_by_id: &HashMap<String, RetryMeta>,
) -> Option<RetryMeta> {
    for info in infos.iter().rev() {
        if let Info::Assistant(assistant) = info {
            if let Some(ref retry) = assistant.retry {
                if let Some(meta) = retry_meta_by_id.get(assistant.id.as_str()) {
                    return Some(meta.clone());
                }
                return Some(RetryMeta {
                    attempt: retry.attempt.value().max(1) as u64,
                    message: redact_sensitive_text(&unwrap_error_message(&retry.error.message)),
                    next_ms: (retry.at.0 > 0).then_some(retry.at.0 as u64),
                    action: None,
                });
            }
            return None;
        }
    }
    None
}

fn build_retry_entry(
    user_message_id: &str,
    projection: &TimelineProjection,
    retry_meta_by_id: &HashMap<String, RetryMeta>,
    fallback: Option<&RetryMeta>,
) -> CanonicalTimelineEntry {
    let assistant_with_retry = projection
        .assistant_messages_by_parent
        .get(user_message_id)
        .and_then(|msgs| msgs.iter().rev().find(|m| m.retry.is_some()));

    if let Some(assistant) = assistant_with_retry {
        let id = assistant.id.as_str().to_owned();
        if let Some(meta) = retry_meta_by_id.get(&id) {
            return retry_meta_to_entry(id, meta);
        }
        if let Some(ref retry) = assistant.retry {
            return CanonicalTimelineEntry::Retry {
                id,
                attempt: retry.attempt.value().max(1) as u64,
                message: redact_sensitive_text(&unwrap_error_message(&retry.error.message)),
                next_ms: (retry.at.0 > 0).then_some(retry.at.0 as u64),
                action_title: None,
                action_label: None,
                action_link: None,
            };
        }
    }

    if let Some(meta) = fallback {
        return retry_meta_to_entry(format!("retry:{user_message_id}"), meta);
    }

    CanonicalTimelineEntry::Retry {
        id: format!("retry:{user_message_id}"),
        attempt: 1,
        message: "Retrying request".to_owned(),
        next_ms: None,
        action_title: None,
        action_label: None,
        action_link: None,
    }
}

fn retry_meta_to_entry(id: String, meta: &RetryMeta) -> CanonicalTimelineEntry {
    CanonicalTimelineEntry::Retry {
        id,
        attempt: meta.attempt,
        message: meta.message.clone(),
        next_ms: meta.next_ms,
        action_title: meta
            .action
            .as_ref()
            .map(|a| a.title.clone())
            .filter(|s| !s.is_empty()),
        action_label: meta
            .action
            .as_ref()
            .map(|a| a.label.clone())
            .filter(|s| !s.is_empty()),
        action_link: meta
            .action
            .as_ref()
            .and_then(|a| a.link.clone())
            .filter(|s| !s.is_empty()),
    }
}

fn shell_info_to_entry(sh: &Shell) -> CanonicalTimelineEntry {
    let status = match sh.status {
        shell::Status::Running => "running",
        shell::Status::Exited => "exited",
        shell::Status::Timeout => "timeout",
        shell::Status::Killed => "killed",
    }
    .to_owned();
    let exit_code = sh.exit.map(|code| code.round() as i32);
    let output = sh
        .output
        .as_ref()
        .map(|o| redact_sensitive_text(&o.output))
        .filter(|s| !s.is_empty());
    CanonicalTimelineEntry::Shell {
        id: sh.id.as_str().to_owned(),
        command: redact_sensitive_text(&sh.command),
        status,
        exit_code,
        output,
    }
}

fn emit_notice_info(
    info: &Info,
    show_system_notices: bool,
    entries: &mut Vec<CanonicalTimelineEntry>,
    hidden_system_count: &mut usize,
    emitted_notice_ids: &mut HashSet<String>,
) {
    let id = info_id(info).to_owned();
    match info {
        Info::Compaction(compaction) => {
            emitted_notice_ids.insert(id.clone());
            match compaction.as_ref() {
                Compaction::Running(c) => entries.push(CanonicalTimelineEntry::Compaction {
                    id,
                    status: "running".to_owned(),
                    reason: compaction_reason_label(c.reason).to_owned(),
                    summary: non_empty_or(&c.summary, "Compacting conversation context…"),
                }),
                Compaction::Completed(c) => entries.push(CanonicalTimelineEntry::Compaction {
                    id,
                    status: "completed".to_owned(),
                    reason: compaction_reason_label(c.reason).to_owned(),
                    summary: non_empty_or(&c.summary, "Conversation context compacted."),
                }),
                Compaction::Failed(c) => entries.push(CanonicalTimelineEntry::Compaction {
                    id,
                    status: "failed".to_owned(),
                    reason: compaction_reason_label(c.reason).to_owned(),
                    summary: redact_sensitive_text(&unwrap_error_message(&c.error.message)),
                }),
            }
        }
        Info::AgentSwitched(m) => {
            emitted_notice_ids.insert(id.clone());
            let detail = match m.previous.as_ref() {
                Some(prev) if !prev.as_str().is_empty() && prev.as_str() != m.agent.as_str() => {
                    format!("Switched from {} to {}", prev.as_str(), m.agent.as_str())
                }
                _ => format!("Active agent: {}", m.agent.as_str()),
            };
            entries.push(CanonicalTimelineEntry::Notice {
                id,
                kind: "agent-switched".to_owned(),
                title: "Agent Switched".to_owned(),
                detail,
                restricted: false,
            });
        }
        Info::ModelSwitched(m) => {
            emitted_notice_ids.insert(id.clone());
            let next_label = format_model_ref(&m.model);
            let detail = match m.previous.as_ref() {
                Some(prev) if !format_model_ref(prev).is_empty() => {
                    format!("{} → {}", format_model_ref(prev), next_label)
                }
                _ => format!("Active model: {next_label}"),
            };
            entries.push(CanonicalTimelineEntry::Notice {
                id,
                kind: "model-switched".to_owned(),
                title: "Model Switched".to_owned(),
                detail,
                restricted: false,
            });
        }
        Info::LocationSwitched(m) => {
            emitted_notice_ids.insert(id.clone());
            let detail = match m.subpath.as_ref() {
                Some(sub) if !sub.as_str().is_empty() => {
                    format!("{} ({})", m.location.directory.as_str(), sub.as_str())
                }
                _ => m.location.directory.as_str().to_owned(),
            };
            entries.push(CanonicalTimelineEntry::Notice {
                id,
                kind: "location-switched".to_owned(),
                title: "Workspace Switched".to_owned(),
                detail,
                restricted: false,
            });
        }
        Info::Skill(m) => {
            emitted_notice_ids.insert(id.clone());
            let skill_name = m.name.0.trim();
            let title = if skill_name.is_empty() {
                "Skill Loaded".to_owned()
            } else {
                format!("Skill: {skill_name}")
            };
            let detail = if m.text.trim().is_empty() {
                format!("Loaded skill {skill_name}")
            } else {
                redact_sensitive_text(&truncate_chars(m.text.trim(), 160))
            };
            entries.push(CanonicalTimelineEntry::Notice {
                id,
                kind: "skill".to_owned(),
                title,
                detail,
                restricted: false,
            });
        }
        Info::System(m) => {
            if is_restricted_notice(&m.text, m.description.as_deref(), m.metadata.as_ref()) {
                emitted_notice_ids.insert(id.clone());
                entries.push(CanonicalTimelineEntry::Notice {
                    id,
                    kind: "restricted".to_owned(),
                    title: "Restricted Content Withheld".to_owned(),
                    detail: restricted_notice_detail(
                        &m.text,
                        m.description.as_deref(),
                        m.metadata.as_ref(),
                    ),
                    restricted: true,
                });
                return;
            }
            let summary = m
                .description
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&m.text)
                .trim();
            if summary.is_empty() {
                return;
            }
            if is_internal_noise_notice(summary) && !show_system_notices {
                *hidden_system_count += 1;
                return;
            }
            emitted_notice_ids.insert(id.clone());
            entries.push(CanonicalTimelineEntry::Notice {
                id,
                kind: "system".to_owned(),
                title: "System Notice".to_owned(),
                detail: redact_sensitive_text(&truncate_chars(summary, 180)),
                restricted: false,
            });
        }
        Info::Synthetic(m) => {
            if is_restricted_notice(&m.text, m.description.as_deref(), m.metadata.as_ref()) {
                emitted_notice_ids.insert(id.clone());
                entries.push(CanonicalTimelineEntry::Notice {
                    id,
                    kind: "restricted".to_owned(),
                    title: "Restricted Content Withheld".to_owned(),
                    detail: restricted_notice_detail(
                        &m.text,
                        m.description.as_deref(),
                        m.metadata.as_ref(),
                    ),
                    restricted: true,
                });
                return;
            }
            let summary = m
                .description
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&m.text)
                .trim();
            if summary.is_empty() {
                return;
            }
            if !show_system_notices && !timeline_notice_required(info) {
                *hidden_system_count += 1;
                return;
            }
            emitted_notice_ids.insert(id.clone());
            entries.push(CanonicalTimelineEntry::Notice {
                id,
                kind: "synthetic".to_owned(),
                title: "Session Event".to_owned(),
                detail: redact_sensitive_text(&truncate_chars(summary, 180)),
                restricted: false,
            });
        }
        Info::User(_) | Info::Assistant(_) | Info::Shell(_) | Info::Idle(_) => {}
    }
}

fn restricted_notice_entry_if_missing(
    info: &Info,
    emitted_notice_ids: &HashSet<String>,
) -> Option<CanonicalTimelineEntry> {
    let id = info_id(info);
    if emitted_notice_ids.contains(id) {
        return None;
    }
    match info {
        Info::System(m)
            if is_restricted_notice(&m.text, m.description.as_deref(), m.metadata.as_ref()) =>
        {
            Some(CanonicalTimelineEntry::Notice {
                id: id.to_owned(),
                kind: "restricted".to_owned(),
                title: "Restricted Content Withheld".to_owned(),
                detail: restricted_notice_detail(
                    &m.text,
                    m.description.as_deref(),
                    m.metadata.as_ref(),
                ),
                restricted: true,
            })
        }
        Info::Synthetic(m)
            if is_restricted_notice(&m.text, m.description.as_deref(), m.metadata.as_ref()) =>
        {
            Some(CanonicalTimelineEntry::Notice {
                id: id.to_owned(),
                kind: "restricted".to_owned(),
                title: "Restricted Content Withheld".to_owned(),
                detail: restricted_notice_detail(
                    &m.text,
                    m.description.as_deref(),
                    m.metadata.as_ref(),
                ),
                restricted: true,
            })
        }
        _ => None,
    }
}

fn value_mentions_vault_withhold(val: &Value) -> bool {
    match val {
        Value::String(s) => s.to_ascii_lowercase().contains("vault.withhold"),
        Value::Array(arr) => arr.iter().any(value_mentions_vault_withhold),
        Value::Object(map) => map.iter().any(|(k, v)| {
            k.to_ascii_lowercase().contains("vault.withhold")
                || (k == "restricted" && v.as_bool() == Some(true))
                || value_mentions_vault_withhold(v)
        }),
        _ => false,
    }
}

fn is_restricted_notice(
    text: &str,
    description: Option<&str>,
    metadata: Option<&Map<String, Value>>,
) -> bool {
    if text.to_ascii_lowercase().contains("vault.withhold") {
        return true;
    }
    if description.is_some_and(|d| d.to_ascii_lowercase().contains("vault.withhold")) {
        return true;
    }
    if let Some(meta) = metadata {
        if meta.get("restricted").and_then(Value::as_bool) == Some(true) {
            return true;
        }
        if meta.contains_key("vault.withhold") {
            return true;
        }
        if meta.iter().any(|(k, v)| {
            k.to_ascii_lowercase().contains("vault.withhold") || value_mentions_vault_withhold(v)
        }) {
            return true;
        }
    }
    false
}

fn restricted_notice_detail(
    text: &str,
    description: Option<&str>,
    metadata: Option<&Map<String, Value>>,
) -> String {
    if let Some(reason) = metadata
        .and_then(|m| m.get("reason").or_else(|| m.get("summary")))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return redact_sensitive_text(&truncate_chars(reason, 180));
    }
    if let Some(desc) = description
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "Restricted content withheld")
    {
        return redact_sensitive_text(&truncate_chars(desc, 180));
    }
    let trimmed = text.trim();
    if !trimmed.is_empty() {
        return redact_sensitive_text(&truncate_chars(trimmed, 180));
    }
    "Sensitive content was withheld by vault policy.".to_owned()
}

fn is_internal_noise_notice(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    (lower.starts_with("loaded ") && (lower.contains("agents.md") || lower.contains("claude.md")))
        || lower.contains("unfinished todo items")
        || lower.contains("continue working instead of giving a final response")
        || lower.starts_with("<system-reminder>")
}

fn compaction_reason_label(reason: CompactionReason) -> &'static str {
    match reason {
        CompactionReason::Auto => "auto",
        CompactionReason::Manual => "manual",
    }
}

fn non_empty_or(text: &str, fallback: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        fallback.to_owned()
    } else {
        redact_sensitive_text(trimmed)
    }
}

fn format_model_ref(model_ref: &model::Ref) -> String {
    let model_id = model_ref.id.as_str().trim();
    let provider_id = model_ref.provider_id.as_str().trim();
    let base = match (provider_id.is_empty(), model_id.is_empty()) {
        (true, true) => return String::new(),
        (true, false) => model_id.to_owned(),
        (false, true) => provider_id.to_owned(),
        (false, false) => format!("{provider_id}/{model_id}"),
    };
    match model_ref.variant.as_ref() {
        Some(v) if !v.as_str().is_empty() => format!("{base} ({})", v.as_str()),
        _ => base,
    }
}

fn format_assistant_footer(assistant: &Assistant) -> String {
    let mut parts = Vec::new();
    let agent_name = assistant.agent.as_str().trim();
    parts.push(if agent_name.is_empty() {
        "Assistant".to_owned()
    } else {
        agent_name.to_owned()
    });

    let model_id = assistant.model.id.as_str().trim();
    if !model_id.is_empty() {
        let model_label = match assistant.model.variant.as_ref() {
            Some(v) if !v.as_str().is_empty() => format!("{model_id} ({})", v.as_str()),
            _ => model_id.to_owned(),
        };
        parts.push(model_label);
    }

    if let Some(done) = assistant.time.completed
        && done.0 > assistant.time.created.0
    {
        parts.push(format_elapsed_ms(done.0 - assistant.time.created.0));
    }

    parts.join(" · ")
}

fn tool_to_step(tool: &AssistantTool) -> ToolStep {
    let status = match &tool.state {
        ToolState::Streaming(_) => "streaming",
        ToolState::Running(_) => "running",
        ToolState::Completed(_) => {
            if current_tool_failed(tool) {
                "error"
            } else {
                "completed"
            }
        }
        ToolState::Error(_) => "error",
    }
    .to_owned();

    let detail = extract_tool_detail(tool).map(|d| redact_sensitive_text(&d));

    let input_val = current_tool_input(tool);
    let full_input = if input_val.is_empty() {
        None
    } else {
        serde_json::to_string_pretty(&input_val)
            .ok()
            .map(|s| redact_sensitive_text(&truncate_chars(&s, 4000)))
    };

    let full_output = match &tool.state {
        ToolState::Completed(done) => {
            let mut parts: Vec<String> = Vec::new();
            for item in &done.content {
                if let Ok(val) = serde_json::to_value(item) {
                    if let Some(txt) = val.get("text").and_then(Value::as_str) {
                        if !txt.trim().is_empty() {
                            parts.push(txt.to_owned());
                        }
                    } else if let Some(s) = val.as_str()
                        && !s.trim().is_empty()
                    {
                        parts.push(s.to_owned());
                    }
                }
            }
            if parts.is_empty()
                && let Some(meta) = &done.metadata
                && let Some(diff) = meta.get("diff").and_then(Value::as_str)
            {
                parts.push(diff.to_owned());
            }
            let joined = parts.join("\n");
            let text = joined.trim();
            if text.is_empty() {
                None
            } else {
                Some(redact_sensitive_text(&truncate_chars(text, 6000)))
            }
        }
        ToolState::Error(err) => {
            let msg = unwrap_error_message(&err.error.message);
            if msg.trim().is_empty() {
                None
            } else {
                Some(redact_sensitive_text(&truncate_chars(&msg, 4000)))
            }
        }
        _ => None,
    };

    ToolStep {
        id: tool.id.clone(),
        name: tool.name.clone(),
        status,
        detail,
        full_input,
        full_output,
    }
}

fn extract_tool_detail(tool: &AssistantTool) -> Option<String> {
    let input = current_tool_input(tool);
    for key in [
        "command",
        "file_path",
        "filePath",
        "path",
        "pattern",
        "query",
        "url",
        "title",
    ] {
        if let Some(s) = input.get(key).and_then(Value::as_str) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(truncate_chars(trimmed, 68));
            }
        }
    }
    if let ToolState::Error(err) = &tool.state {
        let msg = unwrap_error_message(&err.error.message);
        let trimmed = msg.trim();
        if !trimmed.is_empty() {
            return Some(truncate_chars(trimmed, 68));
        }
    }
    None
}

fn summarize_tool_steps(steps: &[ToolStep], duration: Option<&str>) -> String {
    let mut counts: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for step in steps {
        let entry = counts.entry(step.name.as_str()).or_insert((0, 0));
        entry.0 += 1;
        if step.status == "error" {
            entry.1 += 1;
        }
    }

    let mut ranked: Vec<(&str, usize, usize)> = counts
        .into_iter()
        .map(|(k, (total, errs))| (k, total, errs))
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));

    let mut parts: Vec<String> = Vec::new();
    for (name, total, errs) in ranked.into_iter().take(3) {
        let label = match name {
            "shell" | "bash" | "execute" => {
                if total == 1 {
                    "Ran 1 command".to_owned()
                } else {
                    format!("Ran {total} commands")
                }
            }
            "read" | "read_file" => format!("read {total}"),
            "patch" | "edit" | "write" | "apply_patch" => format!("edited {total}"),
            "glob" | "grep" | "search" => format!("searched {total}"),
            other => format!("{total} {other}"),
        };
        if errs > 0 {
            parts.push(format!("{label} ({errs} failed)"));
        } else {
            parts.push(label);
        }
    }

    let prefix = match duration {
        Some(d) => format!("Worked for {d}"),
        None => format!(
            "Worked ({} step{})",
            steps.len(),
            if steps.len() == 1 { "" } else { "s" }
        ),
    };
    if parts.is_empty() {
        prefix
    } else {
        format!("{prefix} · {}", parts.join(", "))
    }
}

fn has_snapshot_files(messages: &[Assistant]) -> bool {
    messages.iter().any(|msg| {
        msg.snapshot
            .as_ref()
            .and_then(|s| s.files.as_ref())
            .is_some_and(|files| !files.is_empty())
    })
}

fn collect_turn_changed_files(
    user_message_id: &str,
    projection: &TimelineProjection,
) -> Vec<String> {
    let Some(msgs) = projection.assistant_messages_by_parent.get(user_message_id) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut files = Vec::new();

    for msg in msgs {
        if let Some(snapshot_files) = msg.snapshot.as_ref().and_then(|s| s.files.as_ref()) {
            for rel in snapshot_files {
                let path = rel.as_str().trim();
                if !path.is_empty() && seen.insert(path.to_owned()) {
                    files.push(path.to_owned());
                }
            }
        }
    }

    for change in edited_files(&turn_tools(msgs)) {
        let path = change.path.trim();
        if !path.is_empty() && seen.insert(path.to_owned()) {
            files.push(path.to_owned());
        }
    }

    files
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn decode_messages(items: Value) -> Vec<SessionMessage> {
        serde_json::from_value(items).expect("decode SessionMessage fixtures")
    }

    #[test]
    fn projects_user_work_summary_and_assistant_reply() {
        let messages = decode_messages(json!([
            {
                "type": "user",
                "id": "msg_u1",
                "text": "Inspect the timeline projection"
            },
            {
                "type": "assistant",
                "id": "msg_a1",
                "agent": "creator",
                "model": { "providerID": "anthropic", "id": "claude-sonnet-4", "variant": "high" },
                "time": { "created": 1000, "completed": 6000 },
                "content": [
                    {
                        "type": "tool",
                        "id": "tc_1",
                        "name": "read",
                        "state": {
                            "status": "completed",
                            "input": { "path": "src/main.rs" },
                            "content": [{ "type": "text", "text": "fn main() {}" }]
                        }
                    },
                    {
                        "type": "tool",
                        "id": "tc_2",
                        "name": "shell",
                        "state": {
                            "status": "completed",
                            "input": { "command": "cargo test" },
                            "content": [{ "type": "text", "text": "ok" }],
                            "metadata": { "exit": 1 }
                        }
                    },
                    {
                        "type": "text",
                        "text": "I reviewed the projection and found one failing test."
                    }
                ]
            }
        ]));

        let projected = project_canonical_timeline(&messages, "compact", false, false, &[], 10_000);
        assert!(!projected.has_active_retry);
        assert_eq!(projected.hidden_system_count, 0);

        assert_eq!(projected.entries.len(), 3);
        assert_eq!(
            projected.entries[0],
            CanonicalTimelineEntry::User {
                id: "msg_u1".to_owned(),
                text: "Inspect the timeline projection".to_owned(),
                attachments: Vec::new(),
                comments: Vec::new(),
            }
        );

        match &projected.entries[1] {
            CanonicalTimelineEntry::WorkSummary {
                summary,
                failed_count,
                steps,
                ..
            } => {
                assert_eq!(*failed_count, 1);
                assert_eq!(steps.len(), 2);
                assert_eq!(steps[0].name, "read");
                assert_eq!(steps[0].status, "completed");
                assert_eq!(steps[0].detail.as_deref(), Some("src/main.rs"));
                assert_eq!(steps[1].name, "shell");
                assert_eq!(steps[1].status, "error");
                assert!(summary.contains("Worked for 5s"), "summary was: {summary}");
                assert!(summary.contains("failed"), "summary was: {summary}");
            }
            other => panic!("expected WorkSummary, got {other:?}"),
        }

        assert_eq!(
            projected.entries[2],
            CanonicalTimelineEntry::AssistantReply {
                id: "msg_a1".to_owned(),
                text: "I reviewed the projection and found one failing test.".to_owned(),
                footer: "creator · claude-sonnet-4 (high) · 5s".to_owned(),
            }
        );
    }

    #[test]
    fn projects_shell_row_with_exit_code_and_redacted_output() {
        let messages = decode_messages(json!([
            {
                "type": "shell",
                "id": "msg_sh1",
                "command": "env | grep ANTHROPIC",
                "status": "exited",
                "exit": 0,
                "output": {
                    "output": "ANTHROPIC_API_KEY=sk-ant-abcdefghijklmnopqrstuvwxyz0123456789\nOK",
                    "cursor": 64,
                    "size": 64,
                    "truncated": false
                }
            }
        ]));

        let projected =
            project_canonical_timeline(&messages, "everything", false, false, &[], 10_000);
        assert_eq!(projected.entries.len(), 1);
        match &projected.entries[0] {
            CanonicalTimelineEntry::Shell {
                id,
                command,
                status,
                exit_code,
                output,
            } => {
                assert_eq!(id, "msg_sh1");
                assert_eq!(command, "env | grep ANTHROPIC");
                assert_eq!(status, "exited");
                assert_eq!(*exit_code, Some(0));
                let text = output.as_deref().expect("shell output");
                assert!(!text.contains("sk-ant-"));
                assert!(text.contains("[redacted:anthropic-key]"));
            }
            other => panic!("expected Shell entry, got {other:?}"),
        }
    }

    #[test]
    fn projects_typed_notices_and_never_hides_restricted_vault_withhold() {
        let messages = decode_messages(json!([
            {
                "type": "agent-switched",
                "id": "msg_as1",
                "agent": "review",
                "previous": "creator"
            },
            {
                "type": "model-switched",
                "id": "msg_ms1",
                "model": { "providerID": "openai", "id": "gpt-5.4", "variant": "high" },
                "previous": { "providerID": "anthropic", "id": "claude-sonnet-4" }
            },
            {
                "type": "location-switched",
                "id": "msg_ls1",
                "location": { "directory": "/repo/redcode" },
                "subpath": "apps/desktop-gpui"
            },
            {
                "type": "skill",
                "id": "msg_sk1",
                "name": "rust-refactor",
                "text": "Apply Rust 2024 idioms cleanly."
            },
            {
                "type": "synthetic",
                "id": "msg_vault1",
                "text": "Sensitive secret was withheld.",
                "metadata": { "source": "vault.withhold", "restricted": true }
            }
        ]));

        let full = project_canonical_timeline(&messages, "everything", false, false, &[], 10_000);
        assert_eq!(full.entries.len(), 5);
        assert!(matches!(
            &full.entries[0],
            CanonicalTimelineEntry::Notice { kind, title, detail, restricted: false, .. }
                if kind == "agent-switched"
                    && title == "Agent Switched"
                    && detail.contains("creator")
                    && detail.contains("review")
        ));
        assert!(matches!(
            &full.entries[1],
            CanonicalTimelineEntry::Notice { kind, detail, restricted: false, .. }
                if kind == "model-switched" && detail.contains("openai/gpt-5.4 (high)")
        ));
        assert!(matches!(
            &full.entries[2],
            CanonicalTimelineEntry::Notice { kind, detail, restricted: false, .. }
                if kind == "location-switched"
                    && detail == "/repo/redcode (apps/desktop-gpui)"
        ));
        assert!(matches!(
            &full.entries[3],
            CanonicalTimelineEntry::Notice { kind, title, restricted: false, .. }
                if kind == "skill" && title == "Skill: rust-refactor"
        ));
        assert!(matches!(
            &full.entries[4],
            CanonicalTimelineEntry::Notice { kind, title, restricted: true, .. }
                if kind == "restricted" && title == "Restricted Content Withheld"
        ));

        // Even under `text-only` preset with system notices off, `vault.withhold` is NEVER hidden.
        let text_only =
            project_canonical_timeline(&messages, "text-only", false, false, &[], 10_000);
        assert!(text_only.entries.iter().any(|entry| matches!(
            entry,
            CanonicalTimelineEntry::Notice {
                id,
                kind,
                restricted: true,
                ..
            } if id == "msg_vault1" && kind == "restricted"
        )));
    }

    #[test]
    fn projects_streaming_thinking_row() {
        let messages = decode_messages(json!([
            {
                "type": "user",
                "id": "msg_u1",
                "text": "Explain the architecture"
            },
            {
                "type": "assistant",
                "id": "msg_a1",
                "agent": "creator",
                "time": { "created": 1000 },
                "content": [
                    {
                        "type": "reasoning",
                        "text": "Evaluating module boundaries and data flow..."
                    }
                ]
            }
        ]));

        let projected =
            project_canonical_timeline(&messages, "everything", false, true, &[], 4_000);
        assert!(projected.entries.iter().any(|entry| matches!(
            entry,
            CanonicalTimelineEntry::Thinking { text, active: true, .. }
                if text == "Evaluating module boundaries and data flow..."
        )));
    }

    #[test]
    fn projects_unwrapped_error_and_active_retry_with_countdown() {
        let error_messages = decode_messages(json!([
            {
                "type": "user",
                "id": "msg_u1",
                "text": "Run analysis"
            },
            {
                "type": "assistant",
                "id": "msg_a1",
                "agent": "creator",
                "time": { "created": 1000, "completed": 2000 },
                "error": {
                    "type": "ProviderError",
                    "message": "Error: {\"error\":{\"type\":\"rate_limit_error\",\"message\":\"Quota exceeded\"}}"
                },
                "content": []
            }
        ]));

        let projected_err =
            project_canonical_timeline(&error_messages, "compact", false, false, &[], 5_000);
        assert!(!projected_err.has_active_retry);
        assert!(projected_err.entries.iter().any(|entry| matches!(
            entry,
            CanonicalTimelineEntry::Error { text, .. }
                if text == "rate_limit_error: Quota exceeded"
        )));

        let retry_messages = decode_messages(json!([
            {
                "type": "user",
                "id": "msg_u2",
                "text": "Continue build"
            },
            {
                "type": "assistant",
                "id": "msg_a2",
                "agent": "creator",
                "time": { "created": 10_000 },
                "retry": {
                    "attempt": 3,
                    "at": 24_500,
                    "error": {
                        "type": "RateLimitError",
                        "message": "Too many requests"
                    },
                    "action": {
                        "title": "Upgrade plan",
                        "label": "Open billing",
                        "link": "https://example.com/billing"
                    }
                },
                "content": []
            }
        ]));

        let projected_retry =
            project_canonical_timeline(&retry_messages, "compact", false, true, &[], 20_000);
        assert!(projected_retry.has_active_retry);
        assert!(projected_retry.entries.iter().any(|entry| matches!(
            entry,
            CanonicalTimelineEntry::Retry {
                attempt: 3,
                message,
                next_ms: Some(24_500),
                action_title: Some(title),
                action_label: Some(label),
                action_link: Some(link),
                ..
            } if message == "Too many requests"
                && title == "Upgrade plan"
                && label == "Open billing"
                && link == "https://example.com/billing"
        )));

        assert_eq!(format_retry_countdown(None, 20_000), None);
        assert_eq!(
            format_retry_countdown(Some(24_500), 20_000).as_deref(),
            Some("Retrying in 5s")
        );
        assert_eq!(
            format_retry_countdown(Some(20_000), 20_000).as_deref(),
            Some("Retrying now…")
        );
        assert_eq!(
            format_retry_countdown(Some(19_000), 20_000).as_deref(),
            Some("Retrying now…")
        );
    }

    #[test]
    fn projects_compaction_running_completed_failed_and_queued() {
        let messages = decode_messages(json!([
            {
                "type": "user",
                "id": "msg_u1",
                "text": "Summarize history"
            },
            {
                "type": "compaction",
                "id": "msg_c1",
                "status": "running",
                "reason": "auto",
                "summary": "Compacting 40 turns…"
            },
            {
                "type": "compaction",
                "id": "msg_c2",
                "status": "completed",
                "reason": "manual",
                "summary": "Compacted 40 turns into 1 summary."
            },
            {
                "type": "compaction",
                "id": "msg_c3",
                "status": "failed",
                "reason": "auto",
                "error": {
                    "type": "CompactionError",
                    "message": "Token budget exceeded"
                }
            }
        ]));

        let queued = ["inbox_comp_1".to_owned()];
        let projected =
            project_canonical_timeline(&messages, "compact", false, false, &queued, 10_000);

        assert!(projected.entries.iter().any(|entry| matches!(
            entry,
            CanonicalTimelineEntry::Compaction { id, status, reason, summary }
                if id == "msg_c1" && status == "running" && reason == "auto" && summary == "Compacting 40 turns…"
        )));
        assert!(projected.entries.iter().any(|entry| matches!(
            entry,
            CanonicalTimelineEntry::Compaction { id, status, reason, summary }
                if id == "msg_c2" && status == "completed" && reason == "manual" && summary == "Compacted 40 turns into 1 summary."
        )));
        assert!(projected.entries.iter().any(|entry| matches!(
            entry,
            CanonicalTimelineEntry::Compaction { id, status, reason, summary }
                if id == "msg_c3" && status == "failed" && reason == "auto" && summary == "Token budget exceeded"
        )));
        assert!(projected.entries.iter().any(|entry| matches!(
            entry,
            CanonicalTimelineEntry::Compaction { id, status, reason, summary }
                if id == "inbox_comp_1"
                    && status == "queued"
                    && reason == "manual"
                    && summary.contains("Compaction queued")
        )));
    }

    #[test]
    fn projects_turn_divider_and_turn_changes() {
        let messages = decode_messages(json!([
            {
                "type": "user",
                "id": "msg_u1",
                "text": "Update timeline files"
            },
            {
                "type": "assistant",
                "id": "msg_a1",
                "agent": "creator",
                "time": { "created": 1000, "completed": 2000 },
                "error": {
                    "type": "MessageAbortedError",
                    "message": "Interrupted by user"
                },
                "content": [
                    {
                        "type": "text",
                        "text": "Starting edit…"
                    }
                ]
            },
            {
                "type": "assistant",
                "id": "msg_a2",
                "agent": "creator",
                "time": { "created": 2500, "completed": 4000 },
                "snapshot": {
                    "start": "snap_1",
                    "end": "snap_2",
                    "files": ["apps/desktop-gpui/src/timeline_projection.rs", "apps/desktop-gpui/src/view.rs"]
                },
                "content": [
                    {
                        "type": "text",
                        "text": "Finished updating both files."
                    }
                ]
            }
        ]));

        let projected = project_canonical_timeline(&messages, "compact", false, false, &[], 5_000);
        assert!(projected.entries.iter().any(|entry| matches!(
            entry,
            CanonicalTimelineEntry::TurnDivider { id } if id == "msg_u1"
        )));
        assert!(projected.entries.iter().any(|entry| matches!(
            entry,
            CanonicalTimelineEntry::TurnChanges { id, files }
                if id == "msg_u1"
                    && files.as_slice()
                        == [
                            "apps/desktop-gpui/src/timeline_projection.rs",
                            "apps/desktop-gpui/src/view.rs",
                        ]
        )));
    }

    #[test]
    fn respects_timeline_detail_presets_everything_vs_text_only() {
        let messages = decode_messages(json!([
            {
                "type": "user",
                "id": "msg_u1",
                "text": "Check status"
            },
            {
                "type": "assistant",
                "id": "msg_a1",
                "agent": "creator",
                "time": { "created": 1000, "completed": 3000 },
                "content": [
                    {
                        "type": "reasoning",
                        "text": "Thinking through the repository state."
                    },
                    {
                        "type": "tool",
                        "id": "tc_1",
                        "name": "read",
                        "state": {
                            "status": "completed",
                            "input": { "path": "Cargo.toml" },
                            "content": [{ "type": "text", "text": "[workspace]" }]
                        }
                    },
                    {
                        "type": "text",
                        "text": "Workspace is healthy."
                    }
                ]
            }
        ]));

        let everything =
            project_canonical_timeline(&messages, "everything", false, false, &[], 5_000);
        assert!(
            everything
                .entries
                .iter()
                .any(|e| matches!(e, CanonicalTimelineEntry::Thinking { .. }))
        );
        assert!(
            everything
                .entries
                .iter()
                .any(|e| matches!(e, CanonicalTimelineEntry::WorkSummary { .. }))
        );
        assert!(
            everything
                .entries
                .iter()
                .any(|e| matches!(e, CanonicalTimelineEntry::AssistantReply { .. }))
        );

        let text_only =
            project_canonical_timeline(&messages, "text-only", false, false, &[], 5_000);
        assert!(
            !text_only
                .entries
                .iter()
                .any(|e| matches!(e, CanonicalTimelineEntry::Thinking { .. }))
        );
        assert!(
            !text_only
                .entries
                .iter()
                .any(|e| matches!(e, CanonicalTimelineEntry::WorkSummary { .. }))
        );
        assert_eq!(text_only.entries.len(), 2);
        assert!(matches!(
            text_only.entries[0],
            CanonicalTimelineEntry::User { .. }
        ));
        assert!(matches!(
            text_only.entries[1],
            CanonicalTimelineEntry::AssistantReply { .. }
        ));
    }

    #[test]
    fn tracks_hidden_system_notices_until_toggled() {
        let messages = decode_messages(json!([
            {
                "type": "system",
                "id": "msg_sys1",
                "text": "Loaded AGENTS.md from repository root"
            },
            {
                "type": "synthetic",
                "id": "msg_syn1",
                "text": "Internal bookkeeping checkpoint",
                "description": "Internal bookkeeping checkpoint"
            }
        ]));

        let hidden = project_canonical_timeline(&messages, "everything", false, false, &[], 5_000);
        assert_eq!(hidden.hidden_system_count, 2);
        assert!(hidden.entries.is_empty());

        let shown = project_canonical_timeline(&messages, "everything", true, false, &[], 5_000);
        assert_eq!(shown.hidden_system_count, 0);
        assert_eq!(shown.entries.len(), 2);
    }
}
