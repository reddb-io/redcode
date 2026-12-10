//! 1:1 port of `packages/schema/src/subagent-review.ts`.

use crate::schema::schema::PositiveInt;
use crate::schema::task_context;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The child session metadata key holding the brief a subagent was launched under.
pub const METADATA_KEY: &str = "subagentBrief";

/// The session message metadata key a stop-loss notice keeps its checkpoint under.
pub const STOP_LOSS_KEY: &str = "stopLoss";

/// Checkpoints kept in the metadata; older ones stay in the transcript.
pub const CHECKPOINT_LIMIT: usize = 20;

/// How the brief was judged before the subagent started; `skipped` when nobody reviewed it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BriefVerdict {
    Verified,
    Inconclusive,
    NeedsRevision,
    Unverified,
    Skipped,
}

/// How a subagent's result was judged against its brief before it reached the parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Verified,
    Inconclusive,
    NeedsRevision,
    Unverified,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Result {
    pub decision: Decision,
    /// S1's issue ids and the ids of blocking mechanical findings, without repeats.
    pub issues: Vec<String>,
    /// Whether the subagent had its one repair round before this verdict.
    pub repaired: bool,
    #[serde(rename = "evaluationID", skip_serializing_if = "Option::is_none")]
    pub evaluation_id: Option<String>,
    /// Why S1 gave no verdict, when it could not be reached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<String>,
    pub at: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckpointAction {
    Steer,
    AskUser,
    Stop,
}

/// A stop-loss checkpoint that acted: the line surfaces show, such as `S1 · no progress for 9 steps`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Checkpoint {
    pub action: CheckpointAction,
    pub line: String,
    pub at: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompletionStatus {
    Completed,
    Error,
    Cancelled,
}

/// Latest terminal job outcome, distinct from the Session execution and semantic review.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Completion {
    #[serde(rename = "promptID")]
    pub prompt_id: String,
    pub status: CompletionStatus,
    pub at: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BriefTask {
    pub id: String,
    pub revision: PositiveInt,
    pub fingerprint: String,
    #[serde(rename = "promptID")]
    pub prompt_id: String,
    pub assigned: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<task_context::Info>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Brief {
    pub prompt: String,
    pub agent: String,
    pub scope: Vec<String>,
    pub criteria: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub return_format: Option<String>,
    /// Whether the subagent may change files or run commands.
    pub write_capable: bool,
    #[serde(rename = "parentSessionID")]
    pub parent_session_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<BriefTask>,
    pub verdict: BriefVerdict,
    pub issues: Vec<String>,
    #[serde(rename = "evaluationID", skip_serializing_if = "Option::is_none")]
    pub evaluation_id: Option<String>,
    pub created: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Result>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completion: Option<Completion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checkpoints: Option<Vec<Checkpoint>>,
}

pub type Stored = Value;

/// The one-character badge each verdict is shown with.
pub const fn symbol(decision: Decision) -> &'static str {
    match decision {
        Decision::Verified => "✓",
        Decision::Inconclusive => "?",
        Decision::NeedsRevision => "!",
        Decision::Unverified => "~",
    }
}

pub const fn label(decision: Decision) -> &'static str {
    match decision {
        Decision::Verified => "verified",
        Decision::Inconclusive => "inconclusive",
        Decision::NeedsRevision => "needs revision",
        Decision::Unverified => "unverified",
    }
}

/// The brief kept on a session's metadata; `None` when there is none or it is malformed.
pub fn read(metadata: Option<&Map<String, Value>>) -> Option<Brief> {
    let raw = metadata?.get(METADATA_KEY)?;
    serde_json::from_value::<Brief>(raw.clone()).ok()
}

/// The session metadata with `brief` recorded, keeping every other key.
pub fn write(metadata: Option<&Map<String, Value>>, brief: &Brief) -> Map<String, Value> {
    let mut out = metadata.cloned().unwrap_or_default();
    if let Ok(encoded) = serde_json::to_value(brief) {
        out.insert(METADATA_KEY.to_string(), encoded);
    }
    out
}

/// Whether the parent reviews the subagent's result against its brief.
pub fn supervised(brief: Option<&Brief>) -> bool {
    let Some(brief) = brief else {
        return false;
    };
    brief.verdict != BriefVerdict::Skipped
        && (!brief.scope.is_empty()
            || !brief.criteria.is_empty()
            || brief
                .return_format
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()))
}

#[derive(Deserialize)]
struct NoticePayload {
    action: CheckpointAction,
    line: String,
}

/// The checkpoint a stop-loss notice on a message carries; `None` for any other message.
pub fn checkpoint(metadata: Option<&Map<String, Value>>, at: f64) -> Option<Checkpoint> {
    let raw = metadata?.get(STOP_LOSS_KEY)?;
    let notice: NoticePayload = serde_json::from_value(raw.clone()).ok()?;
    Some(Checkpoint {
        action: notice.action,
        line: notice.line,
        at,
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CheckpointState {
    InScope,
    Corrected { line: String },
    Stopped { line: String },
}

/// Where the latest checkpoint left the subagent: nothing acted, a hint was sent, or it was stopped.
pub fn checkpoint_state(list: &[Checkpoint]) -> CheckpointState {
    let Some(last) = list.last() else {
        return CheckpointState::InScope;
    };
    if last.action == CheckpointAction::Steer {
        CheckpointState::Corrected {
            line: last.line.clone(),
        }
    } else {
        CheckpointState::Stopped {
            line: last.line.clone(),
        }
    }
}

#[derive(Deserialize)]
struct ReviewPayload {
    decision: Decision,
}

/// The verdict on a subagent's latest result: the one its task call returned, else the one kept in
/// the child's brief.
pub fn decision(
    task: Option<&Map<String, Value>>,
    child: Option<&Map<String, Value>>,
) -> Option<Decision> {
    if let Some(raw) = task.and_then(|t| t.get("review"))
        && let Ok(review) = serde_json::from_value::<ReviewPayload>(raw.clone())
    {
        return Some(review.decision);
    }
    read(child)?.result.map(|r| r.decision)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn brief_read_write_supervision_checkpoints_and_decision() {
        let brief = Brief {
            prompt: "audit auth".to_string(),
            agent: "research".to_string(),
            scope: vec!["src/auth".to_string()],
            criteria: Vec::new(),
            return_format: None,
            write_capable: false,
            parent_session_id: "ses_parent".to_string(),
            task: None,
            verdict: BriefVerdict::Verified,
            issues: Vec::new(),
            evaluation_id: None,
            created: 100.0,
            result: Some(Result {
                decision: Decision::Verified,
                issues: Vec::new(),
                repaired: false,
                evaluation_id: None,
                unavailable: None,
                at: 200.0,
            }),
            completion: None,
            checkpoints: None,
        };
        assert!(supervised(Some(&brief)));
        assert_eq!(symbol(Decision::Verified), "✓");
        assert_eq!(label(Decision::NeedsRevision), "needs revision");

        let meta = write(None, &brief);
        assert_eq!(read(Some(&meta)), Some(brief));
        assert_eq!(decision(None, Some(&meta)), Some(Decision::Verified));

        let mut task_meta = Map::new();
        task_meta.insert("review".to_string(), json!({ "decision": "needs_revision" }));
        assert_eq!(
            decision(Some(&task_meta), Some(&meta)),
            Some(Decision::NeedsRevision)
        );

        let mut msg_meta = Map::new();
        msg_meta.insert(
            STOP_LOSS_KEY.to_string(),
            json!({ "action": "steer", "line": "S1 · drifted" }),
        );
        let cp = checkpoint(Some(&msg_meta), 300.0).unwrap();
        assert_eq!(
            checkpoint_state(&[cp]),
            CheckpointState::Corrected {
                line: "S1 · drifted".to_string()
            }
        );
        assert_eq!(checkpoint_state(&[]), CheckpointState::InScope);
    }
}
