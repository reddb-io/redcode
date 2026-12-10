//! 1:1 port of `packages/schema/src/session-guard.ts`.

use crate::schema::session_id::SessionID;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Guard {
    Stall,
    ToolTimeout,
    Loop,
    Steps,
    Aux,
    Orphan,
    Goal,
    Compaction,
    Budget,
    Intelligence,
    StopLoss,
}

pub const STOP_LOSS_DISMISSED: &str = "dismissed:";
pub const STOP_LOSS_PROGRESSED: &str = "outcome:progressed";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Warn,
    Correct,
    Stop,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub guard: Guard,
    pub action: Action,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    pub detail: String,
    pub at: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub guard: Guard,
    pub action: Action,
    pub count: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub summary: Vec<Summary>,
    pub recent: Vec<Entry>,
}
