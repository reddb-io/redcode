//! 1:1 port of `packages/session-ui/src/timeline/turn.ts`.

use crate::schema::session_message::{Assistant, AssistantContent, AssistantTool, ToolState};
use crate::session_ui::message::current_tool_state::{
    current_tool_failed, current_tool_input, current_tool_metadata,
};
use crate::session_ui::timeline::timeline_row::{self, TimelineRow};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// What a step did, in the order a turn summary lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StepKind {
    Command,
    Edit,
    Read,
    Search,
    Web,
    Agent,
    Skill,
    Other,
}

pub const STEP_KINDS: [StepKind; 8] = [
    StepKind::Command,
    StepKind::Edit,
    StepKind::Read,
    StepKind::Search,
    StepKind::Web,
    StepKind::Agent,
    StepKind::Skill,
    StepKind::Other,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StepCount {
    pub kind: StepKind,
    pub count: usize,
    pub failed: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LiveActivityKind {
    Command,
    Edit,
    Read,
    Search,
    Web,
    Agent,
    Skill,
    Other,
    Thinking,
    Writing,
    Working,
}

impl From<StepKind> for LiveActivityKind {
    fn from(kind: StepKind) -> Self {
        match kind {
            StepKind::Command => Self::Command,
            StepKind::Edit => Self::Edit,
            StepKind::Read => Self::Read,
            StepKind::Search => Self::Search,
            StepKind::Web => Self::Web,
            StepKind::Agent => Self::Agent,
            StepKind::Skill => Self::Skill,
            StepKind::Other => Self::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileChangeStatus {
    Added,
    Deleted,
    Modified,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileChange {
    pub path: String,
    pub additions: usize,
    pub deletions: usize,
    pub status: FileChangeStatus,
}

fn step_key(kind: StepKind, has_failed: bool) -> &'static str {
    match (kind, has_failed) {
        (StepKind::Command, false) => "ui.sessionTurn.steps.command",
        (StepKind::Command, true) => "ui.sessionTurn.steps.commandFailed",
        (StepKind::Edit, false) => "ui.sessionTurn.steps.edit",
        (StepKind::Edit, true) => "ui.sessionTurn.steps.editFailed",
        (StepKind::Read, false) => "ui.sessionTurn.steps.read",
        (StepKind::Read, true) => "ui.sessionTurn.steps.readFailed",
        (StepKind::Search, false) => "ui.sessionTurn.steps.search",
        (StepKind::Search, true) => "ui.sessionTurn.steps.searchFailed",
        (StepKind::Web, false) => "ui.sessionTurn.steps.web",
        (StepKind::Web, true) => "ui.sessionTurn.steps.webFailed",
        (StepKind::Agent, false) => "ui.sessionTurn.steps.agent",
        (StepKind::Agent, true) => "ui.sessionTurn.steps.agentFailed",
        (StepKind::Skill, false) => "ui.sessionTurn.steps.skill",
        (StepKind::Skill, true) => "ui.sessionTurn.steps.skillFailed",
        (StepKind::Other, false) => "ui.sessionTurn.steps.other",
        (StepKind::Other, true) => "ui.sessionTurn.steps.otherFailed",
    }
}

pub trait StepSummaryI18n {
    fn plural(&self, key: &str, count: usize, failed: usize) -> String;
    fn list(&self, items: &[String]) -> String;
}

/// "Ran 3 commands (1 failed), edited 4 files, searched code": one phrase per kind, joined as
/// a localized list. Phrases are written to continue a sentence, so the first is capitalized.
pub fn step_summary<I: StepSummaryI18n>(counts: &[StepCount], i18n: &I) -> String {
    let items: Vec<String> = counts
        .iter()
        .map(|item| i18n.plural(step_key(item.kind, item.failed > 0), item.count, item.failed))
        .collect();
    let text = i18n.list(&items);
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    format!("{}{}", first.to_uppercase(), chars.as_str())
}

pub fn step_kind(name: &str) -> Option<StepKind> {
    match name {
        "shell" | "execute" | "bash" => Some(StepKind::Command),
        "edit" | "write" | "patch" | "apply_patch" | "multiedit" => Some(StepKind::Edit),
        "read" => Some(StepKind::Read),
        "grep" | "glob" | "list" | "codesearch" => Some(StepKind::Search),
        "websearch" | "webfetch" => Some(StepKind::Web),
        "subagent" | "task" => Some(StepKind::Agent),
        "skill" => Some(StepKind::Skill),
        // Bookkeeping tools are not work a person scans a turn for.
        "todowrite" | "todoread" | "question" => None,
        _ => Some(StepKind::Other),
    }
}

/// Per-kind step counts for a run of tools. Edits and reads count distinct files, the
/// rest count calls; `commands` adds shell runs that are not tool calls (user `!` shells).
pub fn count_steps(tools: &[AssistantTool], commands: usize) -> Vec<StepCount> {
    #[derive(Default)]
    struct Bucket {
        calls: usize,
        failed: usize,
        files: HashSet<String>,
    }

    let mut kinds: HashMap<StepKind, Bucket> = HashMap::new();
    for tool in tools {
        let Some(kind) = step_kind(&tool.name) else {
            continue;
        };
        let current = kinds.entry(kind).or_default();
        current.calls += 1;
        if current_tool_failed(tool) {
            current.failed += 1;
        }
        if !matches!(kind, StepKind::Edit | StepKind::Read) {
            continue;
        }
        let paths = tool_paths(tool);
        if paths.is_empty() {
            current.files.insert(format!("tool:{}", tool.id));
        } else {
            for path in paths {
                current.files.insert(path);
            }
        }
    }
    if commands > 0 {
        kinds.entry(StepKind::Command).or_default().calls += commands;
    }

    STEP_KINDS
        .into_iter()
        .filter_map(|kind| {
            let current = kinds.get(&kind)?;
            let count = if matches!(kind, StepKind::Edit | StepKind::Read) {
                current.files.len()
            } else {
                current.calls
            };
            Some(StepCount {
                kind,
                count,
                failed: current.failed,
            })
        })
        .collect()
}

/// Files a set of tools changed, summed per path and ordered by the size of the change.
pub fn edited_files(tools: &[AssistantTool]) -> Vec<FileChange> {
    struct Entry {
        change: FileChange,
        order: usize,
    }

    let mut files: HashMap<String, Entry> = HashMap::new();
    for tool in tools {
        if !matches!(tool.state, ToolState::Completed(_)) || step_kind(&tool.name) != Some(StepKind::Edit)
        {
            continue;
        }
        for change in compute_tool_changes(tool) {
            let order = files.len();
            match files.get_mut(&change.path) {
                None => {
                    files.insert(change.path.clone(), Entry { change, order });
                }
                Some(existing) => {
                    existing.change.additions += change.additions;
                    existing.change.deletions += change.deletions;
                    // A file the turn created stays "added" through later edits; a deletion is final.
                    if change.status == FileChangeStatus::Deleted {
                        existing.change.status = FileChangeStatus::Deleted;
                    }
                    if change.status == FileChangeStatus::Added
                        && existing.change.status == FileChangeStatus::Deleted
                    {
                        existing.change.status = FileChangeStatus::Modified;
                    }
                }
            }
        }
    }

    let mut entries: Vec<Entry> = files.into_values().collect();
    entries.sort_by(|a, b| {
        let size_b = b.change.additions + b.change.deletions;
        let size_a = a.change.additions + a.change.deletions;
        size_b.cmp(&size_a).then_with(|| a.order.cmp(&b.order))
    });
    entries.into_iter().map(|e| e.change).collect()
}

/// Whether any completed tool in these messages edited a file, without computing diffs.
pub fn turn_edited(messages: &[Assistant]) -> bool {
    messages.iter().any(|message| {
        message.content.iter().any(|content| {
            matches!(
                content,
                AssistantContent::Tool(tool)
                    if matches!(tool.state, ToolState::Completed(_))
                        && step_kind(&tool.name) == Some(StepKind::Edit)
            )
        })
    })
}

pub fn turn_tools(messages: &[Assistant]) -> Vec<AssistantTool> {
    messages
        .iter()
        .flat_map(|message| {
            message.content.iter().filter_map(|content| match content {
                AssistantContent::Tool(tool) => Some((**tool).clone()),
                _ => None,
            })
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveActivity {
    pub kind: LiveActivityKind,
    pub since: i64,
}

fn completed_at(tool: &AssistantTool) -> i64 {
    tool.time
        .completed
        .or(tool.time.ran)
        .unwrap_or(tool.time.created)
        .0
}

/// What the agent is doing right now and since when, for the live status line.
pub fn live_activity(messages: &[Assistant], fallback: i64) -> LiveActivity {
    let running = messages
        .iter()
        .flat_map(|m| m.content.iter())
        .rev()
        .find_map(|content| match content {
            AssistantContent::Tool(tool)
                if matches!(tool.state, ToolState::Running(_) | ToolState::Streaming(_)) =>
            {
                Some(tool)
            }
            _ => None,
        });
    if let Some(tool) = running {
        return LiveActivity {
            kind: step_kind(&tool.name)
                .map(LiveActivityKind::from)
                .unwrap_or(LiveActivityKind::Other),
            since: tool.time.ran.unwrap_or(tool.time.created).0,
        };
    }

    if let Some(last) = messages.last()
        && last.time.completed.is_none()
        && let Some(content) = last.content.last()
    {
        match content {
            AssistantContent::Reasoning(r)
                if r.time.is_none_or(|t| t.completed.is_none()) =>
            {
                return LiveActivity {
                    kind: LiveActivityKind::Thinking,
                    since: r.time.map(|t| t.created.0).unwrap_or(last.time.created.0),
                };
            }
            AssistantContent::Text(t) if !t.text.trim().is_empty() => {
                return LiveActivity {
                    kind: LiveActivityKind::Writing,
                    since: last.time.created.0,
                };
            }
            _ => {}
        }
    }

    let mut ended = fallback;
    for message in messages {
        ended = ended.max(message.time.completed.unwrap_or(message.time.created).0);
        for content in &message.content {
            if let AssistantContent::Tool(tool) = content {
                ended = ended.max(completed_at(tool));
            }
        }
    }
    LiveActivity {
        kind: LiveActivityKind::Working,
        since: ended,
    }
}

pub struct TurnRowInput<'a> {
    pub open: &'a dyn Fn(&str) -> bool,
    pub answer: &'a dyn Fn(&TimelineRow) -> bool,
    pub working: &'a dyn Fn(&str) -> bool,
    pub edited: &'a dyn Fn(&str) -> bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectedTurnRows {
    pub rows: Vec<TimelineRow>,
    pub steps: Vec<String>,
}

fn step_indexes(
    run: &[TimelineRow],
    user: usize,
    answer: &dyn Fn(&TimelineRow) -> bool,
) -> HashSet<usize> {
    let candidates: Vec<usize> = run
        .iter()
        .enumerate()
        .filter_map(|(index, row)| {
            if index > user
                && !matches!(
                    row,
                    TimelineRow::Error { .. }
                        | TimelineRow::Retry { .. }
                        | TimelineRow::TurnDivider { .. }
                )
            {
                Some(index)
            } else {
                None
            }
        })
        .collect();

    let is_reply = |row_idx: usize| -> bool {
        let row = &run[row_idx];
        matches!(row, TimelineRow::AssistantPart { .. }) && answer(row)
    };

    let last = candidates.iter().rposition(|&idx| is_reply(idx));
    let first = match last {
        None => 0,
        Some(last_pos) => candidates[..=last_pos]
            .iter()
            .rposition(|&idx| !is_reply(idx))
            .map(|p| p + 1)
            .unwrap_or(0),
    };

    candidates
        .into_iter()
        .enumerate()
        .filter(|(position, _)| last.is_none_or(|last_pos| *position < first || *position > last_pos))
        .map(|(_, row_idx)| row_idx)
        .collect()
}

/// Adds each turn's summary and changes rows, and drops the steps of closed turns.
pub fn project_turn_rows(rows: &[TimelineRow], input: &TurnRowInput<'_>) -> ProjectedTurnRows {
    let mut runs: Vec<Vec<TimelineRow>> = Vec::new();
    for row in rows {
        match runs.last_mut() {
            Some(prev) if prev[0].user_message_id() == row.user_message_id() => {
                prev.push(row.clone());
            }
            _ => runs.push(vec![row.clone()]),
        }
    }

    let mut steps_seen: HashSet<String> = HashSet::new();
    let mut steps: Vec<String> = Vec::new();
    let mut projected: Vec<TimelineRow> = Vec::new();

    for run in runs {
        let id = run[0].user_message_id().to_owned();
        let Some(user) = run
            .iter()
            .position(|row| matches!(row, TimelineRow::UserMessage { .. }))
        else {
            projected.extend(run);
            continue;
        };

        let indexes = step_indexes(&run, user, input.answer);
        let changes = if !(input.working)(&id) && (input.edited)(&id) {
            Some(TimelineRow::TurnChanges {
                user_message_id: id.clone(),
            })
        } else {
            None
        };

        if indexes.is_empty() {
            projected.extend(run);
            if let Some(c) = changes {
                projected.push(c);
            }
            continue;
        }

        let open = (input.open)(&id);
        if open {
            for (idx, row) in run.iter().enumerate() {
                if indexes.contains(&idx) {
                    let k = timeline_row::key(row);
                    if steps_seen.insert(k.clone()) {
                        steps.push(k);
                    }
                }
            }
        }

        projected.extend(run[..=user].iter().cloned());
        projected.push(TimelineRow::TurnSummary {
            user_message_id: id,
        });
        for (offset, row) in run[user + 1..].iter().enumerate() {
            let row_idx = offset + user + 1;
            if open || !indexes.contains(&row_idx) {
                projected.push(row.clone());
            }
        }
        if let Some(c) = changes {
            projected.push(c);
        }
    }

    ProjectedTurnRows {
        rows: projected,
        steps,
    }
}

/// The paths a tool names: its recorded file metadata, else its `path` or `filePath` input.
pub fn tool_paths(tool: &AssistantTool) -> Vec<String> {
    let metadata = current_tool_metadata(tool);
    if let Some(files) = metadata.get("files").and_then(Value::as_array) {
        let from_meta: Vec<String> = files
            .iter()
            .filter_map(|file| {
                file.as_object()
                    .and_then(|o| o.get("file"))
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .collect();
        if !from_meta.is_empty() {
            return from_meta;
        }
    }
    let input = current_tool_input(tool);
    let path = input
        .get("path")
        .and_then(Value::as_str)
        .or_else(|| input.get("filePath").and_then(Value::as_str));
    match path {
        Some(p) if !p.is_empty() => vec![p.to_owned()],
        _ => vec![],
    }
}

fn split_lines_preserving_newline(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return vec![];
    }
    text.split_inclusive('\n').collect()
}

/// Computes minimal line additions and deletions matching `diff.diffLines`.
fn diff_line_counts(old_str: &str, new_str: &str) -> (usize, usize) {
    let old_lines = split_lines_preserving_newline(old_str);
    let new_lines = split_lines_preserving_newline(new_str);
    let n = old_lines.len();
    let m = new_lines.len();
    if n == 0 {
        return (m, 0);
    }
    if m == 0 {
        return (0, n);
    }
    let mut prev = vec![0usize; m + 1];
    let mut curr = vec![0usize; m + 1];
    for old_line in old_lines {
        for (j, new_line) in new_lines.iter().enumerate() {
            curr[j + 1] = if old_line == *new_line {
                prev[j] + 1
            } else {
                prev[j + 1].max(curr[j])
            };
        }
        std::mem::swap(&mut prev, &mut curr);
        curr.fill(0);
    }
    let lcs = prev[m];
    (m - lcs, n - lcs)
}

fn compute_tool_changes(tool: &AssistantTool) -> Vec<FileChange> {
    let metadata = current_tool_metadata(tool);
    if let Some(files) = metadata.get("files").and_then(Value::as_array)
        && !files.is_empty()
    {
        return files
            .iter()
            .filter_map(|file| {
                let obj = file.as_object()?;
                let path = obj.get("file")?.as_str()?.to_owned();
                let additions = obj.get("additions").and_then(Value::as_u64).unwrap_or(0) as usize;
                let deletions = obj.get("deletions").and_then(Value::as_u64).unwrap_or(0) as usize;
                let status_str = obj.get("status").and_then(Value::as_str);
                let status = match status_str {
                    Some("added") => FileChangeStatus::Added,
                    Some("deleted") => FileChangeStatus::Deleted,
                    _ => FileChangeStatus::Modified,
                };
                if additions == 0
                    && deletions == 0
                    && !matches!(status, FileChangeStatus::Added | FileChangeStatus::Deleted)
                {
                    return None;
                }
                Some(FileChange {
                    path,
                    additions,
                    deletions,
                    status,
                })
            })
            .collect();
    }

    let input = current_tool_input(tool);
    let path = input
        .get("path")
        .and_then(Value::as_str)
        .or_else(|| input.get("filePath").and_then(Value::as_str));
    let Some(path) = path.filter(|p| !p.is_empty()) else {
        return vec![];
    };

    if let (Some(old_s), Some(new_s)) = (
        input.get("oldString").and_then(Value::as_str),
        input.get("newString").and_then(Value::as_str),
    ) {
        let (additions, deletions) = diff_line_counts(old_s, new_s);
        if additions == 0 && deletions == 0 {
            return vec![];
        }
        return vec![FileChange {
            path: path.to_owned(),
            additions,
            deletions,
            status: FileChangeStatus::Modified,
        }];
    }

    if tool.name != "write" {
        return vec![];
    }
    let Some(content) = input
        .get("content")
        .and_then(Value::as_str)
        .filter(|c| !c.is_empty())
    else {
        return vec![];
    };
    let line_count = content.split('\n').count() - usize::from(content.ends_with('\n'));
    vec![FileChange {
        path: path.to_owned(),
        additions: line_count,
        deletions: 0,
        status: FileChangeStatus::Modified,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::agent;
    use crate::schema::model;
    use crate::schema::provider;
    use crate::schema::schema::DateTimeUtcFromMillis;
    use crate::schema::session_error;
    use crate::schema::session_message::{
        self, AssistantReasoning, AssistantText, AssistantTime, AssistantToolTime, SpanTime,
        ToolStateCompleted, ToolStateError, ToolStateRunning,
    };
    use crate::schema::tool::{Content, TextContent};
    use crate::session_ui::timeline::timeline_row::{PartGroup, PartRef};
    use serde_json::{Map, json};

    fn map(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap_or_default()
    }

    fn completed(name: &str, input: Value, metadata: Option<Value>, id: &str) -> AssistantTool {
        AssistantTool {
            id: id.to_owned(),
            name: name.to_owned(),
            executed: None,
            provider_state: None,
            provider_result_state: None,
            state: ToolState::Completed(ToolStateCompleted {
                input: map(input),
                content: vec![Content::Text(TextContent {
                    text: String::new(),
                })],
                metadata: metadata.map(map),
            }),
            time: AssistantToolTime {
                created: DateTimeUtcFromMillis(0),
                ran: Some(DateTimeUtcFromMillis(0)),
                completed: Some(DateTimeUtcFromMillis(10)),
            },
        }
    }

    fn failed(name: &str, input: Value, id: &str) -> AssistantTool {
        AssistantTool {
            id: id.to_owned(),
            name: name.to_owned(),
            executed: None,
            provider_state: None,
            provider_result_state: None,
            state: ToolState::Error(ToolStateError {
                input: map(input),
                error: session_error::Error {
                    r#type: "unknown".to_owned(),
                    message: "boom".to_owned(),
                    status: None,
                    response: None,
                    provider: None,
                    model: None,
                    url: None,
                },
                content: None,
                metadata: None,
            }),
            time: AssistantToolTime {
                created: DateTimeUtcFromMillis(0),
                ran: None,
                completed: Some(DateTimeUtcFromMillis(10)),
            },
        }
    }

    fn running(name: &str, ran: i64) -> AssistantTool {
        AssistantTool {
            id: format!("{name}-running"),
            name: name.to_owned(),
            executed: None,
            provider_state: None,
            provider_result_state: None,
            state: ToolState::Running(ToolStateRunning {
                input: Map::new(),
                metadata: Map::new(),
            }),
            time: AssistantToolTime {
                created: DateTimeUtcFromMillis(ran - 5),
                ran: Some(DateTimeUtcFromMillis(ran)),
                completed: None,
            },
        }
    }

    fn assistant(content: Vec<AssistantContent>, created: i64, completed: Option<i64>) -> Assistant {
        Assistant {
            id: session_message::ID::make("assistant"),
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

    #[test]
    fn counts_calls_per_kind_in_summary_order_files_for_edits_and_reads_and_failures() {
        let counts = count_steps(
            &[
                completed("read", json!({ "path": "a.ts" }), None, "1"),
                completed("shell", json!({}), Some(json!({ "exit": 0 })), "2"),
                completed("shell", json!({}), Some(json!({ "exit": 1 })), "3"),
                completed("edit", json!({ "path": "a.ts" }), None, "4"),
                completed("edit", json!({ "path": "a.ts" }), None, "5"),
                failed("write", json!({ "path": "b.ts" }), "6"),
                completed("read", json!({ "path": "a.ts" }), None, "7"),
                completed("read", json!({ "filePath": "c.ts" }), None, "8"),
                completed("grep", json!({}), None, "9"),
                completed("subagent", json!({}), None, "10"),
                completed("subagent", json!({}), None, "11"),
                completed("todowrite", json!({}), None, "12"),
                completed("mcp_custom", json!({}), None, "13"),
            ],
            0,
        );
        assert_eq!(
            counts,
            vec![
                StepCount { kind: StepKind::Command, count: 2, failed: 1 },
                StepCount { kind: StepKind::Edit, count: 2, failed: 1 },
                StepCount { kind: StepKind::Read, count: 2, failed: 0 },
                StepCount { kind: StepKind::Search, count: 1, failed: 0 },
                StepCount { kind: StepKind::Agent, count: 2, failed: 0 },
                StepCount { kind: StepKind::Other, count: 1, failed: 0 },
            ]
        );
    }

    #[test]
    fn adds_shell_runs_not_tool_calls_and_reads_patch_files_from_metadata() {
        let counts = count_steps(
            &[completed(
                "patch",
                json!({}),
                Some(json!({ "files": [{ "file": "x.ts" }, { "file": "y.ts" }] })),
                "1",
            )],
            2,
        );
        assert_eq!(
            counts,
            vec![
                StepCount { kind: StepKind::Command, count: 2, failed: 0 },
                StepCount { kind: StepKind::Edit, count: 2, failed: 0 },
            ]
        );
    }

    #[test]
    fn step_summary_picks_failure_phrase_only_for_kinds_with_failures_and_capitalizes() {
        struct MockI18n;
        impl StepSummaryI18n for MockI18n {
            fn plural(&self, key: &str, count: usize, failed: usize) -> String {
                if failed > 0 {
                    format!("{key}:{count}/{failed}")
                } else {
                    format!("{key}:{count}")
                }
            }
            fn list(&self, items: &[String]) -> String {
                items.join(", ")
            }
        }
        assert_eq!(
            step_summary(
                &[
                    StepCount { kind: StepKind::Command, count: 3, failed: 1 },
                    StepCount { kind: StepKind::Edit, count: 4, failed: 0 },
                ],
                &MockI18n
            ),
            "Ui.sessionTurn.steps.commandFailed:3/1, ui.sessionTurn.steps.edit:4"
        );
    }

    #[test]
    fn edited_files_sums_changes_and_orders_by_size_preserving_tie_order() {
        let files = edited_files(&[
            completed(
                "patch",
                json!({}),
                Some(json!({
                    "files": [
                        { "file": "small.ts", "additions": 1, "deletions": 0, "status": "modified" },
                        { "file": "big.ts", "additions": 10, "deletions": 2, "status": "added" }
                    ]
                })),
                "1",
            ),
            completed(
                "edit",
                json!({ "path": "small.ts", "oldString": "a\nb\n", "newString": "a\nc\nd\n" }),
                None,
                "2",
            ),
            completed("write", json!({ "path": "tie.ts", "content": "one\n" }), None, "3"),
            failed("edit", json!({ "path": "ignored.ts", "oldString": "a", "newString": "b" }), "4"),
        ]);
        assert_eq!(
            files,
            vec![
                FileChange { path: "big.ts".to_owned(), additions: 10, deletions: 2, status: FileChangeStatus::Added },
                FileChange { path: "small.ts".to_owned(), additions: 3, deletions: 1, status: FileChangeStatus::Modified },
                FileChange { path: "tie.ts".to_owned(), additions: 1, deletions: 0, status: FileChangeStatus::Modified },
            ]
        );
    }

    #[test]
    fn deletion_is_final_and_turn_edited_only_needs_completed_edit() {
        let files = edited_files(&[
            completed("edit", json!({ "path": "gone.ts", "oldString": "a", "newString": "b" }), None, "1"),
            completed(
                "patch",
                json!({}),
                Some(json!({ "files": [{ "file": "gone.ts", "additions": 0, "deletions": 4, "status": "deleted" }] })),
                "2",
            ),
        ]);
        assert_eq!(files[0].status, FileChangeStatus::Deleted);

        assert!(!turn_edited(&[assistant(
            vec![
                AssistantContent::Tool(Box::new(failed("edit", json!({}), "1"))),
                AssistantContent::Tool(Box::new(completed("read", json!({}), None, "2"))),
            ],
            0,
            None
        )]));
        assert!(turn_edited(&[assistant(
            vec![AssistantContent::Tool(Box::new(completed(
                "write",
                json!({ "path": "a" }),
                None,
                "3"
            )))],
            0,
            None
        )]));
    }

    #[test]
    fn live_activity_reports_running_tool_thoughts_writing_and_fallback() {
        assert_eq!(
            live_activity(
                &[assistant(
                    vec![
                        AssistantContent::Tool(Box::new(completed("read", json!({}), None, "1"))),
                        AssistantContent::Tool(Box::new(running("shell", 500))),
                    ],
                    0,
                    None
                )],
                0
            ),
            LiveActivity {
                kind: LiveActivityKind::Command,
                since: 500
            }
        );
        assert_eq!(
            live_activity(
                &[assistant(
                    vec![AssistantContent::Reasoning(AssistantReasoning {
                        text: "hm".to_owned(),
                        state: None,
                        time: Some(SpanTime {
                            created: DateTimeUtcFromMillis(40),
                            completed: None,
                        }),
                    })],
                    30,
                    None
                )],
                0
            ),
            LiveActivity {
                kind: LiveActivityKind::Thinking,
                since: 40
            }
        );
        assert_eq!(
            live_activity(
                &[assistant(
                    vec![AssistantContent::Text(AssistantText {
                        text: "Hello".to_owned(),
                        state: None,
                    })],
                    30,
                    None
                )],
                0
            ),
            LiveActivity {
                kind: LiveActivityKind::Writing,
                since: 30
            }
        );
        assert_eq!(
            live_activity(
                &[assistant(
                    vec![AssistantContent::Tool(Box::new(completed(
                        "read",
                        json!({}),
                        None,
                        "1"
                    )))],
                    5,
                    Some(80)
                )],
                0
            ),
            LiveActivity {
                kind: LiveActivityKind::Working,
                since: 80
            }
        );
        assert_eq!(
            live_activity(&[], 12),
            LiveActivity {
                kind: LiveActivityKind::Working,
                since: 12
            }
        );
    }

    #[test]
    fn project_turn_rows_folds_closed_turns_keeps_open_turns_and_handles_edge_cases() {
        let part_row = |key: &str, is_part: bool, user_id: &str| TimelineRow::AssistantPart {
            user_message_id: user_id.to_owned(),
            group: if is_part {
                PartGroup::Part {
                    key: key.to_owned(),
                    r#ref: PartRef {
                        message_id: "a".to_owned(),
                        part_id: key.to_owned(),
                    },
                }
            } else {
                PartGroup::Context {
                    key: key.to_owned(),
                    refs: vec![PartRef {
                        message_id: "a".to_owned(),
                        part_id: key.to_owned(),
                    }],
                }
            },
            previous_assistant_part: false,
            spacing: None,
        };
        let text = HashSet::from(["intro", "reply", "reply-2", "only"]);
        let is_answer = |row: &TimelineRow| match row {
            TimelineRow::AssistantPart {
                group: PartGroup::Part { key, .. },
                ..
            } => text.contains(key.as_str()),
            _ => false,
        };
        let keys = |rows: &[TimelineRow]| -> Vec<String> {
            rows.iter().map(timeline_row::key).collect()
        };

        let turn = vec![
            TimelineRow::UserMessage {
                user_message_id: "u1".to_owned(),
            },
            part_row("intro", true, "u1"),
            part_row("tools", false, "u1"),
            part_row("reply", true, "u1"),
            part_row("reply-2", true, "u1"),
            part_row("updates", false, "u1"),
            TimelineRow::Error {
                user_message_id: "u1".to_owned(),
                text: "failed".to_owned(),
            },
        ];

        let closed = project_turn_rows(
            &turn,
            &TurnRowInput {
                open: &|_| false,
                answer: &is_answer,
                working: &|_| false,
                edited: &|_| true,
            },
        );
        assert_eq!(
            keys(&closed.rows),
            vec![
                "user-message:u1",
                "turn-summary:u1",
                "assistant-part:part:reply",
                "assistant-part:part:reply-2",
                "error:u1",
                "turn-changes:u1",
            ]
        );
        assert!(closed.steps.is_empty());

        let open = project_turn_rows(
            &turn,
            &TurnRowInput {
                open: &|_| true,
                answer: &is_answer,
                working: &|_| false,
                edited: &|_| false,
            },
        );
        assert_eq!(
            keys(&open.rows),
            vec![
                "user-message:u1",
                "turn-summary:u1",
                "assistant-part:part:intro",
                "assistant-part:context:tools",
                "assistant-part:part:reply",
                "assistant-part:part:reply-2",
                "assistant-part:context:updates",
                "error:u1",
            ]
        );
        assert_eq!(
            open.steps,
            vec![
                "assistant-part:part:intro",
                "assistant-part:context:tools",
                "assistant-part:context:updates",
            ]
        );

        let running_turn = project_turn_rows(
            &turn,
            &TurnRowInput {
                open: &|_| true,
                answer: &is_answer,
                working: &|_| true,
                edited: &|_| true,
            },
        );
        assert!(!keys(&running_turn.rows).contains(&"turn-changes:u1".to_owned()));

        let plain = vec![
            TimelineRow::UserMessage {
                user_message_id: "u2".to_owned(),
            },
            part_row("only", true, "u2"),
        ];
        let plain_res = project_turn_rows(
            &plain,
            &TurnRowInput {
                open: &|_| false,
                answer: &is_answer,
                working: &|_| false,
                edited: &|_| true,
            },
        );
        assert_eq!(
            keys(&plain_res.rows),
            vec![
                "user-message:u2",
                "assistant-part:part:only",
                "turn-changes:u2",
            ]
        );

        let leading = vec![part_row("tools", false, "u0"), part_row("reply", true, "u0")];
        let leading_res = project_turn_rows(
            &leading,
            &TurnRowInput {
                open: &|_| false,
                answer: &is_answer,
                working: &|_| false,
                edited: &|_| false,
            },
        );
        assert_eq!(leading_res.rows, leading);
    }
}
