//! 1:1 port of `packages/gui-extensions/src/debug/metrics.ts`.

use crate::schema::session_message::{AssistantContent, Info as SessionMessageInfo};
use crate::schema::token_usage::Info as TokenUsageInfo;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ProviderMetricEvent {
    #[serde(rename = "session.step.started")]
    StepStarted {
        created: i64,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: String,
        started: i64,
    },
    #[serde(rename = "session.step.streamed")]
    StepStreamed {
        created: i64,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: String,
    },
    #[serde(rename = "session.step.ended")]
    StepEnded {
        created: i64,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        tokens: Option<TokenUsageInfo>,
    },
    #[serde(rename = "session.step.failed")]
    StepFailed {
        created: i64,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        tokens: Option<TokenUsageInfo>,
    },
    #[serde(rename = "session.text.started")]
    TextStarted {
        created: i64,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: String,
    },
    #[serde(rename = "session.reasoning.started")]
    ReasoningStarted {
        created: i64,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: String,
    },
    #[serde(rename = "session.tool.input.started")]
    ToolInputStarted {
        created: i64,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: String,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProviderMetrics {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tps: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ttft: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ttfa: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub e2e: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
struct Attempt {
    assistant_message_id: String,
    started: i64,
    first: Option<i64>,
    answer: Option<i64>,
    streamed: Option<i64>,
    tokens: Option<TokenUsageInfo>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProviderMetricState {
    attempt: Option<Attempt>,
    pub latest: Option<ProviderMetrics>,
}

pub fn is_provider_metric_event(event_type: &str) -> bool {
    matches!(
        event_type,
        "session.step.started"
            | "session.step.streamed"
            | "session.step.ended"
            | "session.step.failed"
            | "session.text.started"
            | "session.reasoning.started"
            | "session.tool.input.started"
    )
}

pub fn apply_provider_metric_event(state: &mut ProviderMetricState, event: &ProviderMetricEvent) {
    if let ProviderMetricEvent::StepStarted {
        assistant_message_id,
        started,
        ..
    } = event
    {
        state.attempt = Some(Attempt {
            assistant_message_id: assistant_message_id.clone(),
            started: *started,
            first: None,
            answer: None,
            streamed: None,
            tokens: None,
        });
        return;
    }

    let Some(ref mut attempt) = state.attempt else {
        return;
    };

    match event {
        ProviderMetricEvent::TextStarted {
            created,
            assistant_message_id,
        } => {
            if *assistant_message_id != attempt.assistant_message_id {
                return;
            }
            if attempt.first.is_none() {
                attempt.first = Some(*created);
            }
            if attempt.answer.is_none() {
                attempt.answer = Some(*created);
            }
        }
        ProviderMetricEvent::ReasoningStarted {
            created,
            assistant_message_id,
        }
        | ProviderMetricEvent::ToolInputStarted {
            created,
            assistant_message_id,
        } => {
            if *assistant_message_id != attempt.assistant_message_id {
                return;
            }
            if attempt.first.is_none() {
                attempt.first = Some(*created);
            }
        }
        ProviderMetricEvent::StepStreamed {
            created,
            assistant_message_id,
        } => {
            if *assistant_message_id != attempt.assistant_message_id {
                return;
            }
            attempt.streamed = Some(*created);
        }
        ProviderMetricEvent::StepEnded {
            assistant_message_id,
            tokens,
            ..
        }
        | ProviderMetricEvent::StepFailed {
            assistant_message_id,
            tokens,
            ..
        } => {
            if *assistant_message_id != attempt.assistant_message_id {
                return;
            }
            // Interrupted or failed attempts without usage would publish misleading partial numbers.
            let Some(tokens) = *tokens else {
                return;
            };
            if attempt.first.is_none() || attempt.streamed.is_none() {
                return;
            }
            attempt.tokens = Some(tokens);
            state.latest = Some(attempt_metrics(attempt));
        }
        ProviderMetricEvent::StepStarted { .. } => unreachable!(),
    }
}

/// Baseline from already-loaded history. Text parts carry no start timestamp yet, so TTFT, TTFA,
/// and TPS stay unavailable for text-first requests until a live request supplies them.
pub fn projected_provider_metrics(messages: &[SessionMessageInfo]) -> Option<ProviderMetrics> {
    let message = messages.iter().rev().find_map(|item| match item {
        SessionMessageInfo::Assistant(assistant)
            if assistant.time.streamed.is_some() && assistant.tokens.is_some() =>
        {
            Some(assistant)
        }
        _ => None,
    })?;

    // Content is chronological; only a non-text head carries the first-output time.
    let first = match message.content.first() {
        Some(AssistantContent::Reasoning(r)) => r.time.map(|t| t.created.0),
        Some(AssistantContent::Tool(t)) => Some(t.time.created.0),
        _ => None,
    };

    // Reasoning ends when the answer starts, so a reasoning part right before the first text
    // approximates the live `session.text.started` timestamp.
    let text_idx = message
        .content
        .iter()
        .position(|item| matches!(item, AssistantContent::Text(_)));
    let answer = match (first, text_idx) {
        (Some(_), Some(idx)) if idx > 0 => match &message.content[idx - 1] {
            AssistantContent::Reasoning(r) => r.time.and_then(|t| t.completed.map(|c| c.0)),
            _ => None,
        },
        _ => None,
    };

    Some(attempt_metrics(&Attempt {
        assistant_message_id: message.id.as_str().to_string(),
        started: message.time.created.0,
        first,
        answer,
        streamed: message.time.streamed.map(|s| s.0),
        tokens: message.tokens,
    }))
}

fn attempt_metrics(attempt: &Attempt) -> ProviderMetrics {
    let ttft = elapsed(Some(attempt.started), attempt.first);
    let ttfa = elapsed(Some(attempt.started), attempt.answer);
    let e2e = elapsed(Some(attempt.started), attempt.streamed);
    // Output tokens exclude reasoning, so measure them from the answer start when one exists.
    let generation = elapsed(attempt.answer.or(attempt.first), attempt.streamed);
    let output = attempt.tokens.map(|t| t.output);
    let tps = match (generation, output) {
        (Some(gen_ms), Some(out)) if gen_ms > 0.0 && out > 0.0 => Some(out / (gen_ms / 1_000.0)),
        _ => None,
    };
    ProviderMetrics {
        tps,
        ttft,
        ttfa,
        e2e,
    }
}

fn elapsed(start: Option<i64>, end: Option<i64>) -> Option<f64> {
    let (s, e) = (start?, end?);
    Some((e - s).max(0) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::agent;
    use crate::schema::model;
    use crate::schema::provider;
    use crate::schema::schema::DateTimeUtcFromMillis;
    use crate::schema::session_message::{
        self, Assistant, AssistantReasoning, AssistantText, AssistantTime, CreatedTime, SpanTime,
        User,
    };
    use crate::schema::token_usage::CacheUsage;

    #[test]
    fn calculates_provider_response_metrics_from_durable_events() {
        let events = [
            ProviderMetricEvent::StepStarted {
                created: 1_000,
                assistant_message_id: "msg_assistant".to_string(),
                started: 1_000,
            },
            ProviderMetricEvent::ReasoningStarted {
                created: 1_300,
                assistant_message_id: "msg_assistant".to_string(),
            },
            ProviderMetricEvent::TextStarted {
                created: 1_800,
                assistant_message_id: "msg_assistant".to_string(),
            },
            ProviderMetricEvent::StepStreamed {
                created: 3_800,
                assistant_message_id: "msg_assistant".to_string(),
            },
            ProviderMetricEvent::StepEnded {
                created: 4_000,
                assistant_message_id: "msg_assistant".to_string(),
                tokens: Some(TokenUsageInfo {
                    input: 200.0,
                    output: 100.0,
                    reasoning: 20.0,
                    cache: CacheUsage {
                        read: 0.0,
                        write: 0.0,
                    },
                }),
            },
        ];

        let mut state = ProviderMetricState::default();
        for event in &events {
            apply_provider_metric_event(&mut state, event);
        }

        assert_eq!(
            state.latest,
            Some(ProviderMetrics {
                tps: Some(50.0),
                ttft: Some(300.0),
                ttfa: Some(800.0),
                e2e: Some(2_800.0),
            })
        );
    }

    #[test]
    fn derives_a_baseline_from_latest_completed_projected_request() {
        let assistant = Assistant {
            id: session_message::ID::make("msg_assistant"),
            metadata: None,
            agent: agent::ID::make("build"),
            model: model::Ref {
                id: model::ID::make("model"),
                provider_id: provider::ID::make("provider"),
                connection: None,
                variant: None,
            },
            content: vec![
                AssistantContent::Reasoning(AssistantReasoning {
                    text: "Think".to_string(),
                    state: None,
                    time: Some(SpanTime {
                        created: DateTimeUtcFromMillis(1_300),
                        completed: Some(DateTimeUtcFromMillis(1_700)),
                    }),
                }),
                AssistantContent::Text(AssistantText {
                    text: "Answer".to_string(),
                    state: None,
                }),
            ],
            snapshot: None,
            finish: None,
            raw_finish: None,
            provider_state: None,
            cost: None,
            cost_assessment: None,
            tokens: Some(TokenUsageInfo {
                input: 200.0,
                output: 100.0,
                reasoning: 20.0,
                cache: CacheUsage {
                    read: 0.0,
                    write: 0.0,
                },
            }),
            retry: None,
            error: None,
            time: AssistantTime {
                created: DateTimeUtcFromMillis(1_000),
                first: None,
                streamed: Some(DateTimeUtcFromMillis(3_800)),
                completed: Some(DateTimeUtcFromMillis(4_000)),
            },
        };

        let mut running = assistant.clone();
        running.id = session_message::ID::make("msg_running");
        running.tokens = None;
        running.time = AssistantTime {
            created: DateTimeUtcFromMillis(5_000),
            first: None,
            streamed: None,
            completed: None,
        };

        let messages = vec![
            SessionMessageInfo::User(User {
                id: session_message::ID::make("msg_user"),
                metadata: None,
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(1),
                },
                text: "Hi".to_string(),
                files: None,
                agents: None,
                skills: None,
            }),
            SessionMessageInfo::Assistant(Box::new(assistant)),
            SessionMessageInfo::Assistant(Box::new(running)),
        ];

        // Reasoning ended at 1_700, so TPS spans 1_700 -> 3_800 = 100 / 2.1s.
        assert_eq!(
            projected_provider_metrics(&messages),
            Some(ProviderMetrics {
                tps: Some(100.0 / 2.1),
                ttft: Some(300.0),
                ttfa: Some(700.0),
                e2e: Some(2_800.0),
            })
        );
    }
}
