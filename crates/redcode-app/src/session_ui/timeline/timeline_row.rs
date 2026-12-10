//! 1:1 port of `packages/session-ui/src/timeline/timeline-row.ts`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartRef {
    #[serde(rename = "messageID")]
    pub message_id: String,
    #[serde(rename = "partID")]
    pub part_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum PartGroup {
    Part { key: String, r#ref: PartRef },
    Context { key: String, refs: Vec<PartRef> },
    File { key: String, refs: Vec<PartRef> },
    Read { key: String, refs: Vec<PartRef> },
}

impl PartGroup {
    pub fn key(&self) -> &str {
        match self {
            Self::Part { key, .. }
            | Self::Context { key, .. }
            | Self::File { key, .. }
            | Self::Read { key, .. } => key,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::Part { .. } => "part",
            Self::Context { .. } => "context",
            Self::File { .. } => "file",
            Self::Read { .. } => "read",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AssistantPartSpacing {
    Tool,
    Content,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "_tag")]
pub enum TimelineRow {
    TurnGap {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
    },
    UserMessage {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
    },
    Shell {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
        #[serde(rename = "messageID")]
        message_id: String,
    },
    Notice {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
        #[serde(rename = "messageID")]
        message_id: String,
    },
    TurnDivider {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
    },
    AssistantPart {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
        group: PartGroup,
        #[serde(rename = "previousAssistantPart")]
        previous_assistant_part: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        spacing: Option<AssistantPartSpacing>,
    },
    Thinking {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
        r#ref: PartRef,
    },
    Error {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
        text: String,
    },
    Retry {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
    },
    /// The "Worked for 12m 44s" disclosure that opens and closes a turn's steps.
    TurnSummary {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
    },
    /// The end-of-turn card listing the files the turn edited.
    TurnChanges {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
    },
    /// A compaction the server has admitted but not started.
    CompactionQueued {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
        #[serde(rename = "inboxID")]
        inbox_id: String,
    },
}

impl TimelineRow {
    pub fn user_message_id(&self) -> &str {
        match self {
            Self::TurnGap { user_message_id }
            | Self::UserMessage { user_message_id }
            | Self::Shell { user_message_id, .. }
            | Self::Notice { user_message_id, .. }
            | Self::TurnDivider { user_message_id }
            | Self::AssistantPart { user_message_id, .. }
            | Self::Thinking { user_message_id, .. }
            | Self::Error { user_message_id, .. }
            | Self::Retry { user_message_id }
            | Self::TurnSummary { user_message_id }
            | Self::TurnChanges { user_message_id }
            | Self::CompactionQueued { user_message_id, .. } => user_message_id,
        }
    }
}

pub fn key(row: &TimelineRow) -> String {
    match row {
        TimelineRow::TurnGap { user_message_id } => format!("turn-gap:{user_message_id}"),
        TimelineRow::UserMessage { user_message_id } => {
            format!("user-message:{user_message_id}")
        }
        TimelineRow::Shell { message_id, .. } => format!("shell:{message_id}"),
        TimelineRow::Notice { message_id, .. } => format!("notice:{message_id}"),
        TimelineRow::TurnDivider { user_message_id } => {
            format!("turn-divider:{user_message_id}")
        }
        TimelineRow::AssistantPart { group, .. } => {
            format!("assistant-part:{}:{}", group.kind(), group.key())
        }
        TimelineRow::Thinking { user_message_id, .. } => format!("thinking:{user_message_id}"),
        TimelineRow::Error { user_message_id, .. } => format!("error:{user_message_id}"),
        TimelineRow::Retry { user_message_id } => format!("retry:{user_message_id}"),
        TimelineRow::TurnSummary { user_message_id } => {
            format!("turn-summary:{user_message_id}")
        }
        TimelineRow::TurnChanges { user_message_id } => {
            format!("turn-changes:{user_message_id}")
        }
        TimelineRow::CompactionQueued { inbox_id, .. } => {
            format!("compaction-queued:{inbox_id}")
        }
    }
}

pub fn equals(a: &TimelineRow, b: &TimelineRow) -> bool {
    a == b
}

pub type TimelineRowMap = TimelineRow;
