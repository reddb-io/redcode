//! 1:1 port of `packages/util/src/delegation-activity.ts`.

use crate::util::delegation_label::delegation_label;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DelegationState {
    Running,
    Waiting,
    Done,
    Failed,
    Interrupted,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DelegationDriver {
    Codex,
    Claude,
    Redcode,
}

impl DelegationDriver {
    fn from_str(value: &str) -> Option<Self> {
        match value {
            "codex" => Some(Self::Codex),
            "claude" => Some(Self::Claude),
            "redcode" => Some(Self::Redcode),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Redcode => "redcode",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Claude => "Claude",
            Self::Redcode => "Redcode",
        }
    }
}

pub fn delegation_state_text(state: DelegationState) -> &'static str {
    match state {
        DelegationState::Running => "Running",
        DelegationState::Waiting => "Waiting",
        DelegationState::Done => "Done",
        DelegationState::Failed => "Failed",
        DelegationState::Interrupted => "Interrupted",
        DelegationState::Unknown => "Unknown",
    }
}

fn parse_state(value: Option<&str>) -> DelegationState {
    match value {
        Some("starting" | "running") => DelegationState::Running,
        Some("waiting") => DelegationState::Waiting,
        Some("completed") => DelegationState::Done,
        Some("error" | "failed") => DelegationState::Failed,
        Some("cancelled" | "interrupted") => DelegationState::Interrupted,
        _ => DelegationState::Unknown,
    }
}

fn decode_json(text: Option<&str>) -> Option<Value> {
    let text = text.filter(|s| !s.is_empty())?;
    serde_json::from_str(text).ok()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelegationSnapshot {
    pub driver: DelegationDriver,
    pub task_id: String,
    pub child_id: String,
    pub status: String,
}

/// Compact, safe to persist alongside the full result. A harness childID is not a native session ID.
pub fn delegation_snapshot(result: Option<&Value>) -> Option<DelegationSnapshot> {
    let obj = result?.as_object()?;
    let driver = DelegationDriver::from_str(obj.get("driver")?.as_str()?)?;
    let task_id = obj.get("taskID")?.as_str().filter(|s| !s.is_empty())?;
    let child_id = obj.get("childID")?.as_str().filter(|s| !s.is_empty())?;
    let status = obj.get("status")?.as_str()?;
    Some(DelegationSnapshot {
        driver,
        task_id: task_id.to_owned(),
        child_id: child_id.to_owned(),
        status: status.to_owned(),
    })
}

fn is_task_status_or_cancel_tool(tool: &str) -> bool {
    let tail = tool
        .strip_prefix("mcp__redcode__")
        .or_else(|| tool.strip_prefix("redcode/"))
        .unwrap_or(tool);
    matches!(tail, "redcode_task_status" | "redcode_task_cancel")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelegationActivity {
    pub title: String,
    pub status: DelegationState,
    pub task_id: Option<String>,
    pub session_id: Option<String>,
}

pub fn delegation_activity(
    tool: &str,
    input: &Map<String, Value>,
    status: Option<&str>,
    metadata: Option<&Map<String, Value>>,
    output: Option<&str>,
) -> Option<DelegationActivity> {
    let label = delegation_label(tool, Some(input));
    let update = if tool == "external_delegate" {
        matches!(
            input.get("action").and_then(Value::as_str),
            Some("status" | "cancel")
        )
    } else {
        is_task_status_or_cancel_tool(tool)
    };
    if label.is_none() && !update {
        return None;
    }

    let snapshot = if status == Some("completed") {
        delegation_snapshot(metadata.and_then(|m| m.get("delegation")))
            .or_else(|| delegation_snapshot(decode_json(output).as_ref()))
    } else {
        None
    };

    if update {
        let snap = snapshot.as_ref()?;
        if input.get("taskID").and_then(Value::as_str) != Some(snap.task_id.as_str()) {
            return None;
        }
    }

    if let (Some(snap), Some(_)) = (snapshot.as_ref(), label.as_ref()) {
        if input.get("driver").and_then(Value::as_str) != Some(snap.driver.as_str()) {
            return None;
        }
        if let Some(req_id) = input.get("requestID").and_then(Value::as_str)
            && req_id != snap.task_id
        {
            return None;
        }
    }

    let title = label.unwrap_or_else(|| snapshot.as_ref().unwrap().driver.label().to_owned());
    let observed = match snapshot.as_ref() {
        Some(snap) => parse_state(Some(&snap.status)),
        None => match status {
            Some("error") => DelegationState::Failed,
            Some("completed") => DelegationState::Unknown,
            _ => DelegationState::Running,
        },
    };
    let task_id = snapshot.as_ref().map(|s| s.task_id.clone());
    let session_id = snapshot.and_then(|s| {
        if s.driver == DelegationDriver::Redcode {
            Some(s.child_id)
        } else {
            None
        }
    });

    Some(DelegationActivity {
        title,
        status: observed,
        task_id,
        session_id,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelegationReceipt {
    pub key: String,
    pub title: String,
    pub status: DelegationState,
    pub session_id: Option<String>,
}

fn extract_delegated_task_result(text: &str) -> Option<&str> {
    let inner = text
        .strip_prefix("<delegated_task_result>")?
        .strip_suffix("</delegated_task_result>")?;
    Some(inner.trim())
}

/// A receipt in the parent's transcript is evidence of delivery, even after reconnect.
pub fn delegation_receipt(
    metadata: Option<&Map<String, Value>>,
    text: &str,
) -> Option<DelegationReceipt> {
    let meta = metadata?;
    if meta.get("source").and_then(Value::as_str) == Some("subagent")
        && let Some(child_id) = meta.get("childID").and_then(Value::as_str)
    {
        let status = parse_state(meta.get("state").and_then(Value::as_str));
        if !terminal(status) {
            return None;
        }
        let title = meta
            .get("agent")
            .and_then(Value::as_str)
            .unwrap_or("Redcode")
            .to_owned();
        return Some(DelegationReceipt {
            key: child_id.to_owned(),
            title,
            status,
            session_id: Some(child_id.to_owned()),
        });
    }

    if meta.get("source").and_then(Value::as_str) != Some("external-delegation") {
        return None;
    }
    let meta_task_id = meta.get("taskID").and_then(Value::as_str)?;
    let snapshot = delegation_snapshot(meta.get("delegation")).or_else(|| {
        delegation_snapshot(decode_json(extract_delegated_task_result(text)).as_ref())
    })?;
    if snapshot.task_id != meta_task_id {
        return None;
    }
    let status = parse_state(Some(&snapshot.status));
    if !terminal(status) {
        return None;
    }
    Some(DelegationReceipt {
        key: format!("external:{}", snapshot.task_id),
        title: snapshot.driver.label().to_owned(),
        status,
        session_id: if snapshot.driver == DelegationDriver::Redcode {
            Some(snapshot.child_id)
        } else {
            None
        },
    })
}

pub fn terminal(status: DelegationState) -> bool {
    matches!(
        status,
        DelegationState::Done | DelegationState::Failed | DelegationState::Interrupted
    )
}

pub fn live_child_state(
    pending_request: bool,
    running: bool,
    outcome: Option<&str>,
) -> Option<DelegationState> {
    if pending_request {
        return Some(DelegationState::Waiting);
    }
    if running {
        return Some(DelegationState::Running);
    }
    match outcome {
        Some("succeeded") => Some(DelegationState::Done),
        Some("failed") => Some(DelegationState::Failed),
        Some("interrupted") => Some(DelegationState::Interrupted),
        _ => None,
    }
}

pub fn native_delegation_state(call: &str, metadata: &Map<String, Value>) -> DelegationState {
    if call == "error" {
        return DelegationState::Failed;
    }
    if call != "completed" {
        return DelegationState::Running;
    }
    match metadata.get("status").and_then(Value::as_str) {
        Some(status) => parse_state(Some(status)),
        None => DelegationState::Done,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn obj(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn a_siblings_approval_does_not_change_the_outcome_of_the_completed_child() {
        assert_eq!(
            live_child_state(true, true, None),
            Some(DelegationState::Waiting)
        );
        assert_eq!(
            live_child_state(false, false, Some("succeeded")),
            Some(DelegationState::Done)
        );
        assert_eq!(live_child_state(false, false, None), None);
    }

    #[test]
    fn an_unknown_launch_result_or_unrelated_receipt_cannot_confirm_completion() {
        let launch = obj(json!({ "action": "delegate", "driver": "codex", "task": "Review API" }));
        let empty = Map::new();
        assert_eq!(
            delegation_activity(
                "external_delegate",
                &launch,
                Some("completed"),
                Some(&empty),
                Some("invalid")
            )
            .map(|a| a.status),
            Some(DelegationState::Unknown)
        );

        let delegation =
            json!({ "driver": "codex", "taskID": "a", "childID": "harness-A", "status": "completed" });
        let mismatched_receipt = obj(json!({
            "source": "external-delegation",
            "taskID": "b",
            "delegation": delegation,
        }));
        assert_eq!(delegation_receipt(Some(&mismatched_receipt), ""), None);

        let running_subagent = obj(json!({
            "source": "subagent",
            "childID": "a",
            "state": "running",
        }));
        assert_eq!(delegation_receipt(Some(&running_subagent), ""), None);

        let mismatched_req = obj(json!({
            "action": "delegate",
            "driver": "codex",
            "task": "Review API",
            "requestID": "b",
        }));
        let meta_with_del = obj(json!({ "delegation": delegation }));
        assert_eq!(
            delegation_activity(
                "redcode_delegate_task",
                &mismatched_req,
                Some("completed"),
                Some(&meta_with_del),
                None,
            ),
            None
        );

        let cancel_mismatch = obj(json!({ "action": "cancel", "taskID": "b" }));
        assert_eq!(
            delegation_activity(
                "external_delegate",
                &cancel_mismatch,
                Some("completed"),
                Some(&meta_with_del),
                None,
            ),
            None
        );

        let redcode_launch = obj(json!({ "driver": "redcode", "task": "Review" }));
        let redcode_meta = obj(json!({
            "delegation": {
                "driver": "redcode",
                "taskID": "a",
                "childID": "ses_a",
                "status": "completed",
            }
        }));
        assert_eq!(
            delegation_activity(
                "redcode_delegate_task",
                &redcode_launch,
                Some("completed"),
                Some(&redcode_meta),
                None,
            )
            .and_then(|a| a.session_id)
            .as_deref(),
            Some("ses_a")
        );
    }
}
