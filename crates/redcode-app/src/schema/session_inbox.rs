//! 1:1 port of `packages/schema/src/session-inbox.ts`.

use crate::schema::location;
use crate::schema::project;
use crate::schema::prompt;
use crate::schema::schema::{DateTimeUtcFromMillis, RelativePath};
use crate::schema::session_id::SessionID;
use crate::schema::session_message;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    Steer,
    Queue,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UserPayload {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<prompt::FileAttachment>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agents: Option<Vec<prompt::AgentAttachment>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skills: Option<Vec<prompt::SkillAttachment>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SyntheticPayload {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompactionPayload {
    /// What the summary should cover in the most detail, as the user wrote it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focus: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovePayload {
    pub location: location::Ref,
    #[serde(rename = "projectID")]
    pub project_id: project::ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subpath: Option<RelativePath>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Item {
    User {
        payload: UserPayload,
        delivery: Delivery,
    },
    Synthetic {
        payload: SyntheticPayload,
        delivery: Delivery,
    },
    Compaction {
        payload: CompactionPayload,
        delivery: Delivery,
    },
    Move {
        payload: MovePayload,
        delivery: Delivery,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnqueuedTime {
    pub created: DateTimeUtcFromMillis,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct User {
    pub id: session_message::ID,
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub time: EnqueuedTime,
    pub payload: UserPayload,
    pub delivery: Delivery,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Synthetic {
    pub id: session_message::ID,
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub time: EnqueuedTime,
    pub payload: SyntheticPayload,
    pub delivery: Delivery,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Compaction {
    pub id: session_message::ID,
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub time: EnqueuedTime,
    pub payload: CompactionPayload,
    pub delivery: Delivery,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Move {
    pub id: session_message::ID,
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub time: EnqueuedTime,
    pub payload: MovePayload,
    pub delivery: Delivery,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Info {
    User(User),
    Synthetic(Synthetic),
    Compaction(Compaction),
    Move(Move),
}
