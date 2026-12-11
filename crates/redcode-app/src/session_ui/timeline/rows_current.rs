//! 1:1 port of the current-session timeline row construction test suite
//! (`packages/session-ui/src/timeline/rows-current.test.ts`) and helper entry points over
//! [`crate::session_ui::timeline::projection`].

pub use crate::session_ui::timeline::projection::{
    ConstructedRows, ReasoningMode, SessionStatus, TimelineProjection, TimelineProjectionInput,
    construct_session_message_rows, create_timeline_projection,
};
use crate::schema::session_message::{AssistantContent, Info, ToolState};
use crate::session_ui::message::current_tool_state::current_tool_failed;
use crate::session_ui::timeline::detail::{
    TimelineCategory, TimelineDetail, TimelinePlacement, timeline_category,
};
use std::collections::HashSet;

/// Options for constructing current-session timeline rows using the default renderability filter.
#[derive(Clone, Debug)]
pub struct CurrentSessionRowsOptions<'a> {
    pub show_reasoning: bool,
    pub status: SessionStatus,
    pub pending_input_ids: Option<&'a HashSet<String>>,
    pub shell_tool_default_open: bool,
    pub edit_tool_default_open: bool,
    pub detail: Option<&'a TimelineDetail>,
    pub queued_compaction_ids: &'a [String],
}

impl<'a> CurrentSessionRowsOptions<'a> {
    pub fn new(show_reasoning: bool, status: SessionStatus) -> Self {
        Self {
            show_reasoning,
            status,
            pending_input_ids: None,
            shell_tool_default_open: false,
            edit_tool_default_open: false,
            detail: None,
            queued_compaction_ids: &[],
        }
    }
}

/// Default content renderability predicate matching `Timeline.constructSessionMessageRows`.
pub fn default_renderable(
    content: &AssistantContent,
    show_reasoning: bool,
    detail: Option<&TimelineDetail>,
) -> bool {
    match content {
        AssistantContent::Text(text) => !js_trim(&text.text).is_empty(),
        AssistantContent::Reasoning(reasoning) => {
            let allowed = detail.map_or(show_reasoning, |d| {
                d.thinking.placement != TimelinePlacement::Hidden
            });
            allowed && !js_trim(&reasoning.text).is_empty()
        }
        AssistantContent::Tool(tool) => {
            if detail.is_some() && current_tool_failed(tool) {
                return true;
            }
            if tool.name == "todowrite" {
                return false;
            }
            if tool.name == "question" {
                return !matches!(tool.state, ToolState::Streaming(_) | ToolState::Running(_));
            }
            if let Some(d) = detail
                && let Some(cat) = timeline_category(content)
                && detail_placement(d, cat) == TimelinePlacement::Hidden
            {
                return false;
            }
            true
        }
    }
}

/// Convenience wrapper for `Timeline.constructSessionMessageRows` using [`default_renderable`].
pub fn construct_current_session_rows(
    messages: &[Info],
    options: &CurrentSessionRowsOptions<'_>,
) -> ConstructedRows {
    construct_session_message_rows(
        messages,
        options.show_reasoning,
        &options.status,
        options.pending_input_ids,
        options.shell_tool_default_open,
        options.edit_tool_default_open,
        default_renderable,
        options.detail,
        options.queued_compaction_ids,
    )
}

fn detail_placement(detail: &TimelineDetail, category: TimelineCategory) -> TimelinePlacement {
    match category {
        TimelineCategory::Shell => detail.shell.placement,
        TimelineCategory::Edit => detail.edit.placement,
        TimelineCategory::Thinking => detail.thinking.placement,
        TimelineCategory::Subagents => detail.subagents.placement,
        TimelineCategory::Notices => detail.notices.placement,
        TimelineCategory::Tools => detail.tools.placement,
    }
}

fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'..='\u{000D}'
            | '\u{0020}'
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
            | '\u{FEFF}'
    )
}

fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::agent;
    use crate::schema::llm::FinishReason;
    use crate::schema::location;
    use crate::schema::model;
    use crate::schema::provider;
    use crate::schema::schema::{
        AbsolutePath, DateTimeUtcFromMillis, NonNegativeInt, PositiveInt,
    };
    use crate::schema::session_error;
    use crate::schema::session_message::{
        self, AgentSelected, Assistant, AssistantReasoning, AssistantRetry, AssistantText,
        AssistantTime, AssistantTool, AssistantToolTime, Compaction, CompactionCompleted,
        CompactionReason, CreatedTime, Idle, IdleOutcome, LocationSwitched, ModelSelected, Shell,
        Skill, SpanTime, Synthetic, ToolStateCompleted, ToolStateError, ToolStateRunning,
        ToolStateStreaming, User,
    };
    use crate::schema::shell;
    use crate::schema::skill;
    use crate::schema::tool;
    use crate::session_ui::timeline::detail::{TIMELINE_PRESETS, TimelinePlacementSetting};
    use crate::session_ui::timeline::timeline_row::{self, PartGroup, PartRef, TimelineRow};
    use serde_json::{Map, Value, json};

    const STORY_TIME: i64 = 1_735_689_600_000;

    fn story_model() -> model::Ref {
        model::Ref {
            id: model::ID::make("claude-sonnet-4"),
            provider_id: provider::ID::make("anthropic"),
            variant: Some(model::VariantID::make("balanced")),
            connection: None,
        }
    }

    fn default_model() -> model::Ref {
        model::Ref {
            id: model::ID::make("model"),
            provider_id: provider::ID::make("provider"),
            variant: None,
            connection: None,
        }
    }

    fn err(r#type: &str, message: &str) -> session_error::Error {
        session_error::Error {
            r#type: r#type.to_owned(),
            message: message.to_owned(),
            status: None,
            response: None,
            provider: None,
            model: None,
            url: None,
        }
    }

    fn user_msg(id: &str, text: &str, created: i64) -> Info {
        Info::User(User {
            id: session_message::ID::make(id),
            metadata: None,
            time: CreatedTime {
                created: DateTimeUtcFromMillis(created),
            },
            text: text.to_owned(),
            files: None,
            agents: None,
            skills: None,
        })
    }

    fn assistant_msg(
        id: &str,
        content: Vec<AssistantContent>,
        created: i64,
        completed: Option<i64>,
    ) -> Assistant {
        Assistant {
            id: session_message::ID::make(id),
            metadata: None,
            agent: agent::ID::make("build"),
            model: default_model(),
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
                created: DateTimeUtcFromMillis(created),
                first: None,
                streamed: None,
                completed: completed.map(DateTimeUtcFromMillis),
            },
        }
    }

    fn text_part(text: &str) -> AssistantContent {
        AssistantContent::Text(AssistantText {
            text: text.to_owned(),
            state: None,
        })
    }

    fn reasoning_part(text: &str, time: Option<(i64, Option<i64>)>) -> AssistantContent {
        AssistantContent::Reasoning(AssistantReasoning {
            text: text.to_owned(),
            state: None,
            time: time.map(|(created, completed)| SpanTime {
                created: DateTimeUtcFromMillis(created),
                completed: completed.map(DateTimeUtcFromMillis),
            }),
        })
    }

    fn json_map(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap_or_default()
    }

    fn story_tool(
        id: &str,
        name: &str,
        status: &str,
        input: Value,
        metadata: Option<Map<String, Value>>,
    ) -> AssistantContent {
        let input_map = json_map(input.clone());
        let state = match status {
            "streaming" => ToolState::Streaming(ToolStateStreaming {
                input: input.to_string(),
            }),
            "running" => ToolState::Running(ToolStateRunning {
                input: input_map,
                metadata: metadata.unwrap_or_default(),
            }),
            "error" => ToolState::Error(ToolStateError {
                input: input_map,
                error: err("ToolExecutionError", &format!("{name} failed visibly")),
                content: None,
                metadata,
            }),
            "completed" => ToolState::Completed(ToolStateCompleted {
                input: input_map,
                content: vec![tool::Content::Text(tool::TextContent {
                    text: "Complete".to_owned(),
                })],
                metadata,
            }),
            other => panic!("unexpected story_tool status: {other}"),
        };
        let time = AssistantToolTime {
            created: DateTimeUtcFromMillis(STORY_TIME),
            ran: if status == "streaming" {
                None
            } else {
                Some(DateTimeUtcFromMillis(STORY_TIME + 100))
            },
            completed: if matches!(status, "completed" | "error") {
                Some(DateTimeUtcFromMillis(STORY_TIME + 200))
            } else {
                None
            },
        };
        AssistantContent::Tool(Box::new(AssistantTool {
            id: id.to_owned(),
            name: name.to_owned(),
            executed: None,
            provider_state: None,
            provider_result_state: None,
            state,
            time,
        }))
    }

    struct StoryDocument {
        messages: Vec<Info>,
        status: SessionStatus,
    }

    fn story_document(content: Vec<AssistantContent>, busy: bool) -> StoryDocument {
        let user_meta = json_map(json!({
            "agent": "build",
            "model": {
                "id": "claude-sonnet-4",
                "providerID": "anthropic",
                "variant": "balanced"
            }
        }));
        let user = Info::User(User {
            id: session_message::ID::make("msg_user_thinking"),
            metadata: Some(user_meta),
            time: CreatedTime {
                created: DateTimeUtcFromMillis(STORY_TIME + 32_000),
            },
            text: "Find why the Session header shifts after the first streamed response.".to_owned(),
            files: None,
            agents: None,
            skills: None,
        });
        let mut assistant = assistant_msg(
            "msg_tool_projection_assistant",
            content,
            STORY_TIME,
            if busy { None } else { Some(STORY_TIME + 300) },
        );
        assistant.model = story_model();
        StoryDocument {
            messages: vec![user, Info::Assistant(Box::new(assistant))],
            status: if busy {
                SessionStatus::Busy
            } else {
                SessionStatus::Idle
            },
        }
    }

    fn row_tag(row: &TimelineRow) -> &'static str {
        match row {
            TimelineRow::TurnGap { .. } => "TurnGap",
            TimelineRow::UserMessage { .. } => "UserMessage",
            TimelineRow::Shell { .. } => "Shell",
            TimelineRow::Notice { .. } => "Notice",
            TimelineRow::TurnDivider { .. } => "TurnDivider",
            TimelineRow::AssistantPart { .. } => "AssistantPart",
            TimelineRow::Thinking { .. } => "Thinking",
            TimelineRow::Error { .. } => "Error",
            TimelineRow::Retry { .. } => "Retry",
            TimelineRow::TurnSummary { .. } => "TurnSummary",
            TimelineRow::TurnChanges { .. } => "TurnChanges",
            TimelineRow::CompactionQueued { .. } => "CompactionQueued",
        }
    }

    fn row_tags(rows: &[TimelineRow]) -> Vec<&'static str> {
        rows.iter().map(row_tag).collect()
    }

    fn row_keys(rows: &[TimelineRow]) -> Vec<String> {
        rows.iter().map(timeline_row::key).collect()
    }

    fn assistant_groups(rows: &[TimelineRow]) -> Vec<PartGroup> {
        rows.iter()
            .filter_map(|row| match row {
                TimelineRow::AssistantPart { group, .. } => Some(group.clone()),
                _ => None,
            })
            .collect()
    }

    fn assistant_group_types(rows: &[TimelineRow]) -> Vec<&'static str> {
        rows.iter()
            .filter_map(|row| match row {
                TimelineRow::AssistantPart { group, .. } => Some(group.kind()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn derives_turns_and_tagged_rows_from_chronological_current_messages() {
        let source = vec![
            user_msg("msg_1", "first", 1),
            Info::Assistant(Box::new(assistant_msg(
                "msg_2",
                vec![text_part("answer")],
                2,
                Some(3),
            ))),
            user_msg("msg_3", "second", 4),
            Info::Assistant(Box::new(assistant_msg(
                "msg_4",
                vec![reasoning_part("working", None)],
                5,
                None,
            ))),
        ];

        let result = construct_current_session_rows(
            &source,
            &CurrentSessionRowsOptions::new(true, SessionStatus::Busy),
        );

        assert_eq!(result.active_message_id.as_deref(), Some("msg_3"));
        assert_eq!(
            row_keys(&result.rows),
            vec![
                "user-message:msg_1",
                "assistant-part:part:part:msg_2:msg_2:text:0",
                "turn-gap:msg_3",
                "user-message:msg_3",
                "thinking:msg_3",
            ]
        );
    }

    #[test]
    fn renders_a_current_shell_message_as_a_standalone_turn() {
        let source = vec![
            Info::Shell(Shell {
                id: session_message::ID::make("msg_shell"),
                metadata: None,
                shell_id: shell::ID::parse("sh_1").unwrap(),
                command: "pwd".to_owned(),
                status: shell::Status::Exited,
                exit: Some(0.0),
                output: Some(shell::Output {
                    output: "/repo".to_owned(),
                    cursor: NonNegativeInt::new(5).unwrap(),
                    size: NonNegativeInt::new(5).unwrap(),
                    truncated: false,
                }),
                time: SpanTime {
                    created: DateTimeUtcFromMillis(1),
                    completed: Some(DateTimeUtcFromMillis(2)),
                },
            }),
            Info::Synthetic(Synthetic {
                id: session_message::ID::make("msg_shell_completion"),
                metadata: Some(json_map(
                    json!({ "source": "shell", "shellID": "sh_1", "state": "completed" }),
                )),
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(3),
                },
                text: "User shell pwd completed: /repo".to_owned(),
                description: None,
            }),
        ];

        let result = construct_current_session_rows(
            &source,
            &CurrentSessionRowsOptions::new(true, SessionStatus::Idle),
        );

        assert_eq!(result.active_message_id.as_deref(), Some("msg_shell"));
        assert_eq!(row_keys(&result.rows), vec!["shell:msg_shell"]);
    }

    #[test]
    fn keeps_assistant_content_when_no_user_root_is_available() {
        let source = vec![
            Info::Synthetic(Synthetic {
                id: session_message::ID::make("msg_notice"),
                metadata: None,
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(1),
                },
                text: "done".to_owned(),
                description: Some("Background work completed".to_owned()),
            }),
            Info::Assistant(Box::new(assistant_msg(
                "msg_assistant",
                vec![text_part("result")],
                2,
                Some(3),
            ))),
        ];

        let result = construct_current_session_rows(
            &source,
            &CurrentSessionRowsOptions::new(true, SessionStatus::Idle),
        );

        assert_eq!(result.active_message_id.as_deref(), Some("msg_assistant"));
        assert_eq!(
            row_keys(&result.rows),
            vec![
                "notice:msg_notice",
                "assistant-part:part:part:msg_assistant:msg_assistant:text:0",
            ]
        );
    }

    #[test]
    fn keeps_cli_notice_messages_between_the_assistant_steps_they_surround() {
        let mut assistant_1 =
            assistant_msg("msg_assistant_1", vec![text_part("started")], 3, Some(4));
        assistant_1.agent = agent::ID::make("explore");

        let mut assistant_2 =
            assistant_msg("msg_assistant_2", vec![text_part("finished")], 7, Some(8));
        assistant_2.agent = agent::ID::make("explore");
        assistant_2.model = model::Ref {
            id: model::ID::make("next"),
            provider_id: provider::ID::make("provider"),
            variant: None,
            connection: None,
        };

        let source = vec![
            user_msg("msg_user", "run", 1),
            Info::AgentSwitched(AgentSelected {
                id: session_message::ID::make("msg_agent"),
                metadata: None,
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(2),
                },
                agent: agent::ID::make("explore"),
                previous: None,
            }),
            Info::Assistant(Box::new(assistant_1)),
            Info::Synthetic(Synthetic {
                id: session_message::ID::make("msg_background"),
                metadata: Some(json_map(json!({
                    "source": "subagent",
                    "agent": "explore",
                    "state": "completed"
                }))),
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(5),
                },
                text: "result".to_owned(),
                description: Some("Search code".to_owned()),
            }),
            Info::ModelSwitched(ModelSelected {
                id: session_message::ID::make("msg_model"),
                metadata: None,
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(6),
                },
                model: model::Ref {
                    id: model::ID::make("next"),
                    provider_id: provider::ID::make("provider"),
                    variant: None,
                    connection: None,
                },
                previous: None,
            }),
            Info::Assistant(Box::new(assistant_2)),
            Info::Synthetic(Synthetic {
                id: session_message::ID::make("msg_restart"),
                metadata: Some(json_map(json!({ "notice": "restart" }))),
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(9),
                },
                text: "continue".to_owned(),
                description: Some("Continuing after restart".to_owned()),
            }),
            Info::Skill(Skill {
                id: session_message::ID::make("msg_skill"),
                metadata: None,
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(10),
                },
                skill: skill::ID("review".to_owned()),
                name: skill::Name("Review".to_owned()),
                text: "instructions".to_owned(),
            }),
            Info::Compaction(Box::new(Compaction::Completed(Box::new(
                CompactionCompleted {
                    id: session_message::ID::make("msg_compaction"),
                    metadata: None,
                    time: CreatedTime {
                        created: DateTimeUtcFromMillis(11),
                    },
                    reason: CompactionReason::Auto,
                    model: None,
                    provider_state: None,
                    summary: "summary".to_owned(),
                    recent: "recent".to_owned(),
                    provider_context: None,
                    cost: None,
                    tokens: None,
                },
            )))),
        ];

        let result = construct_current_session_rows(
            &source,
            &CurrentSessionRowsOptions::new(true, SessionStatus::Idle),
        );

        assert_eq!(
            row_keys(&result.rows),
            vec![
                "user-message:msg_user",
                "notice:msg_agent",
                "assistant-part:part:part:msg_assistant_1:msg_assistant_1:text:0",
                "notice:msg_background",
                "notice:msg_model",
                "assistant-part:part:part:msg_assistant_2:msg_assistant_2:text:0",
                "notice:msg_restart",
                "notice:msg_skill",
                "notice:msg_compaction",
            ]
        );
    }

    #[test]
    fn does_not_infer_thinking_from_an_optimistic_busy_turn() {
        let source = vec![
            user_msg("msg_z", "existing", 1),
            user_msg("msg_a", "pending", 2),
        ];

        let result = construct_current_session_rows(
            &source,
            &CurrentSessionRowsOptions::new(true, SessionStatus::Busy),
        );

        assert_eq!(result.active_message_id.as_deref(), Some("msg_a"));
        assert_eq!(
            row_keys(&result.rows),
            vec!["user-message:msg_z", "turn-gap:msg_a", "user-message:msg_a"]
        );
    }

    #[test]
    fn does_not_infer_thinking_above_a_queued_user_message() {
        let source = vec![
            user_msg("msg_active", "active", 1),
            user_msg("msg_queued", "queued", 2),
        ];
        let pending = HashSet::from(["msg_queued".to_owned()]);
        let mut opts = CurrentSessionRowsOptions::new(true, SessionStatus::Busy);
        opts.pending_input_ids = Some(&pending);

        let result = construct_current_session_rows(&source, &opts);

        assert_eq!(result.active_message_id.as_deref(), Some("msg_active"));
        assert_eq!(
            row_keys(&result.rows),
            vec![
                "user-message:msg_active",
                "turn-gap:msg_queued",
                "user-message:msg_queued",
            ]
        );
    }

    #[test]
    fn suppresses_thinking_while_a_subagent_is_delegating_or_running() {
        for status in ["streaming", "running"] {
            let state = if status == "streaming" {
                ToolState::Streaming(ToolStateStreaming {
                    input: String::new(),
                })
            } else {
                ToolState::Running(ToolStateRunning {
                    input: json_map(json!({ "description": "Inspect code" })),
                    metadata: Map::new(),
                })
            };
            let source = vec![
                user_msg("msg_user", "delegate", 1),
                Info::Assistant(Box::new(assistant_msg(
                    "msg_assistant",
                    vec![AssistantContent::Tool(Box::new(AssistantTool {
                        id: "tool_subagent".to_owned(),
                        name: "subagent".to_owned(),
                        executed: None,
                        provider_state: None,
                        provider_result_state: None,
                        state,
                        time: AssistantToolTime {
                            created: DateTimeUtcFromMillis(2),
                            ran: None,
                            completed: None,
                        },
                    }))],
                    2,
                    None,
                ))),
            ];

            let result = construct_current_session_rows(
                &source,
                &CurrentSessionRowsOptions::new(true, SessionStatus::Busy),
            );
            assert_eq!(row_tags(&result.rows), vec!["UserMessage", "AssistantPart"]);
        }
    }

    #[test]
    fn renders_retry_state_from_the_current_assistant_message() {
        let mut assistant = assistant_msg("msg_assistant", vec![], 2, None);
        assistant.retry = Some(AssistantRetry {
            attempt: PositiveInt::new(2).unwrap(),
            at: DateTimeUtcFromMillis(10),
            error: err("ProviderError", "rate limited"),
        });
        let source = vec![
            user_msg("msg_user", "retry", 1),
            Info::Assistant(Box::new(assistant)),
        ];

        let result = construct_current_session_rows(
            &source,
            &CurrentSessionRowsOptions::new(true, SessionStatus::Busy),
        );

        assert_eq!(row_tags(&result.rows), vec!["UserMessage", "Retry"]);
    }

    #[test]
    fn only_shows_active_reasoning_in_each_mode() {
        let active = reasoning_part("## Current thought", Some((2, None)));
        let mut cases: Vec<(Vec<AssistantContent>, bool)> = vec![
            (vec![], false),
            (vec![active.clone()], true),
            (vec![reasoning_part("", Some((2, None)))], true),
            (vec![reasoning_part("## Current thought", Some((2, Some(3))))], false),
            (vec![active.clone(), text_part("Answer")], false),
        ];
        for status in ["streaming", "running", "completed", "error"] {
            for name in ["shell", "read", "subagent", "question"] {
                cases.push((
                    vec![active.clone(), story_tool("tool", name, status, json!({}), None)],
                    false,
                ));
            }
        }

        for mode in [ReasoningMode::Hidden, ReasoningMode::Compact, ReasoningMode::Full] {
            for (content, thinking) in &cases {
                let doc = story_document(content.clone(), true);
                let result = create_timeline_projection(&TimelineProjectionInput::new(
                    &doc.messages,
                    doc.status,
                    mode,
                ));
                let has_thinking = result
                    .rows
                    .iter()
                    .any(|row| matches!(row, TimelineRow::Thinking { .. }));
                assert_eq!(has_thinking, mode != ReasoningMode::Hidden && *thinking);
            }
        }
    }

    #[test]
    fn omits_a_grouped_reasoning_only_row_while_busy_until_other_content_or_completion() {
        let thought = reasoning_part("Thinking", Some((1, Some(2))));
        let compact_detail = TIMELINE_PRESETS[2].value;

        let project_tags = |content: Vec<AssistantContent>, busy: bool| {
            let doc = story_document(content, busy);
            let mut input = TimelineProjectionInput::new(
                &doc.messages,
                if busy {
                    SessionStatus::Busy
                } else {
                    SessionStatus::Idle
                },
                ReasoningMode::Compact,
            );
            input.timeline_detail = Some(compact_detail);
            row_tags(&create_timeline_projection(&input).rows)
        };

        assert_eq!(
            project_tags(vec![reasoning_part("Thinking", Some((1, None)))], true),
            vec!["UserMessage"]
        );
        assert_eq!(project_tags(vec![thought.clone()], true), vec!["UserMessage"]);
        assert_eq!(
            project_tags(vec![thought.clone(), text_part("")], true),
            vec!["UserMessage"]
        );
        assert_eq!(
            project_tags(vec![thought.clone(), text_part("Answer")], true),
            vec!["UserMessage", "AssistantPart", "AssistantPart"]
        );
        assert_eq!(
            project_tags(
                vec![
                    thought.clone(),
                    story_tool(
                        "read",
                        "read",
                        "running",
                        json!({ "filePath": "package.json" }),
                        None,
                    ),
                ],
                true,
            ),
            vec!["UserMessage", "AssistantPart"]
        );
        assert_eq!(
            project_tags(vec![thought.clone()], false),
            vec!["UserMessage", "AssistantPart"]
        );

        let failed = story_document(vec![thought], true);
        let with_provider_error: Vec<Info> = failed
            .messages
            .iter()
            .cloned()
            .map(|msg| match msg {
                Info::Assistant(mut a) => {
                    a.error = Some(err("provider.error", "Failed"));
                    Info::Assistant(a)
                }
                other => other,
            })
            .collect();
        let mut input = TimelineProjectionInput::new(
            &with_provider_error,
            failed.status.clone(),
            ReasoningMode::Compact,
        );
        input.timeline_detail = Some(compact_detail);
        assert_eq!(
            row_tags(&create_timeline_projection(&input).rows),
            vec!["UserMessage", "AssistantPart", "Error"]
        );

        let with_interrupted: Vec<Info> = failed
            .messages
            .iter()
            .cloned()
            .map(|msg| match msg {
                Info::Assistant(mut a) => {
                    a.error = Some(err("Interrupted", "Stopped"));
                    Info::Assistant(a)
                }
                other => other,
            })
            .collect();
        let mut hidden_notices = compact_detail;
        hidden_notices.notices = TimelinePlacementSetting {
            placement: TimelinePlacement::Hidden,
        };
        let mut input = TimelineProjectionInput::new(
            &with_interrupted,
            failed.status,
            ReasoningMode::Compact,
        );
        input.timeline_detail = Some(hidden_notices);
        assert_eq!(
            row_tags(&create_timeline_projection(&input).rows),
            vec!["UserMessage", "AssistantPart"]
        );
    }

    #[test]
    fn stops_thinking_on_idle_message_completion_errors_and_retries() {
        let doc = story_document(vec![reasoning_part("Current thought", None)], true);
        assert_eq!(
            row_tags(
                &construct_current_session_rows(
                    &doc.messages,
                    &CurrentSessionRowsOptions::new(true, SessionStatus::Idle),
                )
                .rows
            ),
            vec!["UserMessage", "AssistantPart"]
        );

        let mut completed_messages = doc.messages.clone();
        if let Info::Assistant(a) = &mut completed_messages[1] {
            a.time = AssistantTime {
                created: DateTimeUtcFromMillis(1),
                first: None,
                streamed: None,
                completed: Some(DateTimeUtcFromMillis(2)),
            };
        }

        let mut error_messages = doc.messages.clone();
        if let Info::Assistant(a) = &mut error_messages[1] {
            a.error = Some(err("Interrupted", "Stopped"));
        }

        let mut retry_messages = doc.messages.clone();
        if let Info::Assistant(a) = &mut retry_messages[1] {
            a.retry = Some(AssistantRetry {
                attempt: PositiveInt::new(1).unwrap(),
                at: DateTimeUtcFromMillis(10),
                error: err("ProviderError", "Retry"),
            });
        }

        for messages in [completed_messages, error_messages, retry_messages] {
            let result = construct_current_session_rows(
                &messages,
                &CurrentSessionRowsOptions::new(true, SessionStatus::Busy),
            );
            assert!(
                !result
                    .rows
                    .iter()
                    .any(|row| matches!(row, TimelineRow::Thinking { .. }))
            );
        }
    }

    #[test]
    fn uses_the_latest_reasoning_part_and_groups_earlier_thoughts_with_tools() {
        let doc = story_document(
            vec![
                reasoning_part("Old thought", Some((1, Some(2)))),
                story_tool("read", "read", "completed", json!({}), None),
                reasoning_part("New thought", Some((3, None))),
            ],
            true,
        );

        let result = construct_current_session_rows(
            &doc.messages,
            &CurrentSessionRowsOptions::new(true, SessionStatus::Busy),
        );
        assert_eq!(
            row_tags(&result.rows),
            vec!["UserMessage", "AssistantPart", "Thinking"]
        );
        match &result.rows[1] {
            TimelineRow::AssistantPart {
                group: PartGroup::Context { refs, .. },
                ..
            } => {
                let ids: Vec<&str> = refs.iter().map(|r| r.part_id.as_str()).collect();
                assert_eq!(ids, vec!["msg_tool_projection_assistant:reasoning:0", "read"]);
            }
            other => panic!("expected context AssistantPart, got {other:?}"),
        }
        match &result.rows[2] {
            TimelineRow::Thinking { r#ref, .. } => {
                assert_eq!(r#ref.part_id, "msg_tool_projection_assistant:reasoning:1");
            }
            other => panic!("expected Thinking row, got {other:?}"),
        }
    }

    #[test]
    fn keeps_actual_thinking_with_the_active_prompt_above_an_undelivered_prompt() {
        let doc = story_document(vec![reasoning_part("Active thought", None)], true);
        let mut messages = doc.messages.clone();
        messages.push(user_msg("queued", "Next task", 10));
        let pending = HashSet::from(["queued".to_owned()]);
        let mut opts = CurrentSessionRowsOptions::new(true, doc.status);
        opts.pending_input_ids = Some(&pending);

        let result = construct_current_session_rows(&messages, &opts);
        assert_eq!(
            row_tags(&result.rows),
            vec!["UserMessage", "Thinking", "TurnGap", "UserMessage"]
        );
        assert_eq!(result.rows[1].user_message_id(), "msg_user_thinking");
    }

    #[test]
    fn places_a_queued_compaction_after_the_active_turn_and_before_undelivered_prompts() {
        let doc = story_document(vec![text_part("Working")], true);
        let mut messages = doc.messages.clone();
        messages.push(user_msg("queued", "Next task", 10));
        let pending = HashSet::from(["queued".to_owned()]);
        let queued_compactions = vec!["inb_compact".to_owned()];
        let mut opts = CurrentSessionRowsOptions::new(true, doc.status);
        opts.pending_input_ids = Some(&pending);
        opts.queued_compaction_ids = &queued_compactions;

        let result = construct_current_session_rows(&messages, &opts);
        assert_eq!(
            row_tags(&result.rows),
            vec![
                "UserMessage",
                "AssistantPart",
                "CompactionQueued",
                "TurnGap",
                "UserMessage",
            ]
        );
        assert_eq!(result.rows[2].user_message_id(), "msg_user_thinking");
    }

    #[test]
    fn places_a_queued_compaction_ahead_of_a_pending_notice_which_the_server_delivers_after_it() {
        let doc = story_document(vec![text_part("Working")], true);
        let notice = Info::Synthetic(Synthetic {
            id: session_message::ID::make("notice"),
            metadata: None,
            time: CreatedTime {
                created: DateTimeUtcFromMillis(10),
            },
            text: "done".to_owned(),
            description: Some("Background work completed".to_owned()),
        });
        let mut messages = doc.messages;
        messages.push(notice);
        let pending = HashSet::from(["notice".to_owned()]);
        let queued_compactions = vec!["inb_compact".to_owned()];
        let mut opts = CurrentSessionRowsOptions::new(true, doc.status);
        opts.pending_input_ids = Some(&pending);
        opts.queued_compaction_ids = &queued_compactions;

        let result = construct_current_session_rows(&messages, &opts);
        assert_eq!(
            row_tags(&result.rows),
            vec!["UserMessage", "AssistantPart", "CompactionQueued", "Notice"]
        );
    }

    #[test]
    fn keeps_live_thinking_above_a_notice_that_arrives_while_it_streams() {
        let doc = story_document(vec![reasoning_part("Active thought", None)], true);
        let notice = Info::Synthetic(Synthetic {
            id: session_message::ID::make("notice"),
            metadata: None,
            time: CreatedTime {
                created: DateTimeUtcFromMillis(10),
            },
            text: "done".to_owned(),
            description: Some("Background work completed".to_owned()),
        });
        let mut messages = doc.messages;
        messages.push(notice);
        let mut opts = CurrentSessionRowsOptions::new(true, doc.status);
        opts.detail = Some(&TIMELINE_PRESETS[0].value);

        let result = construct_current_session_rows(&messages, &opts);
        assert_eq!(
            row_tags(&result.rows),
            vec!["UserMessage", "Thinking", "Notice"]
        );
    }

    #[test]
    fn does_not_hide_active_shell_execute_subagent_behind_a_preceding_thought() {
        for name in ["shell", "execute", "subagent"] {
            let doc = story_document(
                vec![
                    reasoning_part("Finished thought", Some((1, Some(2)))),
                    story_tool("active", name, "running", json!({}), None),
                ],
                true,
            );

            let result = construct_current_session_rows(
                &doc.messages,
                &CurrentSessionRowsOptions::new(true, doc.status),
            );
            assert_eq!(assistant_group_types(&result.rows), vec!["part", "part"]);
        }
    }

    #[test]
    fn keeps_divider_notices_outside_grouped_context_rows() {
        let source = vec![
            user_msg("msg_user", "move", 1),
            Info::Assistant(Box::new(assistant_msg(
                "msg_assistant",
                vec![story_tool("tool_read", "read", "completed", json!({}), None)],
                2,
                Some(3),
            ))),
            Info::LocationSwitched(LocationSwitched {
                id: session_message::ID::make("msg_moved"),
                metadata: None,
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(4),
                },
                location: location::Ref {
                    directory: AbsolutePath::new("/tmp/next"),
                    workspace_id: None,
                },
                project_id: None,
                subpath: None,
                previous: None,
            }),
            Info::Skill(Skill {
                id: session_message::ID::make("msg_skill"),
                metadata: None,
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(5),
                },
                skill: skill::ID("review".to_owned()),
                name: skill::Name("Review".to_owned()),
                text: "instructions".to_owned(),
            }),
        ];

        let compact = TIMELINE_PRESETS
            .iter()
            .find(|preset| preset.id == "compact")
            .unwrap();
        let mut opts = CurrentSessionRowsOptions::new(false, SessionStatus::Idle);
        opts.detail = Some(&compact.value);
        let rows = construct_current_session_rows(&source, &opts).rows;

        assert_eq!(
            row_keys(&rows),
            vec![
                "user-message:msg_user",
                "assistant-part:context:context:msg_assistant:tool_read",
                "notice:msg_moved",
                "assistant-part:context:message:msg_skill",
            ]
        );
    }

    #[test]
    fn keeps_assistant_errors_and_retries_before_later_notices() {
        let mut blocked = assistant_msg("msg_blocked", vec![text_part("partial")], 2, Some(3));
        blocked.error = Some(err(
            "provider.content-filter",
            "Provider blocked the response",
        ));
        let model_switch = |created: i64| {
            Info::ModelSwitched(ModelSelected {
                id: session_message::ID::make("msg_model"),
                metadata: None,
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(created),
                },
                model: model::Ref {
                    id: model::ID::make("next"),
                    provider_id: provider::ID::make("provider"),
                    variant: None,
                    connection: None,
                },
                previous: None,
            })
        };

        let result = construct_current_session_rows(
            &[
                user_msg("msg_user", "continue", 1),
                Info::Assistant(Box::new(blocked)),
                model_switch(4),
            ],
            &CurrentSessionRowsOptions::new(true, SessionStatus::Idle),
        );
        assert_eq!(
            row_tags(&result.rows),
            vec!["UserMessage", "AssistantPart", "Error", "Notice"]
        );

        let mut retrying = assistant_msg("msg_retry", vec![], 2, None);
        retrying.error = Some(err("ProviderError", "rate limited"));
        retrying.retry = Some(AssistantRetry {
            attempt: PositiveInt::new(2).unwrap(),
            at: DateTimeUtcFromMillis(10),
            error: err("ProviderError", "rate limited"),
        });

        let retry = construct_current_session_rows(
            &[
                user_msg("msg_user", "retry", 1),
                Info::Assistant(Box::new(retrying)),
                model_switch(3),
            ],
            &CurrentSessionRowsOptions::new(
                true,
                SessionStatus::Retry {
                    attempt: 2,
                    next: 10.0,
                    message: "rate limited".to_owned(),
                    action: None,
                },
            ),
        );
        assert_eq!(
            row_tags(&retry.rows),
            vec!["UserMessage", "Retry", "Notice"]
        );
    }

    #[test]
    fn suppresses_an_earlier_error_when_the_turn_recovers_across_a_notice() {
        let mut failed = assistant_msg("msg_failed", vec![], 2, Some(3));
        failed.error = Some(err("ProviderError", "temporary failure"));

        let mut recovery =
            assistant_msg("msg_recovery", vec![text_part("recovered")], 5, Some(6));
        recovery.model = model::Ref {
            id: model::ID::make("next"),
            provider_id: provider::ID::make("provider"),
            variant: None,
            connection: None,
        };

        let source = vec![
            user_msg("msg_user", "recover", 1),
            Info::Assistant(Box::new(failed)),
            Info::ModelSwitched(ModelSelected {
                id: session_message::ID::make("msg_model"),
                metadata: None,
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(4),
                },
                model: model::Ref {
                    id: model::ID::make("next"),
                    provider_id: provider::ID::make("provider"),
                    variant: None,
                    connection: None,
                },
                previous: None,
            }),
            Info::Assistant(Box::new(recovery)),
        ];

        assert_eq!(
            row_tags(
                &construct_current_session_rows(
                    &source,
                    &CurrentSessionRowsOptions::new(true, SessionStatus::Idle),
                )
                .rows
            ),
            vec!["UserMessage", "Notice", "AssistantPart"]
        );
    }

    #[test]
    fn does_not_render_the_retry_error_twice() {
        let mut assistant = assistant_msg("msg_assistant", vec![], 2, None);
        assistant.error = Some(err(
            "ProviderError",
            "The provider response ended unexpectedly.",
        ));
        assistant.retry = Some(AssistantRetry {
            attempt: PositiveInt::new(2).unwrap(),
            at: DateTimeUtcFromMillis(10),
            error: err(
                "ProviderError",
                "The provider response ended unexpectedly.",
            ),
        });
        let source = vec![
            user_msg("msg_user", "retry", 1),
            Info::Assistant(Box::new(assistant)),
        ];

        let result = construct_current_session_rows(
            &source,
            &CurrentSessionRowsOptions::new(
                true,
                SessionStatus::Retry {
                    attempt: 2,
                    next: 10.0,
                    message: "The provider response ended unexpectedly.".to_owned(),
                    action: None,
                },
            ),
        );

        assert_eq!(row_tags(&result.rows), vec!["UserMessage", "Retry"]);
    }

    #[test]
    fn removes_a_failed_assistant_error_when_the_turn_continues_streaming() {
        let mut failed = assistant_msg("msg_failed", vec![], 2, Some(3));
        failed.error = Some(err("ProviderError", "temporary failure"));
        let source = vec![
            user_msg("msg_user", "recover", 1),
            Info::Assistant(Box::new(failed)),
            Info::Assistant(Box::new(assistant_msg(
                "msg_recovery",
                vec![text_part("streaming again")],
                4,
                None,
            ))),
        ];

        let result = construct_current_session_rows(
            &source,
            &CurrentSessionRowsOptions::new(true, SessionStatus::Busy),
        );

        assert_eq!(row_tags(&result.rows), vec!["UserMessage", "AssistantPart"]);
    }

    #[test]
    fn keeps_content_ids_and_groups_adjacent_context_tools() {
        let running = |id: &str, name: &str, created: i64| {
            AssistantContent::Tool(Box::new(AssistantTool {
                id: id.to_owned(),
                name: name.to_owned(),
                executed: None,
                provider_state: None,
                provider_result_state: None,
                state: ToolState::Running(ToolStateRunning {
                    input: Map::new(),
                    metadata: Map::new(),
                }),
                time: AssistantToolTime {
                    created: DateTimeUtcFromMillis(created),
                    ran: None,
                    completed: None,
                },
            }))
        };
        let streaming_question = AssistantContent::Tool(Box::new(AssistantTool {
            id: "tool_question".to_owned(),
            name: "question".to_owned(),
            executed: None,
            provider_state: None,
            provider_result_state: None,
            state: ToolState::Streaming(ToolStateStreaming {
                input: String::new(),
            }),
            time: AssistantToolTime {
                created: DateTimeUtcFromMillis(5),
                ran: None,
                completed: None,
            },
        }));

        let source = vec![
            user_msg("msg_user", "inspect", 1),
            Info::Assistant(Box::new(assistant_msg(
                "msg_assistant",
                vec![
                    text_part(" "),
                    reasoning_part("hidden", None),
                    running("tool_read", "read", 2),
                    running("tool_grep", "grep", 3),
                    running("tool_todo", "todowrite", 4),
                    streaming_question,
                    text_part("visible"),
                ],
                2,
                None,
            ))),
        ];

        let result = construct_current_session_rows(
            &source,
            &CurrentSessionRowsOptions::new(false, SessionStatus::Idle),
        );
        let groups = assistant_groups(&result.rows);

        assert_eq!(
            groups,
            vec![
                PartGroup::Context {
                    key: "context:msg_assistant:tool_read".to_owned(),
                    refs: vec![
                        PartRef {
                            message_id: "msg_assistant".to_owned(),
                            part_id: "tool_read".to_owned(),
                        },
                        PartRef {
                            message_id: "msg_assistant".to_owned(),
                            part_id: "tool_grep".to_owned(),
                        },
                    ],
                },
                PartGroup::Part {
                    key: "part:msg_assistant:msg_assistant:text:1".to_owned(),
                    r#ref: PartRef {
                        message_id: "msg_assistant".to_owned(),
                        part_id: "msg_assistant:text:1".to_owned(),
                    },
                },
            ]
        );
    }

    #[test]
    fn keeps_reads_that_load_files_outside_context_groups() {
        let read = AssistantContent::Tool(Box::new(AssistantTool {
            id: "tool_read".to_owned(),
            name: "read".to_owned(),
            executed: None,
            provider_state: None,
            provider_result_state: None,
            state: ToolState::Completed(ToolStateCompleted {
                input: json_map(json!({ "path": "packages/cli/AGENTS.md" })),
                content: vec![tool::Content::Text(tool::TextContent {
                    text: "instructions".to_owned(),
                })],
                metadata: Some(json_map(json!({ "loaded": ["packages/cli/AGENTS.md"] }))),
            }),
            time: AssistantToolTime {
                created: DateTimeUtcFromMillis(2),
                ran: Some(DateTimeUtcFromMillis(3)),
                completed: Some(DateTimeUtcFromMillis(4)),
            },
        }));
        let grep = AssistantContent::Tool(Box::new(AssistantTool {
            id: "tool_grep".to_owned(),
            name: "grep".to_owned(),
            executed: None,
            provider_state: None,
            provider_result_state: None,
            state: ToolState::Running(ToolStateRunning {
                input: Map::new(),
                metadata: Map::new(),
            }),
            time: AssistantToolTime {
                created: DateTimeUtcFromMillis(5),
                ran: None,
                completed: None,
            },
        }));

        let source = vec![
            user_msg("msg_user", "inspect", 1),
            Info::Assistant(Box::new(assistant_msg(
                "msg_assistant",
                vec![read, grep],
                2,
                None,
            ))),
        ];

        let groups = assistant_groups(
            &construct_current_session_rows(
                &source,
                &CurrentSessionRowsOptions::new(false, SessionStatus::Idle),
            )
            .rows,
        );

        assert_eq!(
            groups,
            vec![
                PartGroup::Part {
                    key: "part:msg_assistant:tool_read".to_owned(),
                    r#ref: PartRef {
                        message_id: "msg_assistant".to_owned(),
                        part_id: "tool_read".to_owned(),
                    },
                },
                PartGroup::Context {
                    key: "context:msg_assistant:tool_grep".to_owned(),
                    refs: vec![PartRef {
                        message_id: "msg_assistant".to_owned(),
                        part_id: "tool_grep".to_owned(),
                    }],
                },
            ]
        );
    }

    #[test]
    fn keeps_context_row_keys_unique_when_tool_ids_repeat_across_assistant_messages() {
        let make_assistant = |id: &str, name: &str| {
            Info::Assistant(Box::new(assistant_msg(
                id,
                vec![AssistantContent::Tool(Box::new(AssistantTool {
                    id: "tool_0".to_owned(),
                    name: name.to_owned(),
                    executed: None,
                    provider_state: None,
                    provider_result_state: None,
                    state: ToolState::Running(ToolStateRunning {
                        input: Map::new(),
                        metadata: Map::new(),
                    }),
                    time: AssistantToolTime {
                        created: DateTimeUtcFromMillis(2),
                        ran: None,
                        completed: None,
                    },
                }))],
                2,
                None,
            )))
        };

        let source = vec![
            user_msg("msg_user", "inspect", 1),
            make_assistant("msg_assistant_1", "read"),
            make_assistant("msg_assistant_2", "execute"),
            make_assistant("msg_assistant_3", "grep"),
        ];

        let mut opts = CurrentSessionRowsOptions::new(false, SessionStatus::Idle);
        opts.shell_tool_default_open = true;
        let keys = row_keys(&construct_current_session_rows(&source, &opts).rows);

        assert_eq!(
            keys,
            vec![
                "user-message:msg_user",
                "assistant-part:context:context:msg_assistant_1:tool_0",
                "assistant-part:part:part:msg_assistant_2:tool_0",
                "assistant-part:context:context:msg_assistant_3:tool_0",
            ]
        );
    }

    #[test]
    fn groups_adjacent_successful_patches_and_leaves_failed_patches_separate() {
        let completed_patch = |id: &str, created: i64, completed: i64| {
            AssistantContent::Tool(Box::new(AssistantTool {
                id: id.to_owned(),
                name: "patch".to_owned(),
                executed: None,
                provider_state: None,
                provider_result_state: None,
                state: ToolState::Completed(ToolStateCompleted {
                    input: Map::new(),
                    content: vec![tool::Content::Text(tool::TextContent {
                        text: "done".to_owned(),
                    })],
                    metadata: Some(json_map(json!({ "files": [] }))),
                }),
                time: AssistantToolTime {
                    created: DateTimeUtcFromMillis(created),
                    ran: None,
                    completed: Some(DateTimeUtcFromMillis(completed)),
                },
            }))
        };
        let running_tool = |id: &str, name: &str, created: i64| {
            AssistantContent::Tool(Box::new(AssistantTool {
                id: id.to_owned(),
                name: name.to_owned(),
                executed: None,
                provider_state: None,
                provider_result_state: None,
                state: ToolState::Running(ToolStateRunning {
                    input: Map::new(),
                    metadata: json_map(json!({ "files": [] })),
                }),
                time: AssistantToolTime {
                    created: DateTimeUtcFromMillis(created),
                    ran: None,
                    completed: None,
                },
            }))
        };
        let failed_patch = AssistantContent::Tool(Box::new(AssistantTool {
            id: "tool_patch_failed".to_owned(),
            name: "patch".to_owned(),
            executed: None,
            provider_state: None,
            provider_result_state: None,
            state: ToolState::Error(ToolStateError {
                input: Map::new(),
                error: err("ToolError", "failed"),
                content: None,
                metadata: Some(json_map(json!({ "files": [] }))),
            }),
            time: AssistantToolTime {
                created: DateTimeUtcFromMillis(5),
                ran: None,
                completed: Some(DateTimeUtcFromMillis(6)),
            },
        }));

        let source = vec![
            user_msg("msg_user", "edit", 1),
            Info::Assistant(Box::new(assistant_msg(
                "msg_assistant",
                vec![
                    completed_patch("tool_patch_1", 2, 3),
                    running_tool("tool_patch_2", "patch", 4),
                    failed_patch,
                    completed_patch("tool_patch_3", 7, 8),
                    running_tool("tool_edit_1", "edit", 9),
                    running_tool("tool_edit_2", "edit", 10),
                    running_tool("tool_write_1", "write", 11),
                ],
                2,
                Some(8),
            ))),
        ];

        let mut opts = CurrentSessionRowsOptions::new(false, SessionStatus::Idle);
        opts.edit_tool_default_open = true;
        let groups = assistant_groups(&construct_current_session_rows(&source, &opts).rows);

        assert_eq!(
            groups,
            vec![
                PartGroup::File {
                    key: "part:msg_assistant:tool_patch_1".to_owned(),
                    refs: vec![
                        PartRef {
                            message_id: "msg_assistant".to_owned(),
                            part_id: "tool_patch_1".to_owned(),
                        },
                        PartRef {
                            message_id: "msg_assistant".to_owned(),
                            part_id: "tool_patch_2".to_owned(),
                        },
                    ],
                },
                PartGroup::Part {
                    key: "part:msg_assistant:tool_patch_failed".to_owned(),
                    r#ref: PartRef {
                        message_id: "msg_assistant".to_owned(),
                        part_id: "tool_patch_failed".to_owned(),
                    },
                },
                PartGroup::File {
                    key: "part:msg_assistant:tool_patch_3".to_owned(),
                    refs: vec![
                        PartRef {
                            message_id: "msg_assistant".to_owned(),
                            part_id: "tool_patch_3".to_owned(),
                        },
                        PartRef {
                            message_id: "msg_assistant".to_owned(),
                            part_id: "tool_edit_1".to_owned(),
                        },
                        PartRef {
                            message_id: "msg_assistant".to_owned(),
                            part_id: "tool_edit_2".to_owned(),
                        },
                        PartRef {
                            message_id: "msg_assistant".to_owned(),
                            part_id: "tool_write_1".to_owned(),
                        },
                    ],
                },
            ]
        );
    }

    #[test]
    fn groups_every_consecutive_collapsed_tool_in_chronological_order() {
        let mut content: Vec<AssistantContent> = [
            "shell", "subagent", "patch", "shell", "edit", "write", "grep",
        ]
        .iter()
        .enumerate()
        .map(|(index, &name)| {
            AssistantContent::Tool(Box::new(AssistantTool {
                id: format!("tool_{index}"),
                name: name.to_owned(),
                executed: None,
                provider_state: None,
                provider_result_state: None,
                state: ToolState::Completed(ToolStateCompleted {
                    input: Map::new(),
                    content: vec![tool::Content::Text(tool::TextContent {
                        text: "done".to_owned(),
                    })],
                    metadata: Some(Map::new()),
                }),
                time: AssistantToolTime {
                    created: DateTimeUtcFromMillis(index as i64 + 2),
                    ran: None,
                    completed: Some(DateTimeUtcFromMillis(index as i64 + 3)),
                },
            }))
        })
        .collect();
        content.push(text_part("finished"));
        content.push(AssistantContent::Tool(Box::new(AssistantTool {
            id: "tool_after_text".to_owned(),
            name: "shell".to_owned(),
            executed: None,
            provider_state: None,
            provider_result_state: None,
            state: ToolState::Completed(ToolStateCompleted {
                input: Map::new(),
                content: vec![tool::Content::Text(tool::TextContent {
                    text: "done".to_owned(),
                })],
                metadata: Some(Map::new()),
            }),
            time: AssistantToolTime {
                created: DateTimeUtcFromMillis(10),
                ran: None,
                completed: Some(DateTimeUtcFromMillis(11)),
            },
        })));

        let source = vec![
            user_msg("msg_user", "work", 1),
            Info::Assistant(Box::new(assistant_msg("msg_assistant", content, 2, None))),
        ];

        let groups = assistant_groups(
            &construct_current_session_rows(
                &source,
                &CurrentSessionRowsOptions::new(false, SessionStatus::Idle),
            )
            .rows,
        );

        let types: Vec<&str> = groups.iter().map(PartGroup::kind).collect();
        assert_eq!(types, vec!["context", "part", "context"]);
        match &groups[0] {
            PartGroup::Context { refs, .. } => {
                let ids: Vec<&str> = refs.iter().map(|r| r.part_id.as_str()).collect();
                assert_eq!(
                    ids,
                    vec![
                        "tool_0", "tool_1", "tool_2", "tool_3", "tool_4", "tool_5", "tool_6"
                    ]
                );
            }
            other => panic!("expected context group, got {other:?}"),
        }
        match &groups[2] {
            PartGroup::Context { refs, .. } => {
                let ids: Vec<&str> = refs.iter().map(|r| r.part_id.as_str()).collect();
                assert_eq!(ids, vec!["tool_after_text"]);
            }
            other => panic!("expected context group, got {other:?}"),
        }
    }

    #[test]
    fn keeps_tools_expanded_by_settings_outside_collapsed_groups() {
        let cases: &[(bool, bool, &[&str])] = &[
            (false, false, &["context"]),
            (true, false, &["part", "context"]),
            (false, true, &["context", "file", "context"]),
            (true, true, &["part", "file", "context"]),
        ];

        for &(shell_open, edit_open, expected_types) in cases {
            let content: Vec<AssistantContent> = ["shell", "edit", "write", "patch", "read"]
                .iter()
                .enumerate()
                .map(|(index, &name)| {
                    AssistantContent::Tool(Box::new(AssistantTool {
                        id: format!("tool_{name}"),
                        name: name.to_owned(),
                        executed: None,
                        provider_state: None,
                        provider_result_state: None,
                        state: ToolState::Completed(ToolStateCompleted {
                            input: Map::new(),
                            content: vec![tool::Content::Text(tool::TextContent {
                                text: "done".to_owned(),
                            })],
                            metadata: Some(Map::new()),
                        }),
                        time: AssistantToolTime {
                            created: DateTimeUtcFromMillis(index as i64 + 2),
                            ran: None,
                            completed: Some(DateTimeUtcFromMillis(index as i64 + 3)),
                        },
                    }))
                })
                .collect();

            let source = vec![
                user_msg("msg_user", "work", 1),
                Info::Assistant(Box::new(assistant_msg("msg_assistant", content, 2, None))),
            ];

            let mut opts = CurrentSessionRowsOptions::new(false, SessionStatus::Idle);
            opts.shell_tool_default_open = shell_open;
            opts.edit_tool_default_open = edit_open;
            let rows = construct_current_session_rows(&source, &opts).rows;

            assert_eq!(assistant_group_types(&rows), expected_types);
        }
    }

    #[test]
    fn merges_adjacent_separate_reads_into_one_read_row_split_by_other_parts() {
        let doc = story_document(
            vec![
                story_tool("read_1", "read", "completed", json!({ "path": "src/a.ts" }), None),
                story_tool(
                    "read_2",
                    "read",
                    "running",
                    json!({ "path": "src/b.ts", "limit": 120 }),
                    None,
                ),
                reasoning_part("Keep reading.", None),
                story_tool("read_3", "read", "completed", json!({ "path": "src/c.ts" }), None),
                story_tool(
                    "read_image",
                    "read",
                    "completed",
                    json!({ "path": "src/logo.png" }),
                    None,
                ),
                story_tool(
                    "read_failed",
                    "read",
                    "error",
                    json!({ "path": "src/missing.ts" }),
                    None,
                ),
                story_tool("read_4", "read", "completed", json!({ "path": "src/d.ts" }), None),
                story_tool("read_5", "read", "completed", json!({ "path": "src/e.ts" }), None),
                story_tool("glob", "glob", "completed", json!({ "pattern": "*.ts" }), None),
                story_tool("read_6", "read", "completed", json!({ "path": "src/f.ts" }), None),
            ],
            false,
        );

        let mut opts = CurrentSessionRowsOptions::new(true, SessionStatus::Idle);
        opts.detail = Some(&TIMELINE_PRESETS[0].value);
        let rows = construct_current_session_rows(&doc.messages, &opts).rows;

        let summary: Vec<Vec<String>> = rows
            .iter()
            .filter_map(|row| match row {
                TimelineRow::AssistantPart { group, .. } => {
                    let mut entry = vec![group.kind().to_owned()];
                    match group {
                        PartGroup::Part { r#ref, .. } => entry.push(r#ref.part_id.clone()),
                        PartGroup::Context { refs, .. }
                        | PartGroup::File { refs, .. }
                        | PartGroup::Read { refs, .. } => {
                            entry.extend(refs.iter().map(|r| r.part_id.clone()));
                        }
                    }
                    Some(entry)
                }
                _ => None,
            })
            .collect();

        assert_eq!(
            summary,
            vec![
                vec!["read", "read_1", "read_2"],
                vec!["part", "msg_tool_projection_assistant:reasoning:0"],
                vec!["read", "read_3"],
                vec!["part", "read_image"],
                vec!["part", "read_failed"],
                vec!["read", "read_4", "read_5"],
                vec!["part", "glob"],
                vec!["read", "read_6"],
            ]
        );
    }

    #[test]
    fn keeps_shell_execute_subagent_in_an_existing_group_throughout_execution() {
        for name in ["shell", "execute", "subagent"] {
            let initial_doc = story_document(
                vec![story_tool("earlier", "read", "completed", json!({}), None)],
                false,
            );
            let initial = create_timeline_projection(&TimelineProjectionInput::new(
                &initial_doc.messages,
                SessionStatus::Busy,
                ReasoningMode::Hidden,
            ));

            let phases: &[(&str, Option<Map<String, Value>>)] = &[
                ("streaming", None),
                ("running", None),
                ("completed", Some(json_map(json!({ "status": "running" })))),
                ("completed", None),
                ("error", None),
            ];

            let mut previous_rows = initial.rows.clone();
            for (index, (status, metadata)) in phases.iter().enumerate() {
                let mut messages = story_document(
                    vec![story_tool("earlier", "read", "completed", json!({}), None)],
                    false,
                )
                .messages;
                let next_doc = story_document(
                    vec![story_tool("active", name, status, json!({}), metadata.clone())],
                    false,
                );
                for msg in next_doc.messages {
                    if let Info::Assistant(mut a) = msg {
                        a.id = session_message::ID::make("next-step");
                        messages.push(Info::Assistant(a));
                    }
                }

                let mut input = TimelineProjectionInput::new(
                    &messages,
                    SessionStatus::Busy,
                    ReasoningMode::Hidden,
                );
                input.previous_rows = Some(&previous_rows);
                let result = create_timeline_projection(&input);

                let groups: Vec<&TimelineRow> = result
                    .rows
                    .iter()
                    .filter(|row| matches!(row, TimelineRow::AssistantPart { .. }))
                    .collect();
                assert_eq!(groups.len(), 1);
                match groups[0] {
                    TimelineRow::AssistantPart {
                        group: PartGroup::Context { refs, .. },
                        ..
                    } => {
                        assert_eq!(
                            refs,
                            &vec![
                                PartRef {
                                    message_id: "msg_tool_projection_assistant".to_owned(),
                                    part_id: "earlier".to_owned(),
                                },
                                PartRef {
                                    message_id: "next-step".to_owned(),
                                    part_id: "active".to_owned(),
                                },
                            ]
                        );
                    }
                    other => panic!("expected context group, got {other:?}"),
                }
                assert_eq!(
                    timeline_row::key(groups[0]),
                    timeline_row::key(&initial.rows[1])
                );
                if index > 0 {
                    let prev_group = previous_rows
                        .iter()
                        .find(|row| matches!(row, TimelineRow::AssistantPart { .. }))
                        .unwrap();
                    assert_eq!(groups[0], prev_group);
                }
                previous_rows = result.rows;
            }
        }
    }

    #[test]
    fn respects_active_tool_grouping_boundaries() {
        struct Profile {
            name: &'static str,
            expanded: bool,
            separator: Option<&'static str>,
            show_reasoning: bool,
            types: &'static [&'static str],
        }

        let profiles = [
            Profile {
                name: "shell",
                expanded: true,
                separator: None,
                show_reasoning: false,
                types: &["context", "part"],
            },
            Profile {
                name: "execute",
                expanded: true,
                separator: None,
                show_reasoning: false,
                types: &["context", "part"],
            },
            Profile {
                name: "subagent",
                expanded: true,
                separator: None,
                show_reasoning: false,
                types: &["context"],
            },
            Profile {
                name: "shell",
                expanded: false,
                separator: Some("text"),
                show_reasoning: false,
                types: &["context", "part", "part"],
            },
            Profile {
                name: "shell",
                expanded: false,
                separator: Some("reasoning"),
                show_reasoning: true,
                types: &["context"],
            },
            Profile {
                name: "shell",
                expanded: false,
                separator: Some("reasoning"),
                show_reasoning: false,
                types: &["context"],
            },
        ];

        for profile in profiles {
            let mut content = vec![story_tool("earlier", "read", "completed", json!({}), None)];
            match profile.separator {
                Some("text") => content.push(text_part("Visible boundary")),
                Some("reasoning") => content.push(reasoning_part("Visible boundary", None)),
                _ => {}
            }
            content.push(story_tool("active", profile.name, "running", json!({}), None));

            let doc = story_document(content, false);
            let mut opts = CurrentSessionRowsOptions::new(profile.show_reasoning, SessionStatus::Busy);
            opts.shell_tool_default_open = profile.expanded;
            let rows = construct_current_session_rows(&doc.messages, &opts).rows;

            assert_eq!(assistant_group_types(&rows), profile.types);
        }
    }

    #[test]
    fn keeps_active_and_background_work_standalone_when_no_group_precedes_them() {
        let source = vec![
            user_msg("msg_user", "work", 1),
            Info::Assistant(Box::new(assistant_msg(
                "msg_assistant",
                vec![
                    AssistantContent::Tool(Box::new(AssistantTool {
                        id: "tool_running_shell".to_owned(),
                        name: "shell".to_owned(),
                        executed: None,
                        provider_state: None,
                        provider_result_state: None,
                        state: ToolState::Running(ToolStateRunning {
                            input: Map::new(),
                            metadata: Map::new(),
                        }),
                        time: AssistantToolTime {
                            created: DateTimeUtcFromMillis(2),
                            ran: None,
                            completed: None,
                        },
                    })),
                    AssistantContent::Tool(Box::new(AssistantTool {
                        id: "tool_background_agent".to_owned(),
                        name: "subagent".to_owned(),
                        executed: None,
                        provider_state: None,
                        provider_result_state: None,
                        state: ToolState::Completed(ToolStateCompleted {
                            input: Map::new(),
                            content: vec![tool::Content::Text(tool::TextContent {
                                text: "running".to_owned(),
                            })],
                            metadata: Some(json_map(json!({ "status": "running" }))),
                        }),
                        time: AssistantToolTime {
                            created: DateTimeUtcFromMillis(3),
                            ran: None,
                            completed: Some(DateTimeUtcFromMillis(4)),
                        },
                    })),
                    AssistantContent::Tool(Box::new(AssistantTool {
                        id: "tool_completed_shell".to_owned(),
                        name: "shell".to_owned(),
                        executed: None,
                        provider_state: None,
                        provider_result_state: None,
                        state: ToolState::Completed(ToolStateCompleted {
                            input: Map::new(),
                            content: vec![tool::Content::Text(tool::TextContent {
                                text: "done".to_owned(),
                            })],
                            metadata: Some(Map::new()),
                        }),
                        time: AssistantToolTime {
                            created: DateTimeUtcFromMillis(5),
                            ran: None,
                            completed: Some(DateTimeUtcFromMillis(6)),
                        },
                    })),
                ],
                2,
                None,
            ))),
        ];

        assert_eq!(
            assistant_group_types(
                &construct_current_session_rows(
                    &source,
                    &CurrentSessionRowsOptions::new(false, SessionStatus::Busy),
                )
                .rows
            ),
            vec!["part", "part", "context"]
        );
    }

    #[test]
    fn keeps_failed_calls_inside_a_collapsed_mixed_tool_stack() {
        let failed = |id: &str, name: &str, input: Value, message: &str, created: i64, completed: i64| {
            AssistantContent::Tool(Box::new(AssistantTool {
                id: id.to_owned(),
                name: name.to_owned(),
                executed: None,
                provider_state: None,
                provider_result_state: None,
                state: ToolState::Error(ToolStateError {
                    input: json_map(input),
                    error: err("ToolError", message),
                    content: None,
                    metadata: Some(Map::new()),
                }),
                time: AssistantToolTime {
                    created: DateTimeUtcFromMillis(created),
                    ran: None,
                    completed: Some(DateTimeUtcFromMillis(completed)),
                },
            }))
        };

        let source = vec![
            user_msg("msg_user", "search", 1),
            Info::Assistant(Box::new(assistant_msg(
                "msg_assistant",
                vec![
                    failed(
                        "tool_glob_failed",
                        "glob",
                        json!({ "pattern": "*.ts" }),
                        "Invalid tool input",
                        2,
                        3,
                    ),
                    failed(
                        "tool_grep_failed",
                        "grep",
                        json!({ "pattern": "value" }),
                        "Search timed out",
                        4,
                        5,
                    ),
                    failed(
                        "tool_shell_failed",
                        "shell",
                        json!({ "command": "exit 1" }),
                        "Command failed",
                        6,
                        7,
                    ),
                ],
                2,
                Some(8),
            ))),
        ];

        let groups = assistant_groups(
            &construct_current_session_rows(
                &source,
                &CurrentSessionRowsOptions::new(false, SessionStatus::Idle),
            )
            .rows,
        );
        assert_eq!(
            groups,
            vec![PartGroup::Context {
                key: "context:msg_assistant:tool_glob_failed".to_owned(),
                refs: vec![
                    PartRef {
                        message_id: "msg_assistant".to_owned(),
                        part_id: "tool_glob_failed".to_owned(),
                    },
                    PartRef {
                        message_id: "msg_assistant".to_owned(),
                        part_id: "tool_grep_failed".to_owned(),
                    },
                    PartRef {
                        message_id: "msg_assistant".to_owned(),
                        part_id: "tool_shell_failed".to_owned(),
                    },
                ],
            }]
        );

        let mut expanded = CurrentSessionRowsOptions::new(false, SessionStatus::Idle);
        expanded.shell_tool_default_open = true;
        assert_eq!(
            assistant_group_types(&construct_current_session_rows(&source, &expanded).rows),
            vec!["context", "part"]
        );
    }

    #[test]
    fn places_a_divider_after_interrupted_output_unless_the_turn_compacts() {
        let mut interrupted =
            assistant_msg("msg_interrupted", vec![text_part("before")], 2, Some(3));
        interrupted.error = Some(err("ExecutionInterrupted", "stopped"));

        let messages = vec![
            user_msg("msg_user", "continue", 1),
            Info::Assistant(Box::new(interrupted)),
            Info::Assistant(Box::new(assistant_msg(
                "msg_continued",
                vec![text_part("after")],
                4,
                Some(5),
            ))),
        ];

        assert_eq!(
            row_tags(
                &construct_current_session_rows(
                    &messages,
                    &CurrentSessionRowsOptions::new(true, SessionStatus::Idle),
                )
                .rows
            ),
            vec!["UserMessage", "AssistantPart", "TurnDivider", "AssistantPart"]
        );

        let compacted = vec![
            messages[0].clone(),
            messages[1].clone(),
            Info::Compaction(Box::new(Compaction::Completed(Box::new(
                CompactionCompleted {
                    id: session_message::ID::make("msg_compaction"),
                    metadata: None,
                    time: CreatedTime {
                        created: DateTimeUtcFromMillis(4),
                    },
                    reason: CompactionReason::Auto,
                    model: None,
                    provider_state: None,
                    summary: "summary".to_owned(),
                    recent: "recent".to_owned(),
                    provider_context: None,
                    cost: None,
                    tokens: None,
                },
            )))),
            messages[2].clone(),
        ];

        assert_eq!(
            row_tags(
                &construct_current_session_rows(
                    &compacted,
                    &CurrentSessionRowsOptions::new(true, SessionStatus::Idle),
                )
                .rows
            ),
            vec!["UserMessage", "AssistantPart", "Notice", "AssistantPart"]
        );
    }

    #[test]
    fn surfaces_failed_idle_errors_when_no_assistant_step_owns_the_failure() {
        let idle_failed = |created: i64, error: session_error::Error| {
            Info::Idle(Idle {
                id: session_message::ID::make("msg_idle"),
                metadata: None,
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(created),
                },
                outcome: IdleOutcome::Failed,
                error: Some(error),
            })
        };

        let pre_step = vec![
            user_msg("msg_user", "prompt", 1),
            idle_failed(
                2,
                err("provider.no-route", "Model unavailable: opencode/gpt-5.2"),
            ),
            Info::ModelSwitched(ModelSelected {
                id: session_message::ID::make("msg_model"),
                metadata: None,
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(3),
                },
                model: model::Ref {
                    id: model::ID::make("next"),
                    provider_id: provider::ID::make("provider"),
                    variant: None,
                    connection: None,
                },
                previous: None,
            }),
        ];

        let pre_step_rows = construct_current_session_rows(
            &pre_step,
            &CurrentSessionRowsOptions::new(true, SessionStatus::Idle),
        )
        .rows;
        assert_eq!(
            row_tags(&pre_step_rows),
            vec!["UserMessage", "Error", "Notice"]
        );
        assert_eq!(
            pre_step_rows[1],
            TimelineRow::Error {
                user_message_id: "msg_user".to_owned(),
                text: "Model unavailable: opencode/gpt-5.2".to_owned(),
            }
        );

        let mut between_assistant = assistant_msg(
            "msg_assistant",
            vec![story_tool("tool_read", "read", "completed", json!({}), None)],
            2,
            Some(3),
        );
        between_assistant.finish = Some(FinishReason::ToolCalls);
        let between_steps = vec![
            user_msg("msg_user", "prompt", 1),
            Info::Assistant(Box::new(between_assistant)),
            idle_failed(4, err("unknown", "Failed to execute statement")),
        ];
        assert_eq!(
            row_tags(
                &construct_current_session_rows(
                    &between_steps,
                    &CurrentSessionRowsOptions::new(true, SessionStatus::Idle),
                )
                .rows
            ),
            vec!["UserMessage", "AssistantPart", "Error"]
        );

        let mut duplicate_assistant = assistant_msg("msg_assistant", vec![], 2, Some(3));
        duplicate_assistant.finish = Some(FinishReason::Error);
        duplicate_assistant.error = Some(err(
            "provider.auth",
            "Your organization does not have access to this model.",
        ));
        let duplicate = vec![
            user_msg("msg_user", "prompt", 1),
            Info::Assistant(Box::new(duplicate_assistant)),
            idle_failed(
                4,
                err(
                    "provider.auth",
                    "Your organization does not have access to this model.",
                ),
            ),
        ];
        assert_eq!(
            row_tags(
                &construct_current_session_rows(
                    &duplicate,
                    &CurrentSessionRowsOptions::new(true, SessionStatus::Idle),
                )
                .rows
            ),
            vec!["UserMessage", "Error"]
        );

        let mut exhausted_assistant = assistant_msg("msg_assistant", vec![], 2, Some(3));
        exhausted_assistant.error = Some(err("aborted", "Step interrupted"));
        let exhausted = vec![
            user_msg("msg_user", "prompt", 1),
            Info::Assistant(Box::new(exhausted_assistant)),
            idle_failed(
                4,
                err(
                    "aborted",
                    "Execution was interrupted repeatedly and will not be resumed automatically.",
                ),
            ),
        ];
        let exhausted_rows = construct_current_session_rows(
            &exhausted,
            &CurrentSessionRowsOptions::new(true, SessionStatus::Idle),
        )
        .rows;
        assert_eq!(
            exhausted_rows.last(),
            Some(&TimelineRow::Error {
                user_message_id: "msg_user".to_owned(),
                text: "Execution was interrupted repeatedly and will not be resumed automatically."
                    .to_owned(),
            })
        );
    }
}
