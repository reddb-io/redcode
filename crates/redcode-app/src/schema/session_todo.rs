//! 1:1 port of `packages/schema/src/session-todo.ts`.

use crate::schema::event::{Definition, ephemeral, inventory};
use crate::schema::schema::{AbsolutePath, NonNegativeInt, PositiveInt};
use crate::schema::session_id::SessionID;
use crate::schema::subagent_review;
use crate::schema::task_context;
use crate::schema::worktree;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use serde_json::json;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Pending,
    InProgress,
    Blocked,
    Completed,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    High,
    Medium,
    Low,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Build,
    Design,
    Plan,
}

pub fn phase(agent: &str) -> Phase {
    match agent {
        "design" => Phase::Design,
        "plan" => Phase::Plan,
        _ => Phase::Build,
    }
}

pub trait HasPhase {
    fn task_phase(&self) -> Option<Phase>;
}

impl HasPhase for Info {
    fn task_phase(&self) -> Option<Phase> {
        self.phase
    }
}

pub fn for_agent<'a, T: HasPhase>(tasks: &'a [T], agent: &str) -> Vec<&'a T> {
    let target = phase(agent);
    tasks
        .iter()
        .filter(|task| {
            let p = task.task_phase().unwrap_or(Phase::Build);
            p == target || (agent == "plan" && task.task_phase() == Some(Phase::Design))
        })
        .collect()
}

/// The most graphemes a task label keeps before it is cut with an ellipsis.
pub const TITLE_LIMIT: usize = 80;

fn collapse_whitespace(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_ws = false;
    for ch in input.chars() {
        if ch.is_whitespace() {
            if !in_ws {
                out.push(' ');
                in_ws = true;
            }
        } else {
            out.push(ch);
            in_ws = false;
        }
    }
    out.trim().to_string()
}

/// Matches JS `/^.+?(?:[.!?](?= )|[。！？])/u`.
fn first_sentence(line: &str) -> Option<&str> {
    for (idx, ch) in line.char_indices() {
        if idx == 0 {
            continue;
        }
        let end = idx + ch.len_utf8();
        match ch {
            '.' | '!' | '?' => {
                if line[end..].starts_with(' ') {
                    return Some(&line[..end]);
                }
            }
            '。' | '！' | '？' => return Some(&line[..end]),
            _ => {}
        }
    }
    None
}

/// The short label a task list shows: the model's title, or, for a task without one, the first line of
/// its content, cut at the first sentence end when the line is too long. Deterministic and cut on
/// grapheme boundaries, so accents, CJK and emoji stay whole.
pub fn label(title: Option<&str>, content: &str) -> String {
    let primary = title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(content);
    let first_line = primary
        .split('\n')
        .map(|s| s.strip_suffix('\r').unwrap_or(s))
        .find(|entry| !entry.trim().is_empty())
        .unwrap_or("");
    let line = collapse_whitespace(first_line);
    let parts: Vec<&str> = line.graphemes(true).collect();
    if parts.len() <= TITLE_LIMIT {
        return line;
    }
    if let Some(sentence) = first_sentence(&line)
        && sentence.graphemes(true).count() <= TITLE_LIMIT
    {
        return sentence.to_string();
    }
    let prefix: String = parts[..TITLE_LIMIT - 1].concat();
    format!("{}…", prefix.trim_end())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceType {
    Request,
    Plan,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Source {
    #[serde(rename = "type")]
    pub kind: SourceType,
    pub id: String,
    pub quote: String,
    pub created: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paraphrase: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceInput {
    #[serde(rename = "callID", skip_serializing_if = "Option::is_none")]
    pub call_id: Option<String>,
    #[serde(rename = "messageID", skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub explanation: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Evidence {
    #[serde(rename = "callID")]
    pub call_id: String,
    #[serde(rename = "messageID")]
    pub message_id: String,
    pub explanation: String,
    pub tool: String,
    pub hash: String,
    pub observed: f64,
}

fn deserialize_non_empty<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let s = String::deserialize(deserializer)?;
    if s.is_empty() {
        Err(de::Error::custom("expected non-empty string"))
    } else {
        Ok(s)
    }
}

fn deserialize_optional_non_empty<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    let value = Option::<String>::deserialize(deserializer)?;
    if let Some(ref s) = value
        && s.is_empty()
    {
        return Err(de::Error::custom("expected non-empty string"));
    }
    Ok(value)
}

fn deserialize_optional_non_empty_vec<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Vec<String>>, D::Error> {
    let value = Option::<Vec<String>>::deserialize(deserializer)?;
    if let Some(ref list) = value
        && list.iter().any(String::is_empty)
    {
        return Err(de::Error::custom("entries must be non-empty"));
    }
    Ok(value)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanTask {
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub content: String,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub criterion: String,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub quote: String,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_non_empty_vec",
        skip_serializing_if = "Option::is_none"
    )]
    pub dependencies: Option<Vec<String>>,
    #[serde(
        rename = "parentID",
        default,
        deserialize_with = "deserialize_optional_non_empty",
        skip_serializing_if = "Option::is_none"
    )]
    pub parent_id: Option<String>,
}

fn deserialize_request_ids<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<String>, D::Error> {
    let list = Vec::<String>::deserialize(deserializer)?;
    if !(1..=32).contains(&list.len()) {
        return Err(de::Error::custom("requestIDs must have 1..=32 entries"));
    }
    for item in &list {
        let len = item.encode_utf16().count();
        if !(1..=200).contains(&len) {
            return Err(de::Error::custom("requestID length must be 1..=200"));
        }
    }
    Ok(list)
}

/// A parent-selected foreground check over a set of external delegation receipts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalInputs {
    #[serde(rename = "requestIDs", deserialize_with = "deserialize_request_ids")]
    pub request_ids: Vec<String>,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub command: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalReportStatus {
    Pending,
    Completed,
    Failed,
    Interrupted,
    Empty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalDriver {
    Codex,
    Claude,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalReport {
    #[serde(rename = "requestID")]
    pub request_id: String,
    pub status: ExternalReportStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cancelled_at: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub driver: Option<ExternalDriver>,
    #[serde(rename = "childID", skip_serializing_if = "Option::is_none")]
    pub child_id: Option<String>,
    #[serde(rename = "messageID", skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeChangeInput {
    #[serde(rename = "messageID", skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Input {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_inputs: Option<ExternalInputs>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<PositiveInt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(
        rename = "parentID",
        default,
        deserialize_with = "deserialize_optional_non_empty",
        skip_serializing_if = "Option::is_none"
    )]
    pub parent_id: Option<String>,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_non_empty_vec",
        skip_serializing_if = "Option::is_none"
    )]
    pub dependencies: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requirement: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub criterion: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<EvidenceInput>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope_change: Option<ScopeChangeInput>,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_non_empty",
        skip_serializing_if = "Option::is_none"
    )]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawModelInput {
    #[serde(default)]
    external_inputs: Option<ExternalInputs>,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    revision: Option<PositiveInt>,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(rename = "parentID", default, deserialize_with = "deserialize_optional_non_empty")]
    parent_id: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_non_empty_vec")]
    dependencies: Option<Vec<String>>,
    #[serde(default)]
    plan_key: Option<String>,
    #[serde(default)]
    requirement: Option<String>,
    #[serde(default)]
    criterion: Option<String>,
    #[serde(default)]
    evidence: Option<EvidenceInput>,
    #[serde(default)]
    scope_change: Option<ScopeChangeInput>,
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    task: Option<String>,
    #[serde(default)]
    status: Option<Status>,
    #[serde(default)]
    priority: Option<Priority>,
}

/// Decodes model-authored todo inputs, folding `text`, `title`, and `task` into `content`
/// identically to `SessionTodo.ModelInput`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct ModelInput(pub Input);

impl<'de> Deserialize<'de> for ModelInput {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = RawModelInput::deserialize(deserializer)?;
        let content_non_blank = raw
            .content
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());
        let text_non_blank = raw.text.as_deref().is_some_and(|s| !s.trim().is_empty());
        let title_non_blank = raw.title.as_deref().is_some_and(|s| !s.trim().is_empty());

        let found_content = [
            raw.content.as_ref(),
            raw.text.as_ref(),
            raw.title.as_ref(),
            raw.task.as_ref(),
        ]
        .into_iter()
        .flatten()
        .find(|v| !v.trim().is_empty())
        .cloned();
        let folded_content = found_content.or(raw.content);

        if let Some(ref c) = folded_content
            && c.is_empty()
        {
            return Err(de::Error::custom("content must be non-empty"));
        }

        let kept_title = if folded_content.is_some()
            && title_non_blank
            && (content_non_blank || text_non_blank)
        {
            raw.title
        } else {
            None
        };

        Ok(Self(Input {
            external_inputs: raw.external_inputs,
            id: raw.id,
            revision: raw.revision,
            reason: raw.reason,
            title: kept_title,
            parent_id: raw.parent_id,
            dependencies: raw.dependencies,
            plan_key: raw.plan_key,
            requirement: raw.requirement,
            criterion: raw.criterion,
            evidence: raw.evidence,
            scope_change: raw.scope_change,
            content: folded_content,
            status: raw.status,
            priority: raw.priority,
        }))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationSource {
    #[serde(rename = "taskID")]
    pub task_id: String,
    pub task_revision: PositiveInt,
    pub fingerprint: String,
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    #[serde(rename = "promptID")]
    pub prompt_id: String,
    pub session_directory: AbsolutePath,
    pub directory: AbsolutePath,
    pub head: worktree::CommitID,
}

fn deserialize_integration_sources<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<IntegrationSource>, D::Error> {
    let items = Vec::<IntegrationSource>::deserialize(deserializer)?;
    if (1..=32).contains(&items.len()) {
        Ok(items)
    } else {
        Err(de::Error::custom(format!(
            "integration sources must have 1..=32 entries, got {}",
            items.len()
        )))
    }
}

/// Host-observed provenance. A candidate binding is never a validation or acceptance receipt.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Integration {
    pub fingerprint: String,
    pub prepared_at: f64,
    pub target: AbsolutePath,
    pub target_head: worktree::CommitID,
    pub head: worktree::CommitID,
    pub tree: worktree::CommitID,
    #[serde(deserialize_with = "deserialize_integration_sources")]
    pub sources: Vec<IntegrationSource>,
}

/// Observed by the executor around a foreground check of an unchanged, clean candidate checkout.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IntegrationVerification {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    #[serde(rename = "taskID")]
    pub task_id: String,
    pub fingerprint: String,
    pub head: worktree::CommitID,
    pub tree: worktree::CommitID,
    pub directory: AbsolutePath,
    pub command: String,
    pub started: f64,
    pub completed: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntegrationApplicationState {
    Pending,
    Applied,
}

fn deserialize_application_request_id<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<String, D::Error> {
    let s = String::deserialize(deserializer)?;
    let len = s.encode_utf16().count();
    if (1..=128).contains(&len) {
        Ok(s)
    } else {
        Err(de::Error::custom("requestID length must be 1..=128"))
    }
}

/// Physical application is recorded separately from the accepted candidate proof.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationApplication {
    #[serde(
        rename = "requestID",
        deserialize_with = "deserialize_application_request_id"
    )]
    pub request_id: String,
    pub task_revision: PositiveInt,
    pub fingerprint: String,
    pub target: AbsolutePath,
    pub target_head: worktree::CommitID,
    pub head: worktree::CommitID,
    pub tree: worktree::CommitID,
    pub started: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed: Option<f64>,
    pub state: IntegrationApplicationState,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyIntegrationInput {
    #[serde(
        rename = "requestID",
        deserialize_with = "deserialize_application_request_id"
    )]
    pub request_id: String,
    pub revision: PositiveInt,
    pub candidate_head: worktree::CommitID,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepareIntegrationInput {
    pub revision: PositiveInt,
    pub target: AbsolutePath,
    pub target_head: worktree::CommitID,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskInputRef {
    pub id: String,
    pub hash: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScopeChange {
    #[serde(rename = "messageID")]
    pub message_id: String,
    pub quote: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paraphrase: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_inputs: Option<ExternalInputs>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<PositiveInt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase: Option<Phase>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legacy_status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub criterion: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<Evidence>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependencies: Option<Vec<String>>,
    #[serde(rename = "parentID", skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inputs: Option<Vec<TaskInputRef>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub integration: Option<Integration>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub integration_application: Option<IntegrationApplication>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope_change: Option<ScopeChange>,
    pub content: String,
    pub status: String,
    pub priority: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed_at: Option<f64>,
}

/// Derived scheduling observations, not a new task queue or an acceptance receipt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphNode {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<PositiveInt>,
    pub dependencies: Vec<String>,
    pub waiting_for: Vec<String>,
    pub ready: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssignmentState {
    Running,
    Settled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssignmentOutcome {
    Succeeded,
    Failed,
    Interrupted,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assignment {
    #[serde(rename = "taskID")]
    pub task_id: String,
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub directory: AbsolutePath,
    pub revision: PositiveInt,
    pub current: bool,
    pub state: AssignmentState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<AssignmentOutcome>,
    pub review: subagent_review::Decision,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<task_context::Info>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Graph {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub tasks: Vec<Info>,
    pub nodes: Vec<GraphNode>,
    pub assignments: Vec<Assignment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<task_context::Info>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IntegrationPreparation {
    pub task: Info,
    pub candidate: worktree::IntegrationCandidate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContributionExecution {
    Running,
    Succeeded,
    Failed,
    Interrupted,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContributionResponse {
    #[serde(rename = "messageID")]
    pub message_id: String,
    pub text: String,
    pub hash: String,
    pub bytes: NonNegativeInt,
    pub truncated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckInvalidation {
    #[serde(rename = "sessionID", skip_serializing_if = "Option::is_none")]
    pub session_id: Option<SessionID>,
    #[serde(rename = "messageID")]
    pub message_id: String,
    #[serde(rename = "callID")]
    pub call_id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContributionCheck {
    #[serde(rename = "callID")]
    pub call_id: String,
    #[serde(rename = "messageID")]
    pub message_id: String,
    pub tool: String,
    pub hash: String,
    pub completed: f64,
    pub successful: bool,
    pub settled: bool,
    pub fresh: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invalidated_by: Option<CheckInvalidation>,
}

/// Observations from one delegated execution; summaries are data, never acceptance evidence.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Contribution {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub task_revision: PositiveInt,
    #[serde(rename = "promptID")]
    pub prompt_id: String,
    pub fingerprint: String,
    pub current: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<task_context::Info>,
    pub execution: ContributionExecution,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review: Option<subagent_review::Result>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completion: Option<subagent_review::Completion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response: Option<ContributionResponse>,
    pub checks: Vec<ContributionCheck>,
    pub omitted_checks: NonNegativeInt,
    pub changed_paths: Vec<String>,
    pub omitted_paths: NonNegativeInt,
    pub unknown_write_scope: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Acceptance {
    Accepted,
    Pending,
    Blocked,
    Cancelled,
    Stale,
    Unverified,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReconciliationInput {
    pub task: Info,
    pub acceptance: Acceptance,
    pub contributions: Vec<Contribution>,
    pub issues: Vec<String>,
}

/// Derived acceptance barrier. Readiness never substitutes for candidate verification or application.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Convergence {
    pub required: Vec<String>,
    pub accepted: Vec<String>,
    pub waiting_for: Vec<String>,
    pub ready: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParentCheck {
    #[serde(rename = "callID")]
    pub call_id: String,
    #[serde(rename = "messageID")]
    pub message_id: String,
    pub passed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisagreementObservation {
    #[serde(rename = "requestID")]
    pub request_id: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Disagreement {
    pub subject: String,
    pub observations: Vec<DisagreementObservation>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictingCheckOutcome {
    #[serde(rename = "taskID")]
    pub task_id: String,
    #[serde(rename = "sessionID")]
    pub session_id: String,
    #[serde(rename = "callID")]
    pub call_id: String,
    pub passed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictingCheck {
    pub outcomes: Vec<ConflictingCheckOutcome>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconciliationIntegration {
    pub binding: Integration,
    pub contract_current: bool,
    pub issues: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconciliationExternal {
    pub reports: Vec<ExternalReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_reports: Option<Vec<ExternalReport>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response_archive: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<ParentCheck>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_failure: Option<ParentCheck>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathOverlap {
    pub path: String,
    #[serde(rename = "taskIDs")]
    pub task_ids: Vec<String>,
}

/// A derived read model for one task and its required inputs, not a persisted approval.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reconciliation {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub task: Info,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub acceptance: Option<Acceptance>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accepted_command: Option<String>,
    pub fingerprint: String,
    pub observed_at: f64,
    pub execution_settled: bool,
    pub acceptance_ready: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub convergence: Option<Convergence>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<task_context::Info>,
    pub inputs: Vec<ReconciliationInput>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own_contributions: Option<Vec<Contribution>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disagreements: Option<Vec<Disagreement>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conflicting_checks: Option<Vec<ConflictingCheck>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub integration: Option<ReconciliationIntegration>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external: Option<ReconciliationExternal>,
    pub overlaps: Vec<PathOverlap>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ErrorTag;

impl Serialize for ErrorTag {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str("SessionTodo.Error")
    }
}

impl<'de> Deserialize<'de> for ErrorTag {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        if s == "SessionTodo.Error" {
            Ok(Self)
        } else {
            Err(de::Error::custom(format!(
                "expected tag SessionTodo.Error, got {s}"
            )))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Error {
    #[serde(rename = "_tag", default)]
    tag: ErrorTag,
    pub message: String,
}

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            tag: ErrorTag,
            message: message.into(),
        }
    }
}

pub struct Event;

impl Event {
    pub fn updated() -> Definition {
        ephemeral(
            "todo.updated",
            None,
            json!({
                "sessionID": "SessionID",
                "todos": "Todo[]"
            }),
        )
    }

    pub fn definitions() -> Vec<Definition> {
        inventory(vec![Self::updated()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integration_provenance_is_host_owned_bounded_and_absent_from_ordinary_task_writes() {
        let integration = json!({
            "fingerprint": "task-contract",
            "preparedAt": 100.0,
            "target": "/repo",
            "targetHead": "a".repeat(40),
            "head": "b".repeat(40),
            "tree": "c".repeat(40),
            "sources": [{
                "taskID": "todo_input",
                "taskRevision": 1,
                "fingerprint": "source-contract",
                "sessionID": "ses_child",
                "promptID": "msg_prompt",
                "sessionDirectory": "/worktree/src",
                "directory": "/worktree",
                "head": "d".repeat(40),
            }]
        });
        let decoded: Integration = serde_json::from_value(integration.clone()).unwrap();
        assert_eq!(serde_json::to_value(&decoded).unwrap(), integration);

        let ordinary_input: Input =
            serde_json::from_value(json!({ "id": "todo_joint", "integration": integration }))
                .unwrap();
        assert!(
            serde_json::to_value(&ordinary_input)
                .unwrap()
                .get("integration")
                .is_none()
        );

        let mut bad_head = integration.clone();
        bad_head["head"] = json!("HEAD");
        assert!(serde_json::from_value::<Integration>(bad_head).is_err());

        let mut empty_sources = integration.clone();
        empty_sources["sources"] = json!([]);
        assert!(serde_json::from_value::<Integration>(empty_sources).is_err());

        let mut too_many = integration.clone();
        too_many["sources"] = serde_json::Value::Array(vec![integration["sources"][0].clone(); 33]);
        assert!(serde_json::from_value::<Integration>(too_many).is_err());

        assert!(
            serde_json::from_value::<PrepareIntegrationInput>(json!({
                "revision": 0,
                "target": "/repo",
                "targetHead": "a".repeat(40),
            }))
            .is_err()
        );

        let task: Info = serde_json::from_value(json!({
            "id": "todo_joint",
            "content": "Integrate",
            "status": "pending",
            "priority": "high"
        }))
        .unwrap();
        assert!(
            serde_json::to_value(&task)
                .unwrap()
                .get("integration")
                .is_none()
        );
    }

    #[test]
    fn label_prefers_title_derives_first_line_cuts_sentences_and_graphemes() {
        assert_eq!(
            label(Some("  Corrigir o login  "), "Texto completo da tarefa"),
            "Corrigir o login"
        );
        assert_eq!(label(Some("Revisar\ncódigo"), "x"), "Revisar");

        assert_eq!(
            label(None, "\n\n   Revisar   o\tcódigo  \nmais detalhes"),
            "Revisar o código"
        );
        assert_eq!(
            label(Some("   "), "Ajustar a validação\nDetalhes"),
            "Ajustar a validação"
        );

        assert_eq!(
            label(
                None,
                &format!("Corrigir a sessão. {}", "Depois validar tudo ".repeat(10))
            ),
            "Corrigir a sessão."
        );
        assert_eq!(
            label(None, &format!("修复登录页面的错误。{}", "测".repeat(100))),
            "修复登录页面的错误。"
        );

        assert_eq!(
            label(None, &format!("Update todo.ts and {}", "x".repeat(100))),
            format!("Update todo.ts and {}…", "x".repeat(60))
        );

        assert_eq!(label(None, &"a".repeat(1500)), format!("{}…", "a".repeat(79)));
        assert_eq!(
            label(None, &"🚀".repeat(100)),
            format!("{}…", "🚀".repeat(79))
        );
        assert_eq!(
            label(None, &"👨‍👩‍👧".repeat(90)),
            format!("{}…", "👨‍👩‍👧".repeat(79))
        );
        // Decomposed accent (e + U+0301) is one grapheme cluster and never split.
        assert_eq!(
            label(None, &"e\u{0301}".repeat(100)),
            format!("{}…", "e\u{0301}".repeat(79))
        );

        let long_content = format!(
            "Revisar a exportação do relatório com acentuação, 日本語 e emoji 🚀 {}",
            "sem pontuação ".repeat(110)
        );
        assert!(long_content.encode_utf16().count() > 1500);
        assert!(label(None, &long_content).graphemes(true).count() <= TITLE_LIMIT);
    }

    #[test]
    fn model_input_keeps_title_with_content_and_folds_title_without_content() {
        let ModelInput(a) = serde_json::from_value(json!({
            "content": "Texto completo",
            "title": "Curto",
            "priority": "high"
        }))
        .unwrap();
        assert_eq!(a.content.as_deref(), Some("Texto completo"));
        assert_eq!(a.title.as_deref(), Some("Curto"));
        assert_eq!(a.priority, Some(Priority::High));

        let ModelInput(b) = serde_json::from_value(json!({
            "text": "Texto completo",
            "title": "Curto"
        }))
        .unwrap();
        assert_eq!(b.content.as_deref(), Some("Texto completo"));
        assert_eq!(b.title.as_deref(), Some("Curto"));

        let ModelInput(c) = serde_json::from_value(json!({
            "title": "Tarefa",
            "priority": "high"
        }))
        .unwrap();
        assert_eq!(c.content.as_deref(), Some("Tarefa"));
        assert_eq!(c.title, None);

        let ModelInput(d) = serde_json::from_value(json!({
            "content": "",
            "title": "Tarefa"
        }))
        .unwrap();
        assert_eq!(d.content.as_deref(), Some("Tarefa"));
        assert_eq!(d.title, None);

        let ModelInput(e) = serde_json::from_value(json!({
            "title": "Tarefa",
            "task": "Outra"
        }))
        .unwrap();
        assert_eq!(e.content.as_deref(), Some("Tarefa"));
        assert_eq!(e.title, None);

        let ModelInput(f) = serde_json::from_value(json!({
            "id": "todo_1",
            "status": "completed"
        }))
        .unwrap();
        assert_eq!(f.id.as_deref(), Some("todo_1"));
        assert_eq!(f.status, Some(Status::Completed));
        assert_eq!(f.content, None);
    }

    #[test]
    fn dependencies_preserve_explicit_clearing_and_omit_absent() {
        let absent = Input {
            id: Some("todo_a".to_string()),
            ..Default::default()
        };
        assert_eq!(serde_json::to_value(&absent).unwrap(), json!({ "id": "todo_a" }));

        let cleared = Input {
            id: Some("todo_a".to_string()),
            dependencies: Some(Vec::new()),
            ..Default::default()
        };
        assert_eq!(
            serde_json::to_value(&cleared).unwrap(),
            json!({ "id": "todo_a", "dependencies": [] })
        );

        let plan_task: PlanTask = serde_json::from_value(json!({
            "key": "verify",
            "content": "Verify checkout",
            "criterion": "Tests pass",
            "quote": "Verify checkout",
            "dependencies": ["implement"]
        }))
        .unwrap();
        assert_eq!(plan_task.dependencies, Some(vec!["implement".to_string()]));
    }

    #[test]
    fn reconciliation_contribution_round_trips_and_validates_bounds() {
        let raw = json!({
            "sessionID": "ses_contribution",
            "taskRevision": 1,
            "promptID": "msg_input",
            "fingerprint": "contract",
            "current": true,
            "execution": "unknown",
            "checks": [],
            "omittedChecks": 0,
            "changedPaths": [],
            "omittedPaths": 0,
            "unknownWriteScope": true
        });
        let decoded: Contribution = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(serde_json::to_value(&decoded).unwrap(), raw);

        let mut neg = raw.clone();
        neg["omittedChecks"] = json!(-1);
        assert!(serde_json::from_value::<Contribution>(neg).is_err());

        let mut bad_exec = raw;
        bad_exec["execution"] = json!("accepted");
        assert!(serde_json::from_value::<Contribution>(bad_exec).is_err());
    }
}
