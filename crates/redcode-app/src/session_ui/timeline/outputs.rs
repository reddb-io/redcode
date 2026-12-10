//! 1:1 port of `packages/session-ui/src/timeline/outputs.ts`.

use crate::schema::session_message::{AssistantContent, AssistantTool, Info, ToolState};
use crate::session_ui::message::current_tool_state::{
    current_tool_failed, current_tool_input, current_tool_metadata, current_tool_output,
};
use crate::session_ui::timeline::turn::{
    FileChange, StepKind, edited_files, step_kind, tool_paths,
};
use crate::util::delegation_activity::{
    DelegationState, delegation_activity, delegation_receipt, native_delegation_state,
};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::sync::LazyLock;

pub type SubagentStatus = DelegationState;

/// One subagent the session started, by its child session when the call recorded one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentOutput {
    /// The child session, absent while the call is still being written.
    #[serde(rename = "sessionID", skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    /// The agent the call asked for, such as `explore`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// The call's description, the subagent's task in a few words.
    pub title: String,
    pub status: SubagentStatus,
    #[serde(rename = "taskID", skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivered: Option<bool>,
}

/// A web page the session fetched, or a search it ran with how many results came back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum WebSource {
    Fetch { url: String, failed: bool },
    Search {
        query: String,
        results: usize,
        failed: bool,
    },
}

/// A design the session published for review.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignOutput {
    pub id: String,
    pub title: String,
}

/// What a session produced and drew on, for the session's Outputs / Subagents / Sources card.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionOutputs {
    /// Files the session created or changed, largest change first.
    pub files: Vec<FileChange>,
    pub designs: Vec<DesignOutput>,
    pub subagents: Vec<SubagentOutput>,
    pub web: Vec<WebSource>,
    /// Distinct files the session read.
    pub files_read: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionOutputCounts {
    pub outputs: usize,
    pub subagents: usize,
    pub sources: usize,
}

static HEADING_RESULT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^## \[[^\]]*\]\([^)]+\)").unwrap());
static BARE_URL_RESULT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^https?://\S+$").unwrap());

fn tool_status_str(state: &ToolState) -> &'static str {
    match state {
        ToolState::Streaming(_) => "streaming",
        ToolState::Running(_) => "running",
        ToolState::Completed(_) => "completed",
        ToolState::Error(_) => "error",
    }
}

fn upsert_ordered<V>(entries: &mut Vec<(String, V)>, key: String, value: V) {
    if let Some((_, existing)) = entries.iter_mut().find(|(k, _)| k == &key) {
        *existing = value;
    } else {
        entries.push((key, value));
    }
}

fn move_to_end<V>(entries: &mut Vec<(String, V)>, key: String, value: V) {
    if let Some(pos) = entries.iter().position(|(k, _)| k == &key) {
        entries.remove(pos);
    }
    entries.push((key, value));
}

fn find_ordered<'a, V>(entries: &'a [(String, V)], key: &str) -> Option<&'a V> {
    entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// Folds a session's projected messages into its outputs, subagents and sources. Repeated calls on
/// one subagent, page, search or design collapse into one entry that keeps the latest status.
pub fn session_outputs(messages: &[Info]) -> SessionOutputs {
    let mut tools: Vec<AssistantTool> = Vec::new();
    let mut subagents: Vec<(String, SubagentOutput)> = Vec::new();
    let mut web: Vec<(String, WebSource)> = Vec::new();
    let mut designs: Vec<(String, DesignOutput)> = Vec::new();
    let mut read: HashSet<String> = HashSet::new();

    for message in messages {
        match message {
            Info::Assistant(assistant) => {
                for part in &assistant.content {
                    let AssistantContent::Tool(tool) = part else {
                        continue;
                    };
                    tools.push((**tool).clone());
                    add_tool(tool, &mut subagents, &mut web, &mut designs, &mut read);
                }
            }
            Info::Synthetic(synthetic) => {
                let Some(receipt) =
                    delegation_receipt(synthetic.metadata.as_ref(), &synthetic.text)
                else {
                    continue;
                };
                let prev = find_ordered(&subagents, &receipt.key).cloned();
                let entry = SubagentOutput {
                    title: prev
                        .as_ref()
                        .map(|p| p.title.clone())
                        .unwrap_or(receipt.title),
                    status: receipt.status,
                    session_id: receipt.session_id,
                    agent: prev.as_ref().and_then(|p| p.agent.clone()),
                    task_id: prev.as_ref().and_then(|p| p.task_id.clone()),
                    wait_label: prev.as_ref().and_then(|p| p.wait_label.clone()),
                    delivered: Some(true),
                };
                upsert_ordered(&mut subagents, receipt.key, entry);
            }
            _ => {}
        }
    }

    SessionOutputs {
        files: edited_files(&tools),
        // The latest preview of each design first.
        designs: designs.into_iter().rev().map(|(_, v)| v).collect(),
        subagents: subagents.into_iter().map(|(_, v)| v).collect(),
        web: web.into_iter().map(|(_, v)| v).collect(),
        files_read: read.len(),
    }
}

fn add_tool(
    tool: &AssistantTool,
    subagents: &mut Vec<(String, SubagentOutput)>,
    web: &mut Vec<(String, WebSource)>,
    designs: &mut Vec<(String, DesignOutput)>,
    read: &mut HashSet<String>,
) {
    let input = current_tool_input(tool);
    let kind = step_kind(&tool.name);
    let metadata = current_tool_metadata(tool);
    let output_text = current_tool_output(tool);

    if let Some(observed) = delegation_activity(
        &tool.name,
        &input,
        Some(tool_status_str(&tool.state)),
        Some(&metadata),
        output_text.as_deref(),
    ) {
        let key = match observed.task_id.as_deref() {
            Some(tid) => format!("external:{tid}"),
            None => format!("tool:{}", tool.id),
        };
        let previous = find_ordered(subagents, &key).cloned();
        let title = if input.get("task").and_then(Value::as_str).is_some() {
            observed.title
        } else {
            previous
                .as_ref()
                .map(|p| p.title.clone())
                .unwrap_or(observed.title)
        };
        let next = if let Some(mut prev) = previous
            && prev.delivered == Some(true)
        {
            prev.title = title;
            prev
        } else {
            SubagentOutput {
                title,
                status: observed.status,
                session_id: observed.session_id,
                task_id: observed.task_id,
                agent: None,
                wait_label: None,
                delivered: None,
            }
        };
        upsert_ordered(subagents, key, next);
        return;
    }

    if kind == Some(StepKind::Agent) {
        let entry = subagent(tool, &input, &metadata);
        let key = entry
            .session_id
            .clone()
            .unwrap_or_else(|| format!("tool:{}", tool.id));
        let next = match find_ordered(subagents, &key) {
            Some(prev) => SubagentOutput {
                title: prev.title.clone(),
                agent: prev.agent.clone().or(entry.agent),
                ..entry
            },
            None => entry,
        };
        upsert_ordered(subagents, key, next);
        return;
    }

    if kind == Some(StepKind::Read) && matches!(tool.state, ToolState::Completed(_)) {
        for path in tool_paths(tool) {
            read.insert(path);
        }
        return;
    }

    if tool.name == "webfetch"
        && let Some(url) = input.get("url").and_then(Value::as_str).filter(|u| !u.is_empty())
    {
        upsert_ordered(
            web,
            format!("fetch:{url}"),
            WebSource::Fetch {
                url: url.to_owned(),
                failed: current_tool_failed(tool),
            },
        );
        return;
    }

    if tool.name == "websearch"
        && let Some(query) = input
            .get("query")
            .and_then(Value::as_str)
            .filter(|q| !q.is_empty())
    {
        upsert_ordered(
            web,
            format!("search:{query}"),
            WebSource::Search {
                query: query.to_owned(),
                results: search_results(output_text.as_deref()),
                failed: current_tool_failed(tool),
            },
        );
        return;
    }

    if tool.name == "design_preview" && matches!(tool.state, ToolState::Completed(_)) {
        let id = metadata
            .get("id")
            .and_then(Value::as_str)
            .or_else(|| input.get("id").and_then(Value::as_str));
        let Some(id) = id else {
            return;
        };
        let title = input
            .get("name")
            .and_then(Value::as_str)
            .filter(|n| !n.is_empty())
            .map(str::to_owned)
            .or_else(|| find_ordered(designs, id).map(|d| d.title.clone()))
            .unwrap_or_else(|| id.to_owned());
        move_to_end(
            designs,
            id.to_owned(),
            DesignOutput {
                id: id.to_owned(),
                title,
            },
        );
    }
}

/// How many entries a group of outputs holds, for the card's collapsed summary.
pub fn session_output_counts(outputs: &SessionOutputs) -> SessionOutputCounts {
    SessionOutputCounts {
        outputs: outputs.files.len() + outputs.designs.len(),
        subagents: outputs.subagents.len(),
        sources: outputs.web.len() + usize::from(outputs.files_read > 0),
    }
}

fn subagent(
    tool: &AssistantTool,
    input: &Map<String, Value>,
    metadata: &Map<String, Value>,
) -> SubagentOutput {
    let session_id = [metadata.get("sessionID"), metadata.get("sessionId")]
        .into_iter()
        .flatten()
        .find_map(|v| v.as_str().filter(|s| !s.is_empty()).map(str::to_owned));
    let agent = [input.get("agent"), input.get("subagent_type")]
        .into_iter()
        .flatten()
        .find_map(|v| v.as_str().filter(|s| !s.is_empty()).map(str::to_owned));
    let title = input
        .get("description")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| agent.clone())
        .unwrap_or_default();

    SubagentOutput {
        session_id,
        agent,
        title,
        status: native_delegation_state(tool_status_str(&tool.state), metadata),
        task_id: None,
        wait_label: None,
        delivered: None,
    }
}

fn search_results(output: Option<&str>) -> usize {
    let Some(output) = output else {
        return 0;
    };
    let headings = HEADING_RESULT_RE.find_iter(output).count();
    if headings > 0 {
        return headings;
    }
    BARE_URL_RESULT_RE.find_iter(output).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::agent;
    use crate::schema::model;
    use crate::schema::provider;
    use crate::schema::schema::DateTimeUtcFromMillis;
    use crate::schema::session_error;
    use crate::schema::session_message::{
        self, Assistant, AssistantText, AssistantTime, AssistantToolTime, CreatedTime, Synthetic,
        ToolStateCompleted, ToolStateError, ToolStateRunning, User,
    };
    use crate::schema::tool::{Content, TextContent};
    use crate::session_ui::timeline::turn::FileChangeStatus;
    use serde_json::json;

    fn map(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap_or_default()
    }

    fn completed(name: &str, input: Value, metadata: Option<Value>, text: &str, id: &str) -> AssistantContent {
        AssistantContent::Tool(Box::new(AssistantTool {
            id: id.to_owned(),
            name: name.to_owned(),
            executed: None,
            provider_state: None,
            provider_result_state: None,
            state: ToolState::Completed(ToolStateCompleted {
                input: map(input),
                content: vec![Content::Text(TextContent {
                    text: text.to_owned(),
                })],
                metadata: metadata.map(map),
            }),
            time: AssistantToolTime {
                created: DateTimeUtcFromMillis(0),
                ran: Some(DateTimeUtcFromMillis(0)),
                completed: Some(DateTimeUtcFromMillis(10)),
            },
        }))
    }

    fn failed(name: &str, input: Value, id: &str) -> AssistantContent {
        AssistantContent::Tool(Box::new(AssistantTool {
            id: id.to_owned(),
            name: name.to_owned(),
            executed: None,
            provider_state: None,
            provider_result_state: None,
            state: ToolState::Error(ToolStateError {
                input: map(input),
                error: session_error::Error {
                    r#type: "unknown".to_owned(),
                    message: "boom".to_owned(),
                    status: None,
                    response: None,
                    provider: None,
                    model: None,
                    url: None,
                },
                content: None,
                metadata: None,
            }),
            time: AssistantToolTime {
                created: DateTimeUtcFromMillis(0),
                ran: None,
                completed: Some(DateTimeUtcFromMillis(10)),
            },
        }))
    }

    fn running(name: &str, input: Value, metadata: Value, id: &str) -> AssistantContent {
        AssistantContent::Tool(Box::new(AssistantTool {
            id: id.to_owned(),
            name: name.to_owned(),
            executed: None,
            provider_state: None,
            provider_result_state: None,
            state: ToolState::Running(ToolStateRunning {
                input: map(input),
                metadata: map(metadata),
            }),
            time: AssistantToolTime {
                created: DateTimeUtcFromMillis(0),
                ran: Some(DateTimeUtcFromMillis(1)),
                completed: None,
            },
        }))
    }

    fn assistant(content: Vec<AssistantContent>, id: &str) -> Info {
        Info::Assistant(Box::new(Assistant {
            id: session_message::ID::make(id),
            metadata: None,
            agent: agent::ID::make("build"),
            model: model::Ref {
                id: model::ID::make("model"),
                provider_id: provider::ID::make("provider"),
                connection: None,
                variant: None,
            },
            content,
            snapshot: None,
            finish: None,
            raw_finish: None,
            provider_state: None,
            cost: None,
            cost_assessment: None,
            tokens: None,
            error: None,
            retry: None,
            time: AssistantTime {
                created: DateTimeUtcFromMillis(0),
                first: None,
                streamed: None,
                completed: Some(DateTimeUtcFromMillis(10)),
            },
        }))
    }

    fn user(text: &str) -> Info {
        Info::User(User {
            id: session_message::ID::make(format!("user-{text}")),
            metadata: None,
            time: CreatedTime {
                created: DateTimeUtcFromMillis(0),
            },
            text: text.to_owned(),
            files: None,
            agents: None,
            skills: None,
        })
    }

    #[test]
    fn replays_two_delegates_including_pending_permission_delivered_sibling_and_receipt() {
        let codex = json!({ "driver": "codex", "taskID": "a", "childID": "harness-A", "status": "running" });
        let claude = json!({ "driver": "claude", "taskID": "b", "childID": "harness-B", "status": "completed" });
        let launch = assistant(
            vec![
                completed(
                    "external_delegate",
                    json!({ "action": "delegate", "driver": "codex", "task": "Review API" }),
                    Some(json!({ "delegation": codex })),
                    "",
                    "1",
                ),
                completed(
                    "external_delegate",
                    json!({ "action": "delegate", "driver": "claude", "task": "Review CLI" }),
                    Some(json!({})),
                    &claude.to_string(),
                    "2",
                ),
            ],
            "a1",
        );
        let waiting = assistant(
            vec![completed(
                "external_delegate",
                json!({ "action": "status", "taskID": "a" }),
                Some(json!({ "delegation": { "driver": "codex", "taskID": "a", "childID": "harness-A", "status": "waiting" } })),
                "",
                "3",
            )],
            "a2",
        );
        let receipt = |task: Value| -> Info {
            let tid = task["taskID"].as_str().unwrap().to_owned();
            Info::Synthetic(Synthetic {
                id: session_message::ID::make(format!("msg_{tid}")),
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(11),
                },
                metadata: Some(map(json!({ "source": "external-delegation", "taskID": tid }))),
                text: format!("<delegated_task_result>\n{task}\n</delegated_task_result>"),
                description: None,
            })
        };

        let history = vec![launch, waiting.clone(), receipt(claude)];
        assert_eq!(
            session_outputs(&history).subagents,
            vec![
                SubagentOutput {
                    title: "Codex · Review API".to_owned(),
                    task_id: Some("a".to_owned()),
                    session_id: None,
                    status: DelegationState::Waiting,
                    agent: None,
                    wait_label: None,
                    delivered: None,
                },
                SubagentOutput {
                    title: "Claude · Review CLI".to_owned(),
                    task_id: Some("b".to_owned()),
                    session_id: None,
                    status: DelegationState::Done,
                    agent: None,
                    wait_label: None,
                    delivered: Some(true),
                },
            ]
        );

        let arrived = receipt(json!({
            "driver": "codex",
            "taskID": "a",
            "childID": "harness-A",
            "status": "failed"
        }));
        let mut extended = history;
        extended.push(arrived.clone());
        extended.push(arrived);
        extended.push(waiting);
        let first = &session_outputs(&extended).subagents[0];
        assert_eq!(first.title, "Codex · Review API");
        assert_eq!(first.status, DelegationState::Failed);
        assert_eq!(first.delivered, Some(true));
    }

    #[test]
    fn is_empty_for_session_without_tools() {
        let outputs = session_outputs(&[
            user("hi"),
            assistant(
                vec![AssistantContent::Text(AssistantText {
                    text: "hello".to_owned(),
                    state: None,
                })],
                "a1",
            ),
        ]);
        assert_eq!(
            outputs,
            SessionOutputs {
                files: vec![],
                designs: vec![],
                subagents: vec![],
                web: vec![],
                files_read: 0,
            }
        );
        assert_eq!(
            session_output_counts(&outputs),
            SessionOutputCounts {
                outputs: 0,
                subagents: 0,
                sources: 0,
            }
        );
    }

    #[test]
    fn sums_edited_files_across_turns_largest_first() {
        let outputs = session_outputs(&[
            assistant(
                vec![completed(
                    "edit",
                    json!({ "filePath": "/repo/a.ts" }),
                    Some(json!({ "files": [{ "file": "a.ts", "additions": 1, "deletions": 1 }] })),
                    "",
                    "1",
                )],
                "a1",
            ),
            user("again"),
            assistant(
                vec![
                    completed(
                        "write",
                        json!({ "filePath": "b.ts", "content": "one\ntwo\nthree\n" }),
                        None,
                        "",
                        "2",
                    ),
                    completed(
                        "edit",
                        json!({ "filePath": "/repo/a.ts" }),
                        Some(json!({ "files": [{ "file": "a.ts", "additions": 4, "deletions": 0 }] })),
                        "",
                        "3",
                    ),
                    failed("edit", json!({ "filePath": "c.ts" }), "4"),
                ],
                "a2",
            ),
        ]);
        assert_eq!(
            outputs.files,
            vec![
                FileChange {
                    path: "a.ts".to_owned(),
                    additions: 5,
                    deletions: 1,
                    status: FileChangeStatus::Modified,
                },
                FileChange {
                    path: "b.ts".to_owned(),
                    additions: 3,
                    deletions: 0,
                    status: FileChangeStatus::Modified,
                },
            ]
        );
    }

    #[test]
    fn lists_subagents_once_per_child_session_with_latest_status() {
        let outputs = session_outputs(&[assistant(
            vec![
                completed(
                    "subagent",
                    json!({ "agent": "explore", "description": "Map the router" }),
                    Some(json!({ "sessionID": "ses_a", "status": "completed" })),
                    "",
                    "1",
                ),
                completed(
                    "task",
                    json!({ "subagent_type": "review", "description": "Review the patch" }),
                    Some(json!({ "sessionId": "ses_b" })),
                    "",
                    "2",
                ),
                completed(
                    "subagent",
                    json!({ "agent": "test", "description": "Run the suite" }),
                    Some(json!({ "sessionID": "ses_c", "status": "running" })),
                    "",
                    "3",
                ),
                failed(
                    "subagent",
                    json!({ "agent": "explore", "description": "Broken" }),
                    "4",
                ),
                running(
                    "subagent",
                    json!({ "description": "Map the router again" }),
                    json!({ "sessionID": "ses_a" }),
                    "5",
                ),
            ],
            "a1",
        )]);
        assert_eq!(
            outputs.subagents,
            vec![
                SubagentOutput {
                    session_id: Some("ses_a".to_owned()),
                    agent: Some("explore".to_owned()),
                    title: "Map the router".to_owned(),
                    status: DelegationState::Running,
                    task_id: None,
                    wait_label: None,
                    delivered: None,
                },
                SubagentOutput {
                    session_id: Some("ses_b".to_owned()),
                    agent: Some("review".to_owned()),
                    title: "Review the patch".to_owned(),
                    status: DelegationState::Done,
                    task_id: None,
                    wait_label: None,
                    delivered: None,
                },
                SubagentOutput {
                    session_id: Some("ses_c".to_owned()),
                    agent: Some("test".to_owned()),
                    title: "Run the suite".to_owned(),
                    status: DelegationState::Running,
                    task_id: None,
                    wait_label: None,
                    delivered: None,
                },
                SubagentOutput {
                    session_id: None,
                    agent: Some("explore".to_owned()),
                    title: "Broken".to_owned(),
                    status: DelegationState::Failed,
                    task_id: None,
                    wait_label: None,
                    delivered: None,
                },
            ]
        );
    }

    #[test]
    fn collects_fetched_pages_searches_with_result_counts_and_distinct_files_read() {
        let outputs = session_outputs(&[assistant(
            vec![
                completed("webfetch", json!({ "url": "https://example.com/a" }), None, "", "1"),
                completed("webfetch", json!({ "url": "https://example.com/a" }), None, "", "2"),
                failed("webfetch", json!({ "url": "https://example.com/down" }), "3"),
                completed(
                    "websearch",
                    json!({ "query": "solid stores" }),
                    Some(json!({ "provider": "exa" })),
                    "## [One](https://one.dev)\n\nbody\n\n## [Two](https://two.dev)",
                    "4",
                ),
                completed(
                    "websearch",
                    json!({ "query": "bare urls" }),
                    Some(json!({})),
                    "https://a.dev\nhttps://b.dev\nhttps://c.dev",
                    "5",
                ),
                completed("read", json!({ "filePath": "/repo/a.ts" }), None, "", "6"),
                completed("read", json!({ "filePath": "/repo/a.ts" }), None, "", "7"),
                completed("read", json!({ "path": "b.ts" }), None, "", "8"),
                failed("read", json!({ "filePath": "/repo/missing.ts" }), "9"),
            ],
            "a1",
        )]);
        assert_eq!(
            outputs.web,
            vec![
                WebSource::Fetch { url: "https://example.com/a".to_owned(), failed: false },
                WebSource::Fetch { url: "https://example.com/down".to_owned(), failed: true },
                WebSource::Search { query: "solid stores".to_owned(), results: 2, failed: false },
                WebSource::Search { query: "bare urls".to_owned(), results: 3, failed: false },
            ]
        );
        assert_eq!(outputs.files_read, 2);
        assert_eq!(
            session_output_counts(&outputs),
            SessionOutputCounts {
                outputs: 0,
                subagents: 0,
                sources: 5,
            }
        );
    }

    #[test]
    fn keeps_latest_preview_of_each_published_design_newest_first() {
        let outputs = session_outputs(&[assistant(
            vec![
                completed(
                    "design_preview",
                    json!({ "id": "design_1", "name": "Landing" }),
                    Some(json!({ "id": "design_1" })),
                    "",
                    "1",
                ),
                completed(
                    "design_preview",
                    json!({ "id": "design_2", "name": "Pricing" }),
                    Some(json!({ "id": "design_2" })),
                    "",
                    "2",
                ),
                completed(
                    "design_preview",
                    json!({ "id": "design_1", "name": "Landing, revised" }),
                    Some(json!({ "id": "design_1" })),
                    "",
                    "3",
                ),
            ],
            "a1",
        )]);
        assert_eq!(
            outputs.designs,
            vec![
                DesignOutput { id: "design_1".to_owned(), title: "Landing, revised".to_owned() },
                DesignOutput { id: "design_2".to_owned(), title: "Pricing".to_owned() },
            ]
        );
        assert_eq!(session_output_counts(&outputs).outputs, 2);
    }
}
