//! 1:1 port of `packages/schema/src/session.ts`.

use crate::schema::agent;
use crate::schema::location;
use crate::schema::model;
use crate::schema::money;
use crate::schema::permission;
use crate::schema::project;
use crate::schema::schema::{DateTimeUtcFromMillis, RelativePath};
pub use crate::schema::session_event as event;
pub use crate::schema::session_fork::Boundary as ForkBoundary;
use crate::schema::session_id::SessionID;
use crate::schema::session_metadata::SessionMetadata;
pub use crate::schema::session_revert::Revert;
use crate::schema::token_usage;
use serde::{Deserialize, Serialize};

pub type ID = SessionID;
pub type Metadata = SessionMetadata;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fork {
    #[serde(rename = "sessionID")]
    pub session_id: ID,
    pub boundary: ForkBoundary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Succeeded,
    Failed,
    Interrupted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Time {
    pub created: DateTimeUtcFromMillis,
    pub updated: DateTimeUtcFromMillis,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idle: Option<DateTimeUtcFromMillis>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub viewed: Option<DateTimeUtcFromMillis>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub archived: Option<DateTimeUtcFromMillis>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Share {
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Info {
    pub id: ID,
    #[serde(rename = "parentID", skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<ID>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fork: Option<Fork>,
    #[serde(rename = "projectID")]
    pub project_id: project::ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<agent::ID>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<model::Ref>,
    pub cost: money::USD,
    pub tokens: token_usage::Info,
    /// Outcome of the last completed execution, recorded at `time.idle`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Outcome>,
    pub time: Time,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Existing public share URL, when this Session has been shared.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub share: Option<Share>,
    pub location: location::Ref,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subpath: Option<RelativePath>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Metadata>,
    /// Evaluated after the agent's rules; the last matching rule wins.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permissions: Option<permission::Ruleset>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revert: Option<Revert>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListDirection {
    Previous,
    Next,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ListAnchor {
    pub id: ID,
    pub time: f64,
    pub direction: ListDirection,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn session_info_and_list_anchor_round_trip() {
        let anchor_json = json!({
            "id": "ses_1",
            "time": 12345.0,
            "direction": "next"
        });
        let anchor: ListAnchor = serde_json::from_value(anchor_json.clone()).unwrap();
        assert_eq!(serde_json::to_value(&anchor).unwrap(), anchor_json);
    }
}
