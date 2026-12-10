//! 1:1 port of `packages/schema/src/task-context.ts`.

use crate::schema::session_goal;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalSummary {
    pub id: String,
    pub objective: String,
    pub criteria: Vec<String>,
    pub gates: Vec<String>,
    pub stop_after: session_goal::Scope,
    pub execute_plan: bool,
}

/// The shared objective actually delivered to a child, independent of execution accounting.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Info {
    pub version: String,
    pub goal: GoalSummary,
}
