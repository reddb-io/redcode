//! 1:1 port of `packages/app/src/session/design/state.ts`.

use crate::schema::session_message::{AssistantContent, Info as SessionMessageInfo, ToolState};
use crate::util::design_round_summary::{AnnouncedTool, AnnouncedToolState, announced_ordinals};
use std::collections::BTreeMap;

/// Revision numbers (R7) the session's own `design_preview` and `design_history` results announced.
pub fn design_ordinals(messages: &[SessionMessageInfo]) -> BTreeMap<String, i64> {
    let tools: Vec<AnnouncedTool> = messages
        .iter()
        .filter_map(|message| match message {
            SessionMessageInfo::Assistant(assistant) => Some(assistant),
            _ => None,
        })
        .flat_map(|assistant| assistant.content.iter())
        .filter_map(|content| match content {
            AssistantContent::Tool(tool) => {
                let (status, metadata) = match &tool.state {
                    ToolState::Streaming(_) => ("streaming", None),
                    ToolState::Running(r) => ("running", Some(r.metadata.clone())),
                    ToolState::Completed(c) => ("completed", c.metadata.clone()),
                    ToolState::Error(e) => ("error", e.metadata.clone()),
                };
                Some(AnnouncedTool {
                    name: tool.name.clone(),
                    state: AnnouncedToolState {
                        status: status.to_string(),
                        metadata,
                    },
                })
            }
            _ => None,
        })
        .collect();

    announced_ordinals(&tools)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::agent;
    use crate::schema::model;
    use crate::schema::provider;
    use crate::schema::schema::DateTimeUtcFromMillis;
    use crate::schema::session_message::{
        self, Assistant, AssistantTime, AssistantTool, AssistantToolTime, ToolStateCompleted,
    };
    use crate::schema::tool;
    use serde_json::{Map, json};

    #[test]
    fn reads_the_revision_numbers_the_agents_publishes_announced() {
        let mut metadata = Map::new();
        metadata.insert("designID".to_string(), json!("design_a"));
        metadata.insert("revision".to_string(), json!("rev_2"));
        metadata.insert("ordinal".to_string(), json!(2));

        let message = SessionMessageInfo::Assistant(Box::new(Assistant {
            id: session_message::ID::make("a1"),
            metadata: None,
            agent: agent::ID::make("design"),
            model: model::Ref {
                id: model::ID::make("model"),
                provider_id: provider::ID::make("provider"),
                connection: None,
                variant: None,
            },
            content: vec![AssistantContent::Tool(Box::new(AssistantTool {
                id: "call_1".to_string(),
                name: "design_preview".to_string(),
                executed: None,
                provider_state: None,
                provider_result_state: None,
                time: AssistantToolTime {
                    created: DateTimeUtcFromMillis(1),
                    ran: None,
                    completed: None,
                },
                state: ToolState::Completed(ToolStateCompleted {
                    input: Map::new(),
                    content: vec![tool::Content::Text(tool::TextContent {
                        text: "Published revision R2".to_string(),
                    })],
                    metadata: Some(metadata),
                }),
            }))],
            snapshot: None,
            finish: None,
            raw_finish: None,
            provider_state: None,
            cost: None,
            cost_assessment: None,
            tokens: None,
            retry: None,
            error: None,
            time: AssistantTime {
                created: DateTimeUtcFromMillis(1),
                first: None,
                streamed: None,
                completed: None,
            },
        }));

        let ordinals = design_ordinals(&[message]);
        assert_eq!(ordinals.get("rev_2"), Some(&2));
        assert_eq!(ordinals.get("rev_1"), None);
    }
}
