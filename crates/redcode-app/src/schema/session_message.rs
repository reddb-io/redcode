//! 1:1 port of `packages/schema/src/session-message.ts`.

use crate::schema::agent;
use crate::schema::cost_assessment;
use crate::schema::event;
use crate::schema::identifier::ascending;
use crate::schema::llm::FinishReason;
use crate::schema::location;
use crate::schema::model;
use crate::schema::money;
use crate::schema::project;
use crate::schema::prompt;
use crate::schema::schema::{DateTimeUtcFromMillis, PositiveInt, RelativePath};
use crate::schema::session_error;
use crate::schema::session_provider_context;
use crate::schema::shell;
use crate::schema::skill;
use crate::schema::snapshot;
use crate::schema::token_usage;
use crate::schema::tool;
use anyhow::{Result, bail};
use serde::{Deserialize, Deserializer, Serialize, de};
use serde_json::{Map, Value};
use std::fmt;

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct ID(String);

impl ID {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let s = value.into();
        if !s.starts_with("msg_") {
            bail!("Session.Message.ID must start with 'msg_', got {s:?}");
        }
        Ok(Self(s))
    }

    pub fn make(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn create() -> Self {
        Self(format!("msg_{}", ascending()))
    }

    pub fn from_event(event_id: &event::ID) -> Self {
        let raw = event_id.as_str();
        let replaced = match raw.strip_prefix("evt_") {
            Some(rest) => format!("msg_{rest}"),
            None => raw.to_string(),
        };
        Self(replaced)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for ID {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Self::parse(s).map_err(de::Error::custom)
    }
}

impl fmt::Display for ID {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreatedTime {
    pub created: DateTimeUtcFromMillis,
}

pub type ProviderState = Map<String, Value>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentSelected {
    pub id: ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    pub time: CreatedTime,
    pub agent: agent::ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous: Option<agent::ID>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelSelected {
    pub id: ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    pub time: CreatedTime,
    pub model: model::Ref,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous: Option<model::Ref>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocationTarget {
    pub location: location::Ref,
    #[serde(rename = "projectID", skip_serializing_if = "Option::is_none")]
    pub project_id: Option<project::ID>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subpath: Option<RelativePath>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LocationSwitched {
    pub id: ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    pub time: CreatedTime,
    pub location: location::Ref,
    #[serde(rename = "projectID", skip_serializing_if = "Option::is_none")]
    pub project_id: Option<project::ID>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subpath: Option<RelativePath>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous: Option<LocationTarget>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct User {
    pub id: ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    pub time: CreatedTime,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<prompt::FileAttachment>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agents: Option<Vec<prompt::AgentAttachment>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skills: Option<Vec<prompt::SkillAttachment>>,
}

/// Experimental wire variant whose attachment bytes remain on the server.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MediaUser {
    pub id: ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    pub time: CreatedTime,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<prompt::Attachment>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agents: Option<Vec<prompt::AgentAttachment>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skills: Option<Vec<prompt::SkillAttachment>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Synthetic {
    pub id: ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    pub time: CreatedTime,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct System {
    pub id: ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    pub time: CreatedTime,
    /// The model-facing update text, frozen at emit time.
    pub text: String,
    /// A short human-readable summary for transcript display.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Skill {
    pub id: ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    pub time: CreatedTime,
    pub skill: skill::ID,
    pub name: skill::Name,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpanTime {
    pub created: DateTimeUtcFromMillis,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed: Option<DateTimeUtcFromMillis>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shell {
    pub id: ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    #[serde(rename = "shellID")]
    pub shell_id: shell::ID,
    pub command: String,
    pub status: shell::Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<shell::Output>,
    pub time: SpanTime,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolStateStreaming {
    pub input: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolStateRunning {
    pub input: Map<String, Value>,
    pub metadata: Map<String, Value>,
}

fn deserialize_non_empty_content<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<tool::Content>, D::Error> {
    let items = Vec::<tool::Content>::deserialize(deserializer)?;
    if items.is_empty() {
        Err(de::Error::custom("content must be non-empty"))
    } else {
        Ok(items)
    }
}

fn deserialize_optional_non_empty_content<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<Vec<tool::Content>>, D::Error> {
    let items = Option::<Vec<tool::Content>>::deserialize(deserializer)?;
    if let Some(ref list) = items
        && list.is_empty()
    {
        return Err(de::Error::custom("content must be non-empty when present"));
    }
    Ok(items)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolStateCompleted {
    pub input: Map<String, Value>,
    #[serde(deserialize_with = "deserialize_non_empty_content")]
    pub content: Vec<tool::Content>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolStateError {
    pub input: Map<String, Value>,
    pub error: session_error::Error,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_non_empty_content",
        skip_serializing_if = "Option::is_none"
    )]
    pub content: Option<Vec<tool::Content>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ToolState {
    Streaming(ToolStateStreaming),
    Running(ToolStateRunning),
    Completed(ToolStateCompleted),
    Error(ToolStateError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistantToolTime {
    pub created: DateTimeUtcFromMillis,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ran: Option<DateTimeUtcFromMillis>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed: Option<DateTimeUtcFromMillis>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssistantTool {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub executed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_state: Option<ProviderState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_result_state: Option<ProviderState>,
    pub state: ToolState,
    pub time: AssistantToolTime,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssistantText {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<ProviderState>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssistantReasoning {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<ProviderState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<SpanTime>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AssistantContent {
    Text(AssistantText),
    Reasoning(AssistantReasoning),
    Tool(Box<AssistantTool>),
}

pub type AssistantContentEncoded = AssistantContent;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssistantRetry {
    pub attempt: PositiveInt,
    pub at: DateTimeUtcFromMillis,
    pub error: session_error::Error,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistantSnapshot {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<snapshot::ID>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<snapshot::ID>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<RelativePath>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistantTime {
    pub created: DateTimeUtcFromMillis,
    /// When the first text, reasoning or tool input of this attempt arrived.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first: Option<DateTimeUtcFromMillis>,
    /// When the provider response body ended, before tool settlement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub streamed: Option<DateTimeUtcFromMillis>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed: Option<DateTimeUtcFromMillis>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Assistant {
    pub id: ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    pub agent: agent::ID,
    pub model: model::Ref,
    pub content: Vec<AssistantContent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<AssistantSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finish: Option<FinishReason>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_finish: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_state: Option<ProviderState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<money::USD>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_assessment: Option<cost_assessment::Info>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens: Option<token_usage::Info>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<session_error::Error>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry: Option<AssistantRetry>,
    pub time: AssistantTime,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompactionReason {
    Auto,
    Manual,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompactionRunning {
    pub id: ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    pub time: CreatedTime,
    pub reason: CompactionReason,
    pub summary: String,
    pub recent: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompactionCompleted {
    pub id: ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    pub time: CreatedTime,
    pub reason: CompactionReason,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<model::Ref>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_state: Option<ProviderState>,
    pub summary: String,
    pub recent: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_context: Option<session_provider_context::Info>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<money::USD>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens: Option<token_usage::Info>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompactionFailed {
    pub id: ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    pub time: CreatedTime,
    pub reason: CompactionReason,
    pub error: session_error::Error,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<money::USD>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens: Option<token_usage::Info>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Compaction {
    Running(CompactionRunning),
    Completed(Box<CompactionCompleted>),
    Failed(CompactionFailed),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdleOutcome {
    Succeeded,
    Failed,
    Interrupted,
}

/// Marks the Session going idle: every step since the previous marker belongs to one turn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Idle {
    pub id: ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    pub time: CreatedTime,
    pub outcome: IdleOutcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<session_error::Error>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Type {
    AgentSwitched,
    ModelSwitched,
    LocationSwitched,
    User,
    Synthetic,
    System,
    Skill,
    Shell,
    Assistant,
    Compaction,
    Idle,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Info {
    AgentSwitched(AgentSelected),
    ModelSwitched(ModelSelected),
    LocationSwitched(LocationSwitched),
    User(User),
    Synthetic(Synthetic),
    System(System),
    Skill(Skill),
    Shell(Shell),
    Assistant(Box<Assistant>),
    Compaction(Box<Compaction>),
    Idle(Idle),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum MediaInfo {
    AgentSwitched(AgentSelected),
    ModelSwitched(ModelSelected),
    LocationSwitched(LocationSwitched),
    User(MediaUser),
    Synthetic(Synthetic),
    System(System),
    Skill(Skill),
    Shell(Shell),
    Assistant(Box<Assistant>),
    Compaction(Box<Compaction>),
    Idle(Idle),
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn id_creation_parsing_and_from_event() {
        let created = ID::create();
        assert!(created.as_str().starts_with("msg_"));
        assert!(ID::parse("evt_123").is_err());

        let evt = event::ID::parse("evt_abc123").unwrap();
        assert_eq!(ID::from_event(&evt).as_str(), "msg_abc123");
    }

    #[test]
    fn info_round_trips_nested_compaction_and_assistant_variants() {
        let compaction = json!({
            "type": "compaction",
            "status": "running",
            "id": "msg_1",
            "time": { "created": 1000 },
            "reason": "auto",
            "summary": "s",
            "recent": "r"
        });
        let decoded: Info = serde_json::from_value(compaction.clone()).unwrap();
        assert_eq!(serde_json::to_value(&decoded).unwrap(), compaction);

        let user = json!({
            "type": "user",
            "id": "msg_2",
            "time": { "created": 2000 },
            "text": "hello"
        });
        let decoded_user: Info = serde_json::from_value(user.clone()).unwrap();
        assert_eq!(serde_json::to_value(&decoded_user).unwrap(), user);

        let bad_tool_completed = json!({
            "status": "completed",
            "input": {},
            "content": []
        });
        assert!(serde_json::from_value::<ToolState>(bad_tool_completed).is_err());
    }
}
