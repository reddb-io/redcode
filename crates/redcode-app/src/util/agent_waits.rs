//! 1:1 port of `packages/util/src/agent-waits.ts`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentWaitKind {
    Monitor,
    Agent,
    Task,
}

/// A wait that is evidenced by an active tool call, not inferred from elapsed time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentWait {
    pub id: String,
    #[serde(rename = "partID")]
    pub part_id: String,
    pub kind: AgentWaitKind,
    pub target: Option<String>,
    pub since: f64,
}

#[derive(Clone, Debug, Default)]
pub struct WaitMessageTime {
    pub completed: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct WaitPart {
    pub r#type: String,
    pub id: Option<String>,
    pub name: Option<String>,
    pub state: Option<Value>,
    pub time: Option<Value>,
}

#[derive(Clone, Debug, Default)]
pub struct WaitMessage {
    pub r#type: String,
    pub id: String,
    pub time: WaitMessageTime,
    pub content: Vec<WaitPart>,
}

/// No arbitrary tool arguments or URLs are surfaced in a status line.
fn identifier(value: Option<&Value>) -> Option<String> {
    let s = value?.as_str()?;
    let len = s.len();
    if (1..=80).contains(&len)
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
    {
        Some(s.to_owned())
    } else {
        None
    }
}

pub fn agent_waits(messages: &[WaitMessage]) -> Vec<AgentWait> {
    let mut out = Vec::new();
    for message in messages {
        if message.r#type != "assistant" || message.time.completed.is_some() {
            continue;
        }
        for part in &message.content {
            if part.r#type != "tool" {
                continue;
            }
            let Some(part_id) = part.id.as_deref().filter(|id| !id.is_empty()) else {
                continue;
            };
            let Some(time) = part.time.as_ref().and_then(Value::as_object) else {
                continue;
            };
            let Some(state) = part.state.as_ref().and_then(Value::as_object) else {
                continue;
            };
            if state.get("status").and_then(Value::as_str) != Some("running") {
                continue;
            }
            let since = time
                .get("ran")
                .and_then(Value::as_f64)
                .or_else(|| time.get("created").and_then(Value::as_f64));
            let Some(since) = since.filter(|v| v.is_finite()) else {
                continue;
            };
            let Some(args) = state.get("input").and_then(Value::as_object) else {
                continue;
            };
            let id = format!("{}:{part_id}", message.id);
            match part.name.as_deref() {
                Some("monitor") if args.get("action").and_then(Value::as_str) == Some("wait") => {
                    out.push(AgentWait {
                        id,
                        part_id: part_id.to_owned(),
                        kind: AgentWaitKind::Monitor,
                        target: identifier(args.get("id")),
                        since,
                    });
                }
                Some("subagent")
                    if args.get("background").and_then(Value::as_bool) != Some(true) =>
                {
                    out.push(AgentWait {
                        id,
                        part_id: part_id.to_owned(),
                        kind: AgentWaitKind::Agent,
                        target: identifier(args.get("agent")),
                        since,
                    });
                }
                Some("redcode_background_wait") => {
                    out.push(AgentWait {
                        id,
                        part_id: part_id.to_owned(),
                        kind: AgentWaitKind::Task,
                        target: identifier(args.get("taskID")),
                        since,
                    });
                }
                _ => {}
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tool(id: &str, name: &str, input: Value, status: &str) -> WaitPart {
        WaitPart {
            r#type: "tool".into(),
            id: Some(id.into()),
            name: Some(name.into()),
            state: Some(json!({ "status": status, "input": input })),
            time: Some(json!({ "created": 10, "ran": 20 })),
        }
    }

    fn assistant(content: Vec<WaitPart>, completed: Option<f64>) -> WaitMessage {
        WaitMessage {
            r#type: "assistant".into(),
            id: "message".into(),
            time: WaitMessageTime { completed },
            content,
        }
    }

    #[test]
    fn reports_concurrent_explicit_waits_with_their_operation_and_actual_start() {
        let waits = agent_waits(&[assistant(
            vec![
                tool("a", "monitor", json!({ "action": "wait", "id": "mon_123" }), "running"),
                tool("b", "subagent", json!({ "agent": "reviewer" }), "running"),
                tool(
                    "c",
                    "redcode_background_wait",
                    json!({ "taskID": "task_123" }),
                    "running",
                ),
            ],
            None,
        )]);
        assert_eq!(
            waits,
            vec![
                AgentWait {
                    id: "message:a".into(),
                    part_id: "a".into(),
                    kind: AgentWaitKind::Monitor,
                    target: Some("mon_123".into()),
                    since: 20.0,
                },
                AgentWait {
                    id: "message:b".into(),
                    part_id: "b".into(),
                    kind: AgentWaitKind::Agent,
                    target: Some("reviewer".into()),
                    since: 20.0,
                },
                AgentWait {
                    id: "message:c".into(),
                    part_id: "c".into(),
                    kind: AgentWaitKind::Task,
                    target: Some("task_123".into()),
                    since: 20.0,
                },
            ]
        );
    }

    #[test]
    fn does_not_infer_waits_from_completed_background_or_unrelated_work_or_expose_arbitrary_inputs()
    {
        let waits = agent_waits(&[
            assistant(
                vec![tool(
                    "old",
                    "monitor",
                    json!({ "action": "wait", "id": "mon_old" }),
                    "running",
                )],
                Some(30.0),
            ),
            assistant(
                vec![
                    tool("done", "monitor", json!({ "action": "wait" }), "completed"),
                    tool("probe", "monitor", json!({ "action": "probe" }), "running"),
                    tool(
                        "background",
                        "subagent",
                        json!({ "agent": "worker", "background": true }),
                        "running",
                    ),
                    tool("shell", "shell", json!({ "command": "sleep 60" }), "running"),
                    tool(
                        "private",
                        "monitor",
                        json!({ "action": "wait", "id": "token=secret" }),
                        "running",
                    ),
                ],
                None,
            ),
        ]);
        assert_eq!(
            waits,
            vec![AgentWait {
                id: "message:private".into(),
                part_id: "private".into(),
                kind: AgentWaitKind::Monitor,
                target: None,
                since: 20.0,
            }]
        );
    }
}
