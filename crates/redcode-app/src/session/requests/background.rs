//! 1:1 port of `packages/app/src/session/requests/background.ts`.

use crate::schema::session::Info as SessionInfo;
use crate::schema::session_message::{Assistant, AssistantContent, Info as SessionMessageInfo, ToolState};
use crate::schema::shell::{Info as ShellInfo, Status as ShellStatus};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionRunStatus {
    Idle,
    Running,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum BackgroundTask {
    Subagent {
        id: String,
        label: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        agent: Option<String>,
    },
    Shell {
        id: String,
        label: String,
    },
}

impl BackgroundTask {
    pub fn id(&self) -> &str {
        match self {
            Self::Subagent { id, .. } | Self::Shell { id, .. } => id,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockingTaskKind {
    Shell,
    Subagent,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockingTask {
    #[serde(rename = "type")]
    pub kind: BlockingTaskKind,
    #[serde(rename = "partID")]
    pub part_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionBackground {
    pub blocking: Vec<BlockingTask>,
    pub tasks: Vec<BackgroundTask>,
}

pub struct SessionBackgroundInput<'a, FS>
where
    FS: Fn(&str) -> SessionRunStatus,
{
    pub session_id: Option<&'a str>,
    pub messages: &'a [SessionMessageInfo],
    pub sessions: &'a [SessionInfo],
    pub status: FS,
    pub shells: &'a [ShellInfo],
}

pub fn create_session_background<FS>(input: SessionBackgroundInput<'_, FS>) -> SessionBackground
where
    FS: Fn(&str) -> SessionRunStatus,
{
    let mut completed: HashSet<String> = HashSet::new();
    let mut subagents: Vec<BackgroundTask> = Vec::new();
    let mut shell_entries: Vec<(String, BackgroundTask)> = Vec::new();
    let mut latest_open_assistant: Option<&Assistant> = None;

    if input.session_id.is_some() {
        for message in input.messages {
            match message {
                SessionMessageInfo::Synthetic(synthetic) => {
                    if let Some(meta) = &synthetic.metadata {
                        let source = meta.get("source").and_then(Value::as_str);
                        if source == Some("subagent")
                            && let Some(child_id) = meta.get("childID").and_then(Value::as_str)
                        {
                            completed.insert(child_id.to_string());
                        }
                        if source == Some("shell") {
                            if let Some(shell_id) = meta.get("shellID").and_then(Value::as_str) {
                                completed.insert(shell_id.to_string());
                            }
                            if let Some(job_id) = meta.get("jobID").and_then(Value::as_str) {
                                completed.insert(job_id.to_string());
                            }
                        }
                    }
                }
                SessionMessageInfo::Assistant(assistant) => {
                    for part in &assistant.content {
                        let AssistantContent::Tool(tool) = part else {
                            continue;
                        };
                        if tool.name != "subagent" && tool.name != "shell" {
                            continue;
                        }
                        let ToolState::Completed(state) = &tool.state else {
                            continue;
                        };
                        let Some(meta) = &state.metadata else {
                            continue;
                        };
                        if meta.get("status").and_then(Value::as_str) != Some("running") {
                            continue;
                        }

                        if tool.name == "subagent" {
                            let Some(session_id) = meta.get("sessionID").and_then(Value::as_str)
                            else {
                                continue;
                            };
                            let label = state
                                .input
                                .get("description")
                                .and_then(Value::as_str)
                                .unwrap_or(session_id)
                                .to_string();
                            let agent = state
                                .input
                                .get("agent")
                                .and_then(Value::as_str)
                                .map(str::to_string);
                            subagents.push(BackgroundTask::Subagent {
                                id: session_id.to_string(),
                                label,
                                agent,
                            });
                            continue;
                        }

                        let shell_id = meta
                            .get("shellID")
                            .and_then(Value::as_str)
                            .unwrap_or(&tool.id)
                            .to_string();
                        let command = state
                            .input
                            .get("command")
                            .and_then(Value::as_str)
                            .unwrap_or(&tool.id)
                            .to_string();
                        shell_entries.push((
                            tool.id.clone(),
                            BackgroundTask::Shell {
                                id: shell_id,
                                label: command,
                            },
                        ));
                    }

                    if assistant.time.completed.is_none() {
                        latest_open_assistant = Some(assistant);
                    }
                }
                _ => {}
            }
        }
    }

    let history_subagents: Vec<BackgroundTask> = subagents
        .into_iter()
        .filter(|task| !completed.contains(task.id()))
        .collect();
    let history_shells: Vec<BackgroundTask> = shell_entries
        .into_iter()
        .filter(|(part_id, task)| !completed.contains(part_id) && !completed.contains(task.id()))
        .map(|(_, task)| task)
        .collect();

    let blocking: Vec<BlockingTask> = latest_open_assistant
        .map(|assistant| {
            assistant
                .content
                .iter()
                .filter_map(|part| {
                    let AssistantContent::Tool(tool) = part else {
                        return None;
                    };
                    let ToolState::Running(state) = &tool.state else {
                        return None;
                    };
                    let kind = match tool.name.as_str() {
                        "shell" => BlockingTaskKind::Shell,
                        "subagent" => BlockingTaskKind::Subagent,
                        _ => return None,
                    };
                    let id = match kind {
                        BlockingTaskKind::Shell => state
                            .metadata
                            .get("shellID")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        BlockingTaskKind::Subagent => state
                            .metadata
                            .get("sessionID")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                    };
                    let label = match kind {
                        BlockingTaskKind::Shell => state
                            .input
                            .get("command")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        BlockingTaskKind::Subagent => state
                            .input
                            .get("description")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                    };
                    let agent = match kind {
                        BlockingTaskKind::Subagent => state
                            .input
                            .get("agent")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        BlockingTaskKind::Shell => None,
                    };
                    Some(BlockingTask {
                        kind,
                        part_id: tool.id.clone(),
                        id,
                        label,
                        agent,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let Some(id) = input.session_id.filter(|s| !s.is_empty()) else {
        return SessionBackground {
            blocking,
            tasks: Vec::new(),
        };
    };

    let active_subagents: Vec<BackgroundTask> = input
        .sessions
        .iter()
        .filter_map(|info| {
            if info.parent_id.as_ref().map(|p| p.as_str()) != Some(id) {
                return None;
            }
            if (input.status)(info.id.as_str()) == SessionRunStatus::Idle {
                return None;
            }
            let is_blocking = blocking.iter().any(|item| {
                item.kind == BlockingTaskKind::Subagent
                    && (item.id.as_deref() == Some(info.id.as_str())
                        || item
                            .label
                            .as_deref()
                            .filter(|l| !l.is_empty())
                            .is_some_and(|l| info.title.as_deref() == Some(l)))
            });
            if is_blocking {
                return None;
            }
            Some(BackgroundTask::Subagent {
                id: info.id.as_str().to_string(),
                label: info
                    .title
                    .clone()
                    .unwrap_or_else(|| info.id.as_str().to_string()),
                agent: None,
            })
        })
        .collect();

    let running_shells: Vec<BackgroundTask> = input
        .shells
        .iter()
        .filter_map(|shell| {
            if shell.status != ShellStatus::Running
                || shell.metadata.get("sessionID").and_then(Value::as_str) != Some(id)
            {
                return None;
            }
            let is_blocking = blocking.iter().any(|item| {
                item.kind == BlockingTaskKind::Shell
                    && (item.id.as_deref() == Some(shell.id.as_str())
                        || item
                            .label
                            .as_deref()
                            .filter(|l| !l.is_empty())
                            .is_some_and(|l| shell.command == l))
            });
            if is_blocking {
                return None;
            }
            Some(BackgroundTask::Shell {
                id: shell.id.as_str().to_string(),
                label: shell.command.clone(),
            })
        })
        .collect();

    // Preserve Map insertion order while deduplicating by task id (later overwrites earlier in JS Map).
    let mut order: Vec<String> = Vec::new();
    let mut by_id: HashMap<String, BackgroundTask> = HashMap::new();
    for task in history_subagents
        .into_iter()
        .chain(active_subagents)
        .chain(history_shells)
        .chain(running_shells)
    {
        let key = task.id().to_string();
        if !by_id.contains_key(&key) {
            order.push(key.clone());
        }
        by_id.insert(key, task);
    }

    let tasks = order
        .into_iter()
        .filter_map(|k| by_id.remove(&k))
        .collect();

    SessionBackground { blocking, tasks }
}
