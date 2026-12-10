//! 1:1 port of `packages/app/src/session/timeline/controller-projection.ts`.

use crate::schema::session_inbox::{Delivery, Info as SessionInboxInfo};
use crate::schema::session_message::{IdleOutcome, Info as SessionMessageInfo, User as SessionMessageUser};
use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

fn message_id(message: &SessionMessageInfo) -> &str {
    match message {
        SessionMessageInfo::AgentSwitched(m) => m.id.as_str(),
        SessionMessageInfo::ModelSwitched(m) => m.id.as_str(),
        SessionMessageInfo::LocationSwitched(m) => m.id.as_str(),
        SessionMessageInfo::User(m) => m.id.as_str(),
        SessionMessageInfo::Synthetic(m) => m.id.as_str(),
        SessionMessageInfo::System(m) => m.id.as_str(),
        SessionMessageInfo::Skill(m) => m.id.as_str(),
        SessionMessageInfo::Shell(m) => m.id.as_str(),
        SessionMessageInfo::Assistant(m) => m.id.as_str(),
        SessionMessageInfo::Compaction(m) => match m.as_ref() {
            crate::schema::session_message::Compaction::Running(c) => c.id.as_str(),
            crate::schema::session_message::Compaction::Completed(c) => c.id.as_str(),
            crate::schema::session_message::Compaction::Failed(c) => c.id.as_str(),
        },
        SessionMessageInfo::Idle(m) => m.id.as_str(),
    }
}

pub fn apply_timeline_message_handoff(
    messages: &[SessionMessageInfo],
    handoff: Option<&SessionMessageUser>,
) -> Vec<SessionMessageInfo> {
    let Some(handoff) = handoff else {
        return messages.to_vec();
    };
    let index = messages
        .iter()
        .position(|message| message_id(message) == handoff.id.as_str());

    let Some(index) = index else {
        let mut out = messages.to_vec();
        out.push(SessionMessageInfo::User(handoff.clone()));
        return out;
    };

    let SessionMessageInfo::User(ref existing) = messages[index] else {
        return messages.to_vec();
    };
    if existing.files.as_ref().is_some_and(|f| !f.is_empty()) {
        return messages.to_vec();
    }

    messages
        .iter()
        .enumerate()
        .map(|(current, item)| {
            if current == index {
                let mut updated = existing.clone();
                updated.files = handoff.files.clone();
                SessionMessageInfo::User(updated)
            } else {
                item.clone()
            }
        })
        .collect()
}

pub fn visible_timeline_messages(
    messages: &[SessionMessageInfo],
    pending: &[SessionInboxInfo],
    revert_message_id: Option<&str>,
) -> Vec<SessionMessageInfo> {
    let queued: HashSet<&str> = pending
        .iter()
        .filter_map(|item| match item {
            SessionInboxInfo::User(u) if u.delivery == Delivery::Queue => Some(u.id.as_str()),
            _ => None,
        })
        .collect();

    let inputs: HashSet<&str> = pending
        .iter()
        .filter_map(|item| match item {
            SessionInboxInfo::User(u) if u.delivery == Delivery::Steer => Some(u.id.as_str()),
            SessionInboxInfo::Synthetic(s) => Some(s.id.as_str()),
            _ => None,
        })
        .collect();

    if queued.is_empty() && inputs.is_empty() && revert_message_id.is_none() {
        return messages.to_vec();
    }

    let visible: Vec<SessionMessageInfo> = messages
        .iter()
        .filter(|message| {
            let id = message_id(message);
            !queued.contains(id) && revert_message_id.is_none_or(|rev| id < rev)
        })
        .cloned()
        .collect();

    if inputs.is_empty() {
        return visible;
    }

    // Undelivered inputs do not own assistant work, so they stay below the active work like the TUI.
    // A pre-promotion failure ends in a failed idle marker with no assistant work, so keep that marker
    // after the input that triggered it.
    if let Some(tail @ SessionMessageInfo::Idle(idle)) = visible.last()
        && idle.outcome == IdleOutcome::Failed
    {
        let rest = &visible[..visible.len() - 1];
        let start = rest
            .iter()
            .rposition(|message| matches!(message, SessionMessageInfo::Idle(_)))
            .map_or(0, |idx| idx + 1);
        let segment = &rest[start..];

        if segment.iter().any(|m| inputs.contains(message_id(m)))
            && !segment
                .iter()
                .any(|m| matches!(m, SessionMessageInfo::Assistant(_)))
        {
            let mut out = Vec::with_capacity(visible.len());
            out.extend(
                rest.iter()
                    .filter(|m| !inputs.contains(message_id(m)))
                    .cloned(),
            );
            out.extend(
                rest.iter()
                    .filter(|m| inputs.contains(message_id(m)))
                    .cloned(),
            );
            out.push(tail.clone());
            return out;
        }
    }

    let mut out = Vec::with_capacity(visible.len());
    out.extend(
        visible
            .iter()
            .filter(|m| !inputs.contains(message_id(m)))
            .cloned(),
    );
    out.extend(
        visible
            .iter()
            .filter(|m| inputs.contains(message_id(m)))
            .cloned(),
    );
    out
}

static SUBAGENT_SUFFIX_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s+\(@[^)]+ subagent\)$").unwrap());

pub struct TimelineChildTitleInput<'a> {
    pub parent_id: Option<&'a str>,
    pub task_description: Option<&'a str>,
    pub title: Option<&'a str>,
    pub fallback: &'a str,
}

pub fn timeline_child_title(input: TimelineChildTitleInput<'_>) -> String {
    if input.parent_id.is_none_or(str::is_empty) {
        return input.title.unwrap_or("").to_string();
    }

    if let Some(desc) = input.task_description.filter(|d| !d.is_empty()) {
        return desc.to_string();
    }

    if let Some(title) = input.title {
        let stripped = SUBAGENT_SUFFIX_RE.replace(title, "");
        if !stripped.is_empty() {
            return stripped.into_owned();
        }
    }

    input.fallback.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::agent;
    use crate::schema::model;
    use crate::schema::prompt::{Base64, FileAttachment, FileSource};
    use crate::schema::provider;
    use crate::schema::schema::DateTimeUtcFromMillis;
    use crate::schema::session_error;
    use crate::schema::session_id::SessionID;
    use crate::schema::session_inbox::{
        EnqueuedTime, Synthetic as InboxSynthetic, SyntheticPayload, User as InboxUser, UserPayload,
    };
    use crate::schema::session_message::{
        self, Assistant, AssistantContent, AssistantTime, AssistantTool, AssistantToolTime,
        CreatedTime, Idle, Synthetic as MsgSynthetic, ToolState, ToolStateCompleted,
    };
    use crate::schema::tool;
    use serde_json::{Map, json};

    fn user_msg(id: &str, text: &str, created: i64) -> SessionMessageInfo {
        SessionMessageInfo::User(SessionMessageUser {
            id: session_message::ID::make(id),
            metadata: None,
            time: CreatedTime {
                created: DateTimeUtcFromMillis(created),
            },
            text: text.to_string(),
            files: None,
            agents: None,
            skills: None,
        })
    }

    fn assistant_msg(id: &str, created: i64, content: Vec<AssistantContent>) -> SessionMessageInfo {
        SessionMessageInfo::Assistant(Box::new(Assistant {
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
            retry: None,
            error: None,
            time: AssistantTime {
                created: DateTimeUtcFromMillis(created),
                first: None,
                streamed: None,
                completed: None,
            },
        }))
    }

    fn base_messages() -> Vec<SessionMessageInfo> {
        vec![
            user_msg("msg_1", "first", 1),
            assistant_msg("msg_2", 2, vec![]),
            user_msg("msg_3", "queued", 3),
            user_msg("msg_4", "reverted", 4),
        ]
    }

    fn work_message() -> SessionMessageInfo {
        let mut input = Map::new();
        input.insert("filePath".to_string(), json!("src/example.ts"));
        assistant_msg(
            "msg_5",
            5,
            vec![AssistantContent::Tool(Box::new(AssistantTool {
                id: "tool_read".to_string(),
                name: "read".to_string(),
                executed: None,
                provider_state: None,
                provider_result_state: None,
                state: ToolState::Completed(ToolStateCompleted {
                    input,
                    content: vec![tool::Content::Text(tool::TextContent {
                        text: "export const example = true".to_string(),
                    })],
                    metadata: Some(Map::new()),
                }),
                time: AssistantToolTime {
                    created: DateTimeUtcFromMillis(5),
                    ran: None,
                    completed: Some(DateTimeUtcFromMillis(6)),
                },
            }))],
        )
    }

    fn inbox_user(id: &str, delivery: Delivery) -> SessionInboxInfo {
        SessionInboxInfo::User(InboxUser {
            id: session_message::ID::make(id),
            session_id: SessionID::parse("ses_1").unwrap(),
            time: EnqueuedTime {
                created: DateTimeUtcFromMillis(3),
            },
            payload: UserPayload {
                text: "queued".to_string(),
                files: None,
                agents: None,
                skills: None,
                metadata: None,
            },
            delivery,
        })
    }

    fn ids(list: &[SessionMessageInfo]) -> Vec<&str> {
        list.iter().map(message_id).collect()
    }

    #[test]
    fn keeps_work_above_undelivered_steer_and_moves_queue_to_steer() {
        let msgs = base_messages();
        let work = work_message();
        let source = vec![
            msgs[0].clone(),
            msgs[1].clone(),
            msgs[2].clone(),
            work.clone(),
        ];
        let steer = inbox_user("msg_3", Delivery::Steer);

        let visible = visible_timeline_messages(&source, std::slice::from_ref(&steer), None);
        assert_eq!(ids(&visible), vec!["msg_1", "msg_2", "msg_5", "msg_3"]);
        assert_eq!(ids(&source), vec!["msg_1", "msg_2", "msg_3", "msg_5"]);
        assert_eq!(visible[2], work);

        let queued = inbox_user("msg_3", Delivery::Queue);
        assert_eq!(
            ids(&visible_timeline_messages(&source, &[queued], None)),
            vec!["msg_1", "msg_2", "msg_5"]
        );

        let delivered = vec![msgs[0].clone(), msgs[1].clone(), work, msgs[2].clone()];
        assert_eq!(visible_timeline_messages(&delivered, &[], None), delivered);
    }

    #[test]
    fn preserves_pending_input_order_and_excludes_reverted_steers() {
        let mut source = base_messages();
        source.push(work_message());
        let pending = vec![
            inbox_user("msg_3", Delivery::Steer),
            inbox_user("msg_4", Delivery::Steer),
        ];

        assert_eq!(
            ids(&visible_timeline_messages(&source, &pending, None)),
            vec!["msg_1", "msg_2", "msg_5", "msg_3", "msg_4"]
        );

        let notice = SessionInboxInfo::Synthetic(InboxSynthetic {
            id: session_message::ID::make("msg_4a"),
            session_id: SessionID::parse("ses_1").unwrap(),
            time: EnqueuedTime {
                created: DateTimeUtcFromMillis(4),
            },
            delivery: Delivery::Steer,
            payload: SyntheticPayload {
                text: String::new(),
                description: Some("Task finished".to_string()),
                metadata: None,
            },
        });
        let notice_msg = SessionMessageInfo::Synthetic(MsgSynthetic {
            id: session_message::ID::make("msg_4a"),
            metadata: None,
            time: CreatedTime {
                created: DateTimeUtcFromMillis(4),
            },
            text: String::new(),
            description: Some("Task finished".to_string()),
        });

        let mut with_notice = base_messages();
        with_notice.push(notice_msg);
        with_notice.push(work_message());
        let mut pending_with_notice = pending.clone();
        pending_with_notice.push(notice);

        assert_eq!(
            ids(&visible_timeline_messages(
                &with_notice,
                &pending_with_notice,
                None
            )),
            vec!["msg_1", "msg_2", "msg_5", "msg_3", "msg_4", "msg_4a"]
        );

        assert_eq!(
            ids(&visible_timeline_messages(&source, &pending, Some("msg_4"))),
            vec!["msg_1", "msg_2", "msg_3"]
        );
    }

    #[test]
    fn hides_queued_inputs_and_staged_revert_boundary() {
        let msgs = base_messages();
        let pending = vec![inbox_user("msg_3", Delivery::Queue)];
        assert_eq!(
            ids(&visible_timeline_messages(&msgs, &pending, None)),
            vec!["msg_1", "msg_2", "msg_4"]
        );
        assert_eq!(
            ids(&visible_timeline_messages(&msgs, &[], Some("msg_4"))),
            vec!["msg_1", "msg_2", "msg_3"]
        );
        assert!(visible_timeline_messages(&msgs, &[], Some("msg_0")).is_empty());
    }

    #[test]
    fn keeps_pre_promotion_failed_idle_marker_after_pending_input() {
        let failed = vec![
            user_msg("msg_3", "queued", 3),
            SessionMessageInfo::Idle(Idle {
                id: session_message::ID::make("msg_idle"),
                metadata: None,
                outcome: IdleOutcome::Failed,
                error: Some(session_error::Error {
                    r#type: "unknown".to_string(),
                    message: "Agent not found: \"build\"".to_string(),
                    status: None,
                    response: None,
                    provider: None,
                    model: None,
                    url: None,
                }),
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(4),
                },
            }),
        ];
        let steer = inbox_user("msg_3", Delivery::Steer);
        assert_eq!(
            ids(&visible_timeline_messages(&failed, &[steer], None)),
            vec!["msg_3", "msg_idle"]
        );
    }

    #[test]
    fn apply_timeline_message_handoff_merges_or_appends_attachments() {
        let blob_file = FileAttachment {
            data: Base64::default(),
            mime: "image/png".to_string(),
            source: FileSource::Uri {
                uri: "blob:image".to_string(),
            },
            name: Some("image.png".to_string()),
            description: None,
            mention: None,
        };
        let handoff = SessionMessageUser {
            id: session_message::ID::make("msg_image"),
            metadata: None,
            time: CreatedTime {
                created: DateTimeUtcFromMillis(1),
            },
            text: String::new(),
            files: Some(vec![blob_file.clone()]),
            agents: None,
            skills: None,
        };

        assert_eq!(
            apply_timeline_message_handoff(&[], Some(&handoff)),
            vec![SessionMessageInfo::User(handoff.clone())]
        );

        let optimistic = user_msg("msg_image", "", 2);
        let merged = apply_timeline_message_handoff(&[optimistic], Some(&handoff));
        let SessionMessageInfo::User(ref merged_user) = merged[0] else {
            panic!("expected user");
        };
        assert_eq!(merged_user.files, handoff.files);
        assert_eq!(merged_user.time.created, DateTimeUtcFromMillis(2));

        let durable = SessionMessageInfo::User(SessionMessageUser {
            files: Some(vec![FileAttachment {
                data: Base64::parse("YQ==").unwrap(),
                mime: "image/png".to_string(),
                source: FileSource::Inline,
                name: None,
                description: None,
                mention: None,
            }]),
            ..handoff.clone()
        });
        assert_eq!(
            apply_timeline_message_handoff(std::slice::from_ref(&durable), Some(&handoff)),
            vec![durable]
        );
    }
}
