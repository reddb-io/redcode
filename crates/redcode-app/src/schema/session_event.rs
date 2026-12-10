//! 1:1 port of `packages/schema/src/session-event.ts`.

use crate::schema::agent;
use crate::schema::cost_assessment;
use crate::schema::event::{self, Definition, DurableSpec, durable, ephemeral, inventory};
use crate::schema::instruction;
use crate::schema::instruction_entry;
use crate::schema::llm::FinishReason;
use crate::schema::location;
use crate::schema::model;
use crate::schema::money;
use crate::schema::permission;
use crate::schema::project;
pub use crate::schema::prompt::FileAttachment;
use crate::schema::schema::{NonNegativeInt, PositiveInt, RelativePath};
use crate::schema::session_error;
use crate::schema::session_fork;
use crate::schema::session_guard;
use crate::schema::session_id::SessionID;
use crate::schema::session_inbox;
use crate::schema::session_message;
use crate::schema::session_metadata::SessionMetadata;
use crate::schema::session_provider_context;
use crate::schema::session_revert::Revert;
use crate::schema::shell as shell_schema;
use crate::schema::skill as skill_schema;
use crate::schema::snapshot;
use crate::schema::token_usage;
use crate::schema::tool as tool_schema;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use serde_json::{Map, Value, json};

fn v1() -> DurableSpec {
    DurableSpec {
        aggregate: "sessionID".to_string(),
        version: 1,
    }
}

fn v2() -> DurableSpec {
    DurableSpec {
        aggregate: "sessionID".to_string(),
        version: 2,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub start: NonNegativeInt,
    pub end: NonNegativeInt,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Created {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    #[serde(rename = "projectID")]
    pub project_id: project::ID,
    pub location: location::Ref,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subpath: Option<RelativePath>,
    #[serde(rename = "parentID", skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<SessionID>,
    pub slug: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<agent::ID>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<model::Ref>,
    /// Host-supplied annotations resolved at creation, including any inherited from a parent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<SessionMetadata>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permissions: Option<permission::Ruleset>,
    pub version: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSelected {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub agent: agent::ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous: Option<agent::ID>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelSelected {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub model: model::Ref,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous: Option<model::Ref>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Moved {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub location: location::Ref,
    #[serde(rename = "projectID")]
    pub project_id: project::ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subpath: Option<RelativePath>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Renamed {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MetadataUpdated {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub metadata: SessionMetadata,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Permissions {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub permissions: permission::Ruleset,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Archived {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub archived: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Viewed {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    /// Epoch-millisecond idle watermark the viewer observed.
    pub idle: f64,
}

/// Replay-only: older releases allowed replacing completed assistant content.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MessageContentUpdated {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    #[serde(rename = "messageID")]
    pub message_id: session_message::ID,
    pub content: Vec<session_message::AssistantContentEncoded>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageSource {
    Title,
    Compaction,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageRecorded {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub source: UsageSource,
    pub cost: money::USD,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_assessment: Option<cost_assessment::Info>,
    pub tokens: token_usage::Info,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UsageUpdated {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub cost: money::USD,
    pub tokens: token_usage::Info,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deleted {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Forked {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    #[serde(rename = "parentID")]
    pub parent_id: SessionID,
    pub boundary: session_fork::Boundary,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instructions: Option<instruction::Values>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instruction_entries: Option<instruction_entry::Snapshot>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboxDelivered {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    #[serde(rename = "inboxID")]
    pub inbox_id: session_message::ID,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InboxEnqueued {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    #[serde(rename = "inboxID")]
    pub inbox_id: session_message::ID,
    pub item: session_inbox::Item,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboxCancelled {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    #[serde(rename = "inboxID")]
    pub inbox_id: session_message::ID,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboxDeliveryChanged {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    #[serde(rename = "inboxID")]
    pub inbox_id: session_message::ID,
    pub delivery: session_inbox::Delivery,
}

/// A successful execution has no outstanding background subagent results. Derived, never replayed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settled {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
}

pub mod execution {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Started {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Succeeded {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
    }

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Failed {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        pub error: session_error::Error,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum InterruptReason {
        User,
        Shutdown,
        Superseded,
        Inactivity,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Interrupted {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        pub reason: InterruptReason,
    }
}

pub mod subagent {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum State {
        Working,
        Waiting,
        Blocked,
        Completed,
        Failed,
        Interrupted,
    }

    fn deserialize_non_empty<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<String, D::Error> {
        let s = String::deserialize(deserializer)?;
        if s.is_empty() {
            Err(de::Error::custom("epoch must be non-empty"))
        } else {
            Ok(s)
        }
    }

    /// Durable activity for one child execution epoch. Consumers deduplicate by child, epoch and sequence.
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Updated {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        #[serde(rename = "parentID")]
        pub parent_id: SessionID,
        #[serde(deserialize_with = "deserialize_non_empty")]
        pub epoch: String,
        pub sequence: NonNegativeInt,
        pub state: State,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub operation: Option<String>,
        pub since: f64,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstructionsUpdated {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub delta: instruction::Delta,
    /// The rendered chronological update shown to the model, frozen at emit time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Synthetic {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
}

pub mod skill {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Activated {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        pub id: skill_schema::ID,
        pub name: skill_schema::Name,
        pub text: String,
    }
}

pub mod shell {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Started {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        pub shell: shell_schema::Info,
    }

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Ended {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        pub shell: shell_schema::Info,
        pub output: shell_schema::Output,
    }
}

pub mod step {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Started {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        #[serde(rename = "assistantMessageID")]
        pub assistant_message_id: session_message::ID,
        pub agent: agent::ID,
        pub model: model::Ref,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub snapshot: Option<snapshot::ID>,
        /// Request dispatch time, before waiting for provider output.
        pub started: NonNegativeInt,
    }

    /// Records the provider response-body boundary independently of tool settlement.
    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Streamed {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        #[serde(rename = "assistantMessageID")]
        pub assistant_message_id: session_message::ID,
    }

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Ended {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        #[serde(rename = "assistantMessageID")]
        pub assistant_message_id: session_message::ID,
        pub finish: FinishReason,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub raw_finish: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub provider_state: Option<session_message::ProviderState>,
        pub cost: money::USD,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub cost_assessment: Option<cost_assessment::Info>,
        pub tokens: token_usage::Info,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub snapshot: Option<snapshot::ID>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub files: Option<Vec<RelativePath>>,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct ContentFilterFinish;

    impl Serialize for ContentFilterFinish {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serializer.serialize_str("content-filter")
        }
    }

    impl<'de> Deserialize<'de> for ContentFilterFinish {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let s = String::deserialize(deserializer)?;
            if s == "content-filter" {
                Ok(Self)
            } else {
                Err(de::Error::custom(format!(
                    "expected finish 'content-filter', got {s:?}"
                )))
            }
        }
    }

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Failed {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        #[serde(rename = "assistantMessageID")]
        pub assistant_message_id: session_message::ID,
        pub error: session_error::Error,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub finish: Option<ContentFilterFinish>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub raw_finish: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub provider_state: Option<session_message::ProviderState>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub cost: Option<money::USD>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub cost_assessment: Option<cost_assessment::Info>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub tokens: Option<token_usage::Info>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub snapshot: Option<snapshot::ID>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub files: Option<Vec<RelativePath>>,
    }
}

pub mod text {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Started {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        #[serde(rename = "assistantMessageID")]
        pub assistant_message_id: session_message::ID,
        pub ordinal: NonNegativeInt,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Delta {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        #[serde(rename = "assistantMessageID")]
        pub assistant_message_id: session_message::ID,
        pub ordinal: NonNegativeInt,
        pub delta: String,
    }

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Ended {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        #[serde(rename = "assistantMessageID")]
        pub assistant_message_id: session_message::ID,
        pub ordinal: NonNegativeInt,
        pub text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub state: Option<session_message::ProviderState>,
    }
}

pub mod reasoning {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Started {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        #[serde(rename = "assistantMessageID")]
        pub assistant_message_id: session_message::ID,
        pub ordinal: NonNegativeInt,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub state: Option<session_message::ProviderState>,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Delta {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        #[serde(rename = "assistantMessageID")]
        pub assistant_message_id: session_message::ID,
        pub ordinal: NonNegativeInt,
        pub delta: String,
    }

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Ended {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        #[serde(rename = "assistantMessageID")]
        pub assistant_message_id: session_message::ID,
        pub ordinal: NonNegativeInt,
        pub text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub state: Option<session_message::ProviderState>,
    }
}

pub mod tool {
    use super::*;

    pub mod input {
        use super::*;

        #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
        pub struct Started {
            #[serde(rename = "sessionID")]
            pub session_id: SessionID,
            #[serde(rename = "assistantMessageID")]
            pub assistant_message_id: session_message::ID,
            pub id: String,
            pub name: String,
        }

        #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
        pub struct Delta {
            #[serde(rename = "sessionID")]
            pub session_id: SessionID,
            #[serde(rename = "assistantMessageID")]
            pub assistant_message_id: session_message::ID,
            pub id: String,
            pub delta: String,
        }

        #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
        pub struct Ended {
            #[serde(rename = "sessionID")]
            pub session_id: SessionID,
            #[serde(rename = "assistantMessageID")]
            pub assistant_message_id: session_message::ID,
            pub id: String,
            pub text: String,
        }
    }

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Called {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        #[serde(rename = "assistantMessageID")]
        pub assistant_message_id: session_message::ID,
        pub id: String,
        pub input: Map<String, Value>,
        pub executed: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub state: Option<session_message::ProviderState>,
    }

    /// Live replacement metadata for a running tool.
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Progress {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        #[serde(rename = "assistantMessageID")]
        pub assistant_message_id: session_message::ID,
        pub id: String,
        pub metadata: Map<String, Value>,
    }

    fn deserialize_non_empty_content<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<tool_schema::Content>, D::Error> {
        let items = Vec::<tool_schema::Content>::deserialize(deserializer)?;
        if items.is_empty() {
            Err(de::Error::custom("content must be non-empty"))
        } else {
            Ok(items)
        }
    }

    fn deserialize_optional_non_empty_content<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Vec<tool_schema::Content>>, D::Error> {
        let items = Option::<Vec<tool_schema::Content>>::deserialize(deserializer)?;
        if let Some(ref list) = items
            && list.is_empty()
        {
            return Err(de::Error::custom("content must be non-empty when present"));
        }
        Ok(items)
    }

    /// Canonical terminal success: one non-empty model representation plus optional UI metadata.
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Success {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        #[serde(rename = "assistantMessageID")]
        pub assistant_message_id: session_message::ID,
        pub id: String,
        #[serde(deserialize_with = "deserialize_non_empty_content")]
        pub content: Vec<tool_schema::Content>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub metadata: Option<Map<String, Value>>,
        pub executed: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub result_state: Option<session_message::ProviderState>,
    }

    /// Canonical terminal failure: one error plus the final bounded snapshot of partial progress.
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Failed {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        #[serde(rename = "assistantMessageID")]
        pub assistant_message_id: session_message::ID,
        pub id: String,
        pub error: session_error::Error,
        #[serde(
            default,
            deserialize_with = "deserialize_optional_non_empty_content",
            skip_serializing_if = "Option::is_none"
        )]
        pub content: Option<Vec<tool_schema::Content>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub metadata: Option<Map<String, Value>>,
        pub executed: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub result_state: Option<session_message::ProviderState>,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RetryScheduled {
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    #[serde(rename = "assistantMessageID")]
    pub assistant_message_id: session_message::ID,
    pub attempt: PositiveInt,
    pub at: NonNegativeInt,
    pub error: session_error::Error,
}

pub mod compaction {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Started {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        pub reason: session_message::CompactionReason,
        pub recent: String,
        #[serde(rename = "inputID", skip_serializing_if = "Option::is_none")]
        pub input_id: Option<session_message::ID>,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Delta {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        pub text: String,
    }

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Ended {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        pub reason: session_message::CompactionReason,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub model: Option<model::Ref>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub provider_state: Option<session_message::ProviderState>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub provider_context: Option<session_provider_context::Info>,
        pub text: String,
        pub recent: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub cost: Option<money::USD>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub tokens: Option<token_usage::Info>,
    }

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Failed {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        pub reason: session_message::CompactionReason,
        pub error: session_error::Error,
        #[serde(rename = "inputID", skip_serializing_if = "Option::is_none")]
        pub input_id: Option<session_message::ID>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub cost: Option<money::USD>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub tokens: Option<token_usage::Info>,
    }
}

pub mod revert_event {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Staged {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        pub revert: Revert,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Cleared {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Committed {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        pub to: session_message::ID,
    }
}

pub mod guard {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Tripped {
        #[serde(rename = "sessionID")]
        pub session_id: SessionID,
        pub guard: session_guard::Guard,
        pub action: session_guard::Action,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub subject: Option<String>,
        pub detail: String,
        pub at: f64,
    }
}

pub fn definitions() -> Vec<Definition> {
    inventory(vec![
        durable("session.created", None, v1(), json!({})),
        durable("session.agent.selected", None, v1(), json!({})),
        durable("session.model.selected", None, v1(), json!({})),
        durable("session.moved", None, v1(), json!({})),
        durable("session.renamed", None, v1(), json!({})),
        durable("session.archived", None, v1(), json!({})),
        durable("session.metadata.updated", None, v1(), json!({})),
        durable("session.permissions", None, v1(), json!({})),
        durable("session.viewed", None, v1(), json!({})),
        ephemeral("session.usage.updated", None, json!({})),
        durable("session.deleted", None, v2(), json!({})),
        durable("session.forked", None, v2(), json!({})),
        durable("session.inbox.delivered", None, v1(), json!({})),
        durable("session.inbox.enqueued", None, v1(), json!({})),
        durable("session.inbox.cancelled", None, v1(), json!({})),
        durable("session.inbox.delivery.changed", None, v1(), json!({})),
        durable("session.execution.started", None, v1(), json!({})),
        durable("session.execution.succeeded", None, v1(), json!({})),
        ephemeral("session.settled", None, json!({})),
        durable("session.execution.failed", None, v1(), json!({})),
        durable("session.execution.interrupted", None, v1(), json!({})),
        durable("session.subagent.updated", None, v1(), json!({})),
        durable("session.instructions.updated", None, v2(), json!({})),
        durable("session.synthetic", None, v1(), json!({})),
        durable("session.skill.activated", None, v1(), json!({})),
        durable("session.shell.started", None, v1(), json!({})),
        durable("session.shell.ended", None, v1(), json!({})),
        durable("session.step.started", None, v1(), json!({})),
        durable("session.step.streamed", None, v1(), json!({})),
        durable("session.step.ended", None, v1(), json!({})),
        durable("session.step.failed", None, v1(), json!({})),
        durable("session.text.started", None, v1(), json!({})),
        ephemeral("session.text.delta", None, json!({})),
        durable("session.text.ended", None, v1(), json!({})),
        durable("session.reasoning.started", None, v1(), json!({})),
        ephemeral("session.reasoning.delta", None, json!({})),
        durable("session.reasoning.ended", None, v1(), json!({})),
        durable("session.tool.input.started", None, v1(), json!({})),
        ephemeral("session.tool.input.delta", None, json!({})),
        durable("session.tool.input.ended", None, v1(), json!({})),
        durable("session.tool.called", None, v1(), json!({})),
        ephemeral("session.tool.progress", None, json!({})),
        durable("session.tool.success", None, v2(), json!({})),
        durable("session.tool.failed", None, v2(), json!({})),
        durable("session.retry.scheduled", None, v1(), json!({})),
        durable("session.compaction.started", None, v1(), json!({})),
        ephemeral("session.compaction.delta", None, json!({})),
        durable("session.compaction.ended", None, v1(), json!({})),
        durable("session.compaction.failed", None, v1(), json!({})),
        ephemeral("session.guard.tripped", None, json!({})),
        durable("session.revert.staged", None, v1(), json!({})),
        durable("session.revert.cleared", None, v1(), json!({})),
        durable("session.revert.committed", None, v1(), json!({})),
    ])
}

/// Internal and replay-only events are excluded from the public manifest.
pub fn durable_definitions() -> Vec<Definition> {
    let mut list: Vec<Definition> = definitions()
        .into_iter()
        .filter(|d| matches!(d, Definition::Durable(_)))
        .collect();
    list.push(durable("session.usage.recorded", None, v1(), json!({})));
    list.push(durable(
        "session.message.content.updated",
        None,
        v1(),
        json!({}),
    ));
    inventory(list)
}

pub fn ephemeral_definitions() -> Vec<Definition> {
    inventory(
        definitions()
            .into_iter()
            .filter(|d| matches!(d, Definition::Ephemeral(_)))
            .collect(),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Type {
    #[serde(rename = "session.created")]
    Created,
    #[serde(rename = "session.agent.selected")]
    AgentSelected,
    #[serde(rename = "session.model.selected")]
    ModelSelected,
    #[serde(rename = "session.moved")]
    Moved,
    #[serde(rename = "session.renamed")]
    Renamed,
    #[serde(rename = "session.archived")]
    Archived,
    #[serde(rename = "session.metadata.updated")]
    MetadataUpdated,
    #[serde(rename = "session.permissions")]
    Permissions,
    #[serde(rename = "session.viewed")]
    Viewed,
    #[serde(rename = "session.usage.recorded")]
    UsageRecorded,
    #[serde(rename = "session.usage.updated")]
    UsageUpdated,
    #[serde(rename = "session.message.content.updated")]
    MessageContentUpdated,
    #[serde(rename = "session.deleted")]
    Deleted,
    #[serde(rename = "session.forked")]
    Forked,
    #[serde(rename = "session.inbox.delivered")]
    InboxDelivered,
    #[serde(rename = "session.inbox.enqueued")]
    InboxEnqueued,
    #[serde(rename = "session.inbox.cancelled")]
    InboxCancelled,
    #[serde(rename = "session.inbox.delivery.changed")]
    InboxDeliveryChanged,
    #[serde(rename = "session.execution.started")]
    ExecutionStarted,
    #[serde(rename = "session.execution.succeeded")]
    ExecutionSucceeded,
    #[serde(rename = "session.settled")]
    Settled,
    #[serde(rename = "session.execution.failed")]
    ExecutionFailed,
    #[serde(rename = "session.execution.interrupted")]
    ExecutionInterrupted,
    #[serde(rename = "session.subagent.updated")]
    SubagentUpdated,
    #[serde(rename = "session.instructions.updated")]
    InstructionsUpdated,
    #[serde(rename = "session.synthetic")]
    Synthetic,
    #[serde(rename = "session.skill.activated")]
    SkillActivated,
    #[serde(rename = "session.shell.started")]
    ShellStarted,
    #[serde(rename = "session.shell.ended")]
    ShellEnded,
    #[serde(rename = "session.step.started")]
    StepStarted,
    #[serde(rename = "session.step.streamed")]
    StepStreamed,
    #[serde(rename = "session.step.ended")]
    StepEnded,
    #[serde(rename = "session.step.failed")]
    StepFailed,
    #[serde(rename = "session.text.started")]
    TextStarted,
    #[serde(rename = "session.text.delta")]
    TextDelta,
    #[serde(rename = "session.text.ended")]
    TextEnded,
    #[serde(rename = "session.reasoning.started")]
    ReasoningStarted,
    #[serde(rename = "session.reasoning.delta")]
    ReasoningDelta,
    #[serde(rename = "session.reasoning.ended")]
    ReasoningEnded,
    #[serde(rename = "session.tool.input.started")]
    ToolInputStarted,
    #[serde(rename = "session.tool.input.delta")]
    ToolInputDelta,
    #[serde(rename = "session.tool.input.ended")]
    ToolInputEnded,
    #[serde(rename = "session.tool.called")]
    ToolCalled,
    #[serde(rename = "session.tool.progress")]
    ToolProgress,
    #[serde(rename = "session.tool.success")]
    ToolSuccess,
    #[serde(rename = "session.tool.failed")]
    ToolFailed,
    #[serde(rename = "session.retry.scheduled")]
    RetryScheduled,
    #[serde(rename = "session.compaction.started")]
    CompactionStarted,
    #[serde(rename = "session.compaction.delta")]
    CompactionDelta,
    #[serde(rename = "session.compaction.ended")]
    CompactionEnded,
    #[serde(rename = "session.compaction.failed")]
    CompactionFailed,
    #[serde(rename = "session.guard.tripped")]
    GuardTripped,
    #[serde(rename = "session.revert.staged")]
    RevertStaged,
    #[serde(rename = "session.revert.cleared")]
    RevertCleared,
    #[serde(rename = "session.revert.committed")]
    RevertCommitted,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EventFrame<D> {
    pub id: event::ID,
    pub created: f64,
    pub data: D,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub durable: Option<event::DurableEnvelope>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<location::Ref>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Durable {
    #[serde(rename = "session.created")]
    Created(Box<EventFrame<Created>>),
    #[serde(rename = "session.agent.selected")]
    AgentSelected(Box<EventFrame<AgentSelected>>),
    #[serde(rename = "session.model.selected")]
    ModelSelected(Box<EventFrame<ModelSelected>>),
    #[serde(rename = "session.moved")]
    Moved(Box<EventFrame<Moved>>),
    #[serde(rename = "session.renamed")]
    Renamed(Box<EventFrame<Renamed>>),
    #[serde(rename = "session.archived")]
    Archived(Box<EventFrame<Archived>>),
    #[serde(rename = "session.metadata.updated")]
    MetadataUpdated(Box<EventFrame<MetadataUpdated>>),
    #[serde(rename = "session.permissions")]
    Permissions(Box<EventFrame<Permissions>>),
    #[serde(rename = "session.viewed")]
    Viewed(Box<EventFrame<Viewed>>),
    #[serde(rename = "session.deleted")]
    Deleted(Box<EventFrame<Deleted>>),
    #[serde(rename = "session.forked")]
    Forked(Box<EventFrame<Forked>>),
    #[serde(rename = "session.inbox.delivered")]
    InboxDelivered(Box<EventFrame<InboxDelivered>>),
    #[serde(rename = "session.inbox.enqueued")]
    InboxEnqueued(Box<EventFrame<InboxEnqueued>>),
    #[serde(rename = "session.inbox.cancelled")]
    InboxCancelled(Box<EventFrame<InboxCancelled>>),
    #[serde(rename = "session.inbox.delivery.changed")]
    InboxDeliveryChanged(Box<EventFrame<InboxDeliveryChanged>>),
    #[serde(rename = "session.execution.started")]
    ExecutionStarted(Box<EventFrame<execution::Started>>),
    #[serde(rename = "session.execution.succeeded")]
    ExecutionSucceeded(Box<EventFrame<execution::Succeeded>>),
    #[serde(rename = "session.execution.failed")]
    ExecutionFailed(Box<EventFrame<execution::Failed>>),
    #[serde(rename = "session.execution.interrupted")]
    ExecutionInterrupted(Box<EventFrame<execution::Interrupted>>),
    #[serde(rename = "session.subagent.updated")]
    SubagentUpdated(Box<EventFrame<subagent::Updated>>),
    #[serde(rename = "session.instructions.updated")]
    InstructionsUpdated(Box<EventFrame<InstructionsUpdated>>),
    #[serde(rename = "session.synthetic")]
    Synthetic(Box<EventFrame<Synthetic>>),
    #[serde(rename = "session.skill.activated")]
    SkillActivated(Box<EventFrame<skill::Activated>>),
    #[serde(rename = "session.shell.started")]
    ShellStarted(Box<EventFrame<shell::Started>>),
    #[serde(rename = "session.shell.ended")]
    ShellEnded(Box<EventFrame<shell::Ended>>),
    #[serde(rename = "session.step.started")]
    StepStarted(Box<EventFrame<step::Started>>),
    #[serde(rename = "session.step.streamed")]
    StepStreamed(Box<EventFrame<step::Streamed>>),
    #[serde(rename = "session.step.ended")]
    StepEnded(Box<EventFrame<step::Ended>>),
    #[serde(rename = "session.step.failed")]
    StepFailed(Box<EventFrame<step::Failed>>),
    #[serde(rename = "session.text.started")]
    TextStarted(Box<EventFrame<text::Started>>),
    #[serde(rename = "session.text.ended")]
    TextEnded(Box<EventFrame<text::Ended>>),
    #[serde(rename = "session.reasoning.started")]
    ReasoningStarted(Box<EventFrame<reasoning::Started>>),
    #[serde(rename = "session.reasoning.ended")]
    ReasoningEnded(Box<EventFrame<reasoning::Ended>>),
    #[serde(rename = "session.tool.input.started")]
    ToolInputStarted(Box<EventFrame<tool::input::Started>>),
    #[serde(rename = "session.tool.input.ended")]
    ToolInputEnded(Box<EventFrame<tool::input::Ended>>),
    #[serde(rename = "session.tool.called")]
    ToolCalled(Box<EventFrame<tool::Called>>),
    #[serde(rename = "session.tool.success")]
    ToolSuccess(Box<EventFrame<tool::Success>>),
    #[serde(rename = "session.tool.failed")]
    ToolFailed(Box<EventFrame<tool::Failed>>),
    #[serde(rename = "session.retry.scheduled")]
    RetryScheduled(Box<EventFrame<RetryScheduled>>),
    #[serde(rename = "session.compaction.started")]
    CompactionStarted(Box<EventFrame<compaction::Started>>),
    #[serde(rename = "session.compaction.ended")]
    CompactionEnded(Box<EventFrame<compaction::Ended>>),
    #[serde(rename = "session.compaction.failed")]
    CompactionFailed(Box<EventFrame<compaction::Failed>>),
    #[serde(rename = "session.revert.staged")]
    RevertStaged(Box<EventFrame<revert_event::Staged>>),
    #[serde(rename = "session.revert.cleared")]
    RevertCleared(Box<EventFrame<revert_event::Cleared>>),
    #[serde(rename = "session.revert.committed")]
    RevertCommitted(Box<EventFrame<revert_event::Committed>>),
    #[serde(rename = "session.usage.recorded")]
    UsageRecorded(Box<EventFrame<UsageRecorded>>),
    #[serde(rename = "session.message.content.updated")]
    MessageContentUpdated(Box<EventFrame<MessageContentUpdated>>),
}

pub type DurableEvent = Durable;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum All {
    #[serde(rename = "session.created")]
    Created(Box<EventFrame<Created>>),
    #[serde(rename = "session.agent.selected")]
    AgentSelected(Box<EventFrame<AgentSelected>>),
    #[serde(rename = "session.model.selected")]
    ModelSelected(Box<EventFrame<ModelSelected>>),
    #[serde(rename = "session.moved")]
    Moved(Box<EventFrame<Moved>>),
    #[serde(rename = "session.renamed")]
    Renamed(Box<EventFrame<Renamed>>),
    #[serde(rename = "session.archived")]
    Archived(Box<EventFrame<Archived>>),
    #[serde(rename = "session.metadata.updated")]
    MetadataUpdated(Box<EventFrame<MetadataUpdated>>),
    #[serde(rename = "session.permissions")]
    Permissions(Box<EventFrame<Permissions>>),
    #[serde(rename = "session.viewed")]
    Viewed(Box<EventFrame<Viewed>>),
    #[serde(rename = "session.usage.updated")]
    UsageUpdated(Box<EventFrame<UsageUpdated>>),
    #[serde(rename = "session.deleted")]
    Deleted(Box<EventFrame<Deleted>>),
    #[serde(rename = "session.forked")]
    Forked(Box<EventFrame<Forked>>),
    #[serde(rename = "session.inbox.delivered")]
    InboxDelivered(Box<EventFrame<InboxDelivered>>),
    #[serde(rename = "session.inbox.enqueued")]
    InboxEnqueued(Box<EventFrame<InboxEnqueued>>),
    #[serde(rename = "session.inbox.cancelled")]
    InboxCancelled(Box<EventFrame<InboxCancelled>>),
    #[serde(rename = "session.inbox.delivery.changed")]
    InboxDeliveryChanged(Box<EventFrame<InboxDeliveryChanged>>),
    #[serde(rename = "session.execution.started")]
    ExecutionStarted(Box<EventFrame<execution::Started>>),
    #[serde(rename = "session.execution.succeeded")]
    ExecutionSucceeded(Box<EventFrame<execution::Succeeded>>),
    #[serde(rename = "session.settled")]
    Settled(Box<EventFrame<Settled>>),
    #[serde(rename = "session.execution.failed")]
    ExecutionFailed(Box<EventFrame<execution::Failed>>),
    #[serde(rename = "session.execution.interrupted")]
    ExecutionInterrupted(Box<EventFrame<execution::Interrupted>>),
    #[serde(rename = "session.subagent.updated")]
    SubagentUpdated(Box<EventFrame<subagent::Updated>>),
    #[serde(rename = "session.instructions.updated")]
    InstructionsUpdated(Box<EventFrame<InstructionsUpdated>>),
    #[serde(rename = "session.synthetic")]
    Synthetic(Box<EventFrame<Synthetic>>),
    #[serde(rename = "session.skill.activated")]
    SkillActivated(Box<EventFrame<skill::Activated>>),
    #[serde(rename = "session.shell.started")]
    ShellStarted(Box<EventFrame<shell::Started>>),
    #[serde(rename = "session.shell.ended")]
    ShellEnded(Box<EventFrame<shell::Ended>>),
    #[serde(rename = "session.step.started")]
    StepStarted(Box<EventFrame<step::Started>>),
    #[serde(rename = "session.step.streamed")]
    StepStreamed(Box<EventFrame<step::Streamed>>),
    #[serde(rename = "session.step.ended")]
    StepEnded(Box<EventFrame<step::Ended>>),
    #[serde(rename = "session.step.failed")]
    StepFailed(Box<EventFrame<step::Failed>>),
    #[serde(rename = "session.text.started")]
    TextStarted(Box<EventFrame<text::Started>>),
    #[serde(rename = "session.text.delta")]
    TextDelta(Box<EventFrame<text::Delta>>),
    #[serde(rename = "session.text.ended")]
    TextEnded(Box<EventFrame<text::Ended>>),
    #[serde(rename = "session.reasoning.started")]
    ReasoningStarted(Box<EventFrame<reasoning::Started>>),
    #[serde(rename = "session.reasoning.delta")]
    ReasoningDelta(Box<EventFrame<reasoning::Delta>>),
    #[serde(rename = "session.reasoning.ended")]
    ReasoningEnded(Box<EventFrame<reasoning::Ended>>),
    #[serde(rename = "session.tool.input.started")]
    ToolInputStarted(Box<EventFrame<tool::input::Started>>),
    #[serde(rename = "session.tool.input.delta")]
    ToolInputDelta(Box<EventFrame<tool::input::Delta>>),
    #[serde(rename = "session.tool.input.ended")]
    ToolInputEnded(Box<EventFrame<tool::input::Ended>>),
    #[serde(rename = "session.tool.called")]
    ToolCalled(Box<EventFrame<tool::Called>>),
    #[serde(rename = "session.tool.progress")]
    ToolProgress(Box<EventFrame<tool::Progress>>),
    #[serde(rename = "session.tool.success")]
    ToolSuccess(Box<EventFrame<tool::Success>>),
    #[serde(rename = "session.tool.failed")]
    ToolFailed(Box<EventFrame<tool::Failed>>),
    #[serde(rename = "session.retry.scheduled")]
    RetryScheduled(Box<EventFrame<RetryScheduled>>),
    #[serde(rename = "session.compaction.started")]
    CompactionStarted(Box<EventFrame<compaction::Started>>),
    #[serde(rename = "session.compaction.delta")]
    CompactionDelta(Box<EventFrame<compaction::Delta>>),
    #[serde(rename = "session.compaction.ended")]
    CompactionEnded(Box<EventFrame<compaction::Ended>>),
    #[serde(rename = "session.compaction.failed")]
    CompactionFailed(Box<EventFrame<compaction::Failed>>),
    #[serde(rename = "session.guard.tripped")]
    GuardTripped(Box<EventFrame<guard::Tripped>>),
    #[serde(rename = "session.revert.staged")]
    RevertStaged(Box<EventFrame<revert_event::Staged>>),
    #[serde(rename = "session.revert.cleared")]
    RevertCleared(Box<EventFrame<revert_event::Cleared>>),
    #[serde(rename = "session.revert.committed")]
    RevertCommitted(Box<EventFrame<revert_event::Committed>>),
    #[serde(rename = "session.usage.recorded")]
    UsageRecorded(Box<EventFrame<UsageRecorded>>),
    #[serde(rename = "session.message.content.updated")]
    MessageContentUpdated(Box<EventFrame<MessageContentUpdated>>),
}

pub type Event = All;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assistant_terminal_diagnostics_remain_optional_and_round_trip() {
        let base = json!({
            "id": "msg_terminal",
            "agent": "build",
            "model": { "providerID": "openai", "id": "gpt-test" },
            "content": [],
            "time": { "created": 0 }
        });
        let decoded: session_message::Assistant = serde_json::from_value(base.clone()).unwrap();
        assert_eq!(serde_json::to_value(&decoded).unwrap(), base);

        let with_diag = json!({
            "id": "msg_terminal",
            "agent": "build",
            "model": { "providerID": "openai", "id": "gpt-test" },
            "content": [],
            "time": { "created": 0 },
            "finish": "content-filter",
            "rawFinish": "SAFETY",
            "providerState": { "promptFeedback": { "blockReason": "SAFETY" } }
        });
        let decoded_diag: session_message::Assistant =
            serde_json::from_value(with_diag.clone()).unwrap();
        let encoded = serde_json::to_value(&decoded_diag).unwrap();
        assert_eq!(encoded.get("finish"), Some(&json!("content-filter")));
        assert_eq!(encoded.get("rawFinish"), Some(&json!("SAFETY")));
        assert_eq!(
            encoded.get("providerState"),
            Some(&json!({ "promptFeedback": { "blockReason": "SAFETY" } }))
        );
    }

    #[test]
    fn failed_steps_only_override_assistant_finish_for_content_filters() {
        let input = json!({
            "sessionID": "ses_terminal",
            "assistantMessageID": "msg_terminal",
            "error": { "type": "provider.content-filter", "message": "Blocked" }
        });
        let decoded: step::Failed = serde_json::from_value(input.clone()).unwrap();
        assert_eq!(decoded.session_id.as_str(), "ses_terminal");
        assert_eq!(decoded.finish, None);

        let mut filtered = input.clone();
        filtered["finish"] = json!("content-filter");
        filtered["rawFinish"] = json!("SAFETY");
        let decoded_filtered: step::Failed = serde_json::from_value(filtered).unwrap();
        assert_eq!(decoded_filtered.finish, Some(step::ContentFilterFinish));
        assert_eq!(decoded_filtered.raw_finish.as_deref(), Some("SAFETY"));

        let mut invalid = input;
        invalid["finish"] = json!("stop");
        assert!(serde_json::from_value::<step::Failed>(invalid).is_err());
    }

    #[test]
    fn provider_compaction_context_is_optional_versioned_and_json_only() {
        let local = json!({
            "sessionID": "ses_context",
            "reason": "manual",
            "text": "summary",
            "recent": ""
        });
        let decoded_local: compaction::Ended = serde_json::from_value(local.clone()).unwrap();
        assert_eq!(serde_json::to_value(&decoded_local).unwrap(), local);

        let provider_context = json!({
            "version": 1,
            "provenance": {
                "providerID": "openai",
                "provider": "openai",
                "modelID": "deployment",
                "route": "responses",
                "protocol": "responses",
                "endpoint": "digest"
            },
            "messages": [{
                "role": "assistant",
                "content": [{ "type": "compaction", "provider": "openai", "encrypted": "opaque" }]
            }]
        });
        let with_ctx = json!({
            "sessionID": "ses_context",
            "reason": "manual",
            "text": "summary",
            "recent": "",
            "providerContext": provider_context
        });
        let decoded: compaction::Ended = serde_json::from_value(with_ctx.clone()).unwrap();
        assert_eq!(serde_json::to_value(&decoded).unwrap(), with_ctx);

        let mut bad_v2 = with_ctx;
        bad_v2["providerContext"]["version"] = json!(2);
        assert!(serde_json::from_value::<compaction::Ended>(bad_v2).is_err());
    }

    #[test]
    fn event_definitions_split_public_durable_and_ephemeral_cleanly() {
        let public = definitions();
        let durable = durable_definitions();
        let ephemeral = ephemeral_definitions();
        assert_eq!(public.len(), 53);
        assert_eq!(durable.len() + ephemeral.len(), public.len() + 2);
        assert!(event::durable_map(&durable).is_ok());
        assert!(event::latest(&public).is_ok());
    }
}
