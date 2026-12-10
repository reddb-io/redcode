//! 1:1 port of `packages/app/src/session/timeline/projection.ts`.

pub use crate::session_ui::timeline::projection::{
    ReactiveTimelineProjection, ReactiveTimelineProjectionInput,
    create_reactive_timeline_projection, reuse_timeline_rows,
};

pub fn create_timeline_projection(
    input: &ReactiveTimelineProjectionInput<'_>,
) -> ReactiveTimelineProjection {
    create_reactive_timeline_projection(input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::agent;
    use crate::schema::model;
    use crate::schema::provider;
    use crate::schema::schema::{DateTimeUtcFromMillis, PositiveInt};
    use crate::schema::session_error;
    use crate::schema::session_message::{
        self, Assistant, AssistantContent, AssistantReasoning, AssistantRetry, AssistantText,
        AssistantTime, AssistantTool, AssistantToolTime, CreatedTime, Info, SpanTime, Synthetic,
        ToolState, ToolStateCompleted, ToolStateRunning, User,
    };
    use crate::schema::tool;
    use crate::session_ui::timeline::projection::{
        ReasoningMode, SessionStatus, TimelineRow, timeline,
    };
    use crate::session_ui::timeline::timeline_row;
    use serde_json::{Map, json};
    use std::collections::HashSet;

    fn assistant(id: &str, content: Vec<AssistantContent>) -> Info {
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
                created: DateTimeUtcFromMillis(2),
                first: None,
                streamed: None,
                completed: None,
            },
        }))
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

    fn text_part(text: &str) -> AssistantContent {
        AssistantContent::Text(AssistantText {
            text: text.to_owned(),
            state: None,
        })
    }

    fn reasoning_part(text: &str, created: i64, completed: Option<i64>) -> AssistantContent {
        AssistantContent::Reasoning(AssistantReasoning {
            text: text.to_owned(),
            state: None,
            time: Some(SpanTime {
                created: DateTimeUtcFromMillis(created),
                completed: completed.map(DateTimeUtcFromMillis),
            }),
        })
    }

    fn map_of(value: serde_json::Value) -> Map<String, serde_json::Value> {
        value.as_object().cloned().unwrap_or_default()
    }

    fn completed_tool(id: &str, name: &str, text: &str, metadata: Map<String, serde_json::Value>) -> AssistantContent {
        AssistantContent::Tool(Box::new(AssistantTool {
            id: id.to_owned(),
            name: name.to_owned(),
            executed: None,
            provider_state: None,
            provider_result_state: None,
            state: ToolState::Completed(ToolStateCompleted {
                input: Map::new(),
                content: vec![tool::Content::Text(tool::TextContent {
                    text: text.to_owned(),
                })],
                metadata: Some(metadata),
            }),
            time: AssistantToolTime {
                created: DateTimeUtcFromMillis(1),
                ran: None,
                completed: None,
            },
        }))
    }

    fn running_tool(id: &str, name: &str) -> AssistantContent {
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
                created: DateTimeUtcFromMillis(1),
                ran: None,
                completed: None,
            },
        }))
    }

    fn run_for_factory(
        factory: fn(&ReactiveTimelineProjectionInput<'_>) -> ReactiveTimelineProjection,
    ) {
        // Test 1: crosses the renderable boundary on text deltas while retaining live content.
        let mut messages = vec![
            user_msg("old", "history", 0),
            assistant("old-answer", vec![text_part("History remains visible.")]),
            user_msg("user", "question", 1),
            assistant("answer", vec![text_part("")]),
        ];

        let project = |msgs: &[Info], prev: Option<&[TimelineRow]>| {
            factory(&ReactiveTimelineProjectionInput {
                session_messages: msgs,
                status: SessionStatus::Busy,
                reasoning_mode: ReasoningMode::Compact,
                shell_tool_default_open: false,
                edit_tool_default_open: false,
                timeline_detail: None,
                pending_input_ids: None,
                queued_compaction_ids: &[],
                previous_rows: prev,
                turns: None,
            })
        };

        let set_text = |msgs: &mut [Info], text: &str| {
            if let Info::Assistant(ref mut a) = msgs[3]
                && let AssistantContent::Text(ref mut t) = a.content[0]
            {
                t.text = text.to_owned();
            }
        };

        let empty = project(&messages, None);
        set_text(&mut messages, " \n\t");
        let still_empty = project(&messages, Some(&empty.rows));
        assert_eq!(still_empty.rows, empty.rows);

        set_text(&mut messages, "The first visible answer.");
        let visible = project(&messages, Some(&still_empty.rows));
        assert_eq!(visible.rows.len(), empty.rows.len() + 1);

        set_text(&mut messages, "The first visible answer. More streamed words.");
        let streamed = project(&messages, Some(&visible.rows));
        assert_eq!(streamed.rows, visible.rows);
        assert_eq!(
            timeline::resolve_content(streamed.message_by_id.get("answer"), "answer:text:0"),
            Some(&text_part("The first visible answer. More streamed words."))
        );

        set_text(&mut messages, "");
        let cleared = project(&messages, Some(&streamed.rows));
        assert_eq!(cleared.rows, empty.rows);

        // Test 2: matches full construction through grouping, notices, history and preference transitions.
        let mut state_messages = vec![assistant(
            "answer",
            vec![
                reasoning_part("Inspect the source", 1, None),
                completed_tool("read", "read", "read", Map::new()),
                text_part(""),
                running_tool("shell", "shell"),
                running_tool("question", "question"),
            ],
        )];
        let mut status = SessionStatus::Busy;
        let mut reasoning = ReasoningMode::Compact;
        let mut shell_open = false;
        let mut edit_open = false;
        let mut pending: HashSet<String> = HashSet::new();
        let mut previous: Option<Vec<TimelineRow>> = None;
        let mut prev_proj_rows: Option<Vec<TimelineRow>> = None;

        let mut verify = |msgs: &[Info],
                          st: &SessionStatus,
                          rm: ReasoningMode,
                          sh: bool,
                          ed: bool,
                          pend: &HashSet<String>| {
            let proj = factory(&ReactiveTimelineProjectionInput {
                session_messages: msgs,
                status: st.clone(),
                reasoning_mode: rm,
                shell_tool_default_open: sh,
                edit_tool_default_open: ed,
                timeline_detail: None,
                pending_input_ids: Some(pend),
                queued_compaction_ids: &[],
                previous_rows: prev_proj_rows.as_deref(),
                turns: None,
            });
            let full = timeline::construct_session_message_rows(
                msgs,
                rm != ReasoningMode::Hidden,
                st,
                Some(pend),
                sh,
                ed,
                |content, show_reasoning, detail| match content {
                    AssistantContent::Text(t) => !t.text.trim().is_empty(),
                    AssistantContent::Reasoning(r) => show_reasoning && !r.text.trim().is_empty(),
                    AssistantContent::Tool(tool) => {
                        let _ = detail;
                        if tool.name == "todowrite" {
                            false
                        } else if tool.name == "question" {
                            !matches!(tool.state, ToolState::Streaming(_) | ToolState::Running(_))
                        } else {
                            true
                        }
                    }
                },
                None,
                &[],
            );
            let next_prev = reuse_timeline_rows(previous.as_deref(), full.rows);
            assert_eq!(proj.rows, next_prev);
            assert_eq!(proj.active_message_id, full.active_message_id);
            for (index, row) in next_prev.iter().enumerate() {
                let first_idx = next_prev
                    .iter()
                    .position(|item| item.user_message_id() == row.user_message_id())
                    .unwrap();
                let last_idx = next_prev
                    .iter()
                    .rposition(|item| item.user_message_id() == row.user_message_id())
                    .unwrap();
                assert_eq!(
                    proj.message_row_index.get(row.user_message_id()),
                    Some(&first_idx)
                );
                assert_eq!(
                    proj.message_last_row_index.get(row.user_message_id()),
                    Some(&last_idx)
                );
                assert_eq!(
                    proj.row_by_key.get(&timeline_row::key(row)),
                    Some(&proj.rows[index])
                );
            }
            previous = Some(next_prev);
            prev_proj_rows = Some(proj.rows.clone());
            proj
        };

        let mutate_answer = |msgs: &mut [Info], f: &dyn Fn(&mut Assistant)| {
            for msg in msgs.iter_mut() {
                if let Info::Assistant(a) = msg
                    && a.id.as_str() == "answer"
                {
                    f(a);
                }
            }
        };

        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);
        mutate_answer(&mut state_messages, &|a| {
            if let AssistantContent::Text(ref mut t) = a.content[2] {
                t.text = "Split the context group".to_owned();
            }
        });
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);

        mutate_answer(&mut state_messages, &|a| {
            if let AssistantContent::Text(ref mut t) = a.content[2] {
                t.text = " \n".to_owned();
            }
        });
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);

        mutate_answer(&mut state_messages, &|a| {
            if let AssistantContent::Reasoning(ref mut r) = a.content[0] {
                r.text.push_str(" and its callers");
            }
        });
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);

        reasoning = ReasoningMode::Hidden;
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);
        reasoning = ReasoningMode::Full;
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);

        mutate_answer(&mut state_messages, &|a| {
            if let AssistantContent::Tool(ref mut tool) = a.content[1]
                && let ToolState::Completed(ref mut c) = tool.state
            {
                c.metadata = Some(map_of(json!({ "loaded": ["src/example.ts"] })));
            }
        });
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);

        mutate_answer(&mut state_messages, &|a| {
            if let AssistantContent::Tool(ref mut tool) = a.content[3] {
                tool.state = ToolState::Completed(ToolStateCompleted {
                    input: Map::new(),
                    content: vec![tool::Content::Text(tool::TextContent {
                        text: "ok".to_owned(),
                    })],
                    metadata: Some(Map::new()),
                });
            }
        });
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);

        shell_open = true;
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);

        mutate_answer(&mut state_messages, &|a| {
            if let AssistantContent::Tool(ref mut tool) = a.content[4] {
                tool.state = ToolState::Completed(ToolStateCompleted {
                    input: Map::new(),
                    content: vec![tool::Content::Text(tool::TextContent {
                        text: "answered".to_owned(),
                    })],
                    metadata: Some(Map::new()),
                });
            }
        });
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);

        mutate_answer(&mut state_messages, &|a| {
            a.content.push(completed_tool(
                "edit",
                "edit",
                "edited",
                map_of(json!({ "files": [{ "status": "deleted" }] })),
            ));
        });
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);

        edit_open = true;
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);

        mutate_answer(&mut state_messages, &|a| {
            if let Some(AssistantContent::Tool(tool)) = a.content.last_mut()
                && let ToolState::Completed(ref mut c) = tool.state
            {
                c.metadata = Some(map_of(json!({ "files": [{ "status": "modified" }] })));
            }
        });
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);

        mutate_answer(&mut state_messages, &|a| {
            a.content.push(reasoning_part("Working", 3, None));
        });
        let p = verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);
        assert!(matches!(p.rows.last(), Some(TimelineRow::Thinking { .. })));

        mutate_answer(&mut state_messages, &|a| {
            if let Some(AssistantContent::Reasoning(r)) = a.content.last_mut() {
                r.time = Some(SpanTime {
                    created: DateTimeUtcFromMillis(3),
                    completed: Some(DateTimeUtcFromMillis(4)),
                });
            }
        });
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);

        mutate_answer(&mut state_messages, &|a| {
            a.retry = Some(AssistantRetry {
                attempt: PositiveInt::new(1).unwrap(),
                at: DateTimeUtcFromMillis(3),
                error: session_error::Error {
                    r#type: "Retry".to_owned(),
                    message: "retry".to_owned(),
                    status: None,
                    response: None,
                    provider: None,
                    model: None,
                    url: None,
                },
            });
        });
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);

        mutate_answer(&mut state_messages, &|a| {
            a.retry = None;
            a.error = Some(session_error::Error {
                r#type: "Interrupted".to_owned(),
                message: "stopped".to_owned(),
                status: None,
                response: None,
                provider: None,
                model: None,
                url: None,
            });
        });
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);

        mutate_answer(&mut state_messages, &|a| {
            a.error = Some(session_error::Error {
                r#type: "Error".to_owned(),
                message: "failed".to_owned(),
                status: None,
                response: None,
                provider: None,
                model: None,
                url: None,
            });
        });
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);

        mutate_answer(&mut state_messages, &|a| {
            a.error = None;
            a.time.completed = Some(DateTimeUtcFromMillis(5));
        });
        status = SessionStatus::Idle;
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);

        state_messages.insert(0, user_msg("user", "Earlier page", 0));
        let p = verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);
        assert_eq!(
            p.assistant_messages_by_parent
                .get("user")
                .and_then(|v| v.first())
                .map(|m| m.id.as_str()),
            Some("answer")
        );
        assert_eq!(
            p.user_context_by_id.get("user").map(|c| c.agent.as_str()),
            Some("build")
        );

        state_messages.push(Info::Synthetic(Synthetic {
            id: session_message::ID::make("notice"),
            metadata: None,
            time: CreatedTime {
                created: DateTimeUtcFromMillis(6),
            },
            text: "hidden".to_owned(),
            description: None,
        }));
        state_messages.push(assistant("later", vec![text_part("Later work")]));
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);

        for msg in &mut state_messages {
            if let Info::Synthetic(s) = msg
                && s.id.as_str() == "notice"
            {
                s.description = Some("Visible notice".to_owned());
            }
        }
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);

        state_messages.push(user_msg("pending", "Steer", 8));
        pending.insert("pending".to_owned());
        let p = verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);
        assert_eq!(p.active_message_id.as_deref(), Some("user"));

        pending.clear();
        let p = verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);
        assert_eq!(p.active_message_id.as_deref(), Some("pending"));

        let all = state_messages.clone();
        state_messages.truncate(2);
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);

        state_messages = all;
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);

        mutate_answer(&mut state_messages, &|a| {
            a.content = vec![text_part("Replacement")];
        });
        state_messages.clear();
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);

        state_messages = vec![assistant("new-session", vec![text_part("New session")])];
        verify(&state_messages, &status, reasoning, shell_open, edit_open, &pending);
    }

    #[test]
    fn app_and_reactive_timeline_projections_match_full_construction() {
        run_for_factory(create_timeline_projection);
        run_for_factory(create_reactive_timeline_projection);
    }
}
