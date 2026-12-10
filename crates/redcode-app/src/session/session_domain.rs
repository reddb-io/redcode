//! 1:1 port of `packages/app/src/session/session-domain.ts`.

use crate::schema::session_message;

pub fn select_session_user_messages(messages: &[session_message::Info]) -> Vec<&session_message::User> {
    messages
        .iter()
        .filter_map(|message| match message {
            session_message::Info::User(user) => Some(user),
            _ => None,
        })
        .collect()
}

pub fn select_visible_session_user_messages<'a>(
    messages: &[&'a session_message::User],
    revert_message_id: Option<&str>,
) -> Vec<&'a session_message::User> {
    let Some(boundary) = revert_message_id.filter(|s| !s.is_empty()) else {
        return messages.to_vec();
    };
    messages
        .iter()
        .copied()
        .filter(|message| message.id.as_str() < boundary)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{agent, model, money, schema::DateTimeUtcFromMillis, token_usage};

    fn user(id: &str) -> session_message::Info {
        session_message::Info::User(session_message::User {
            id: session_message::ID::make(id),
            metadata: None,
            time: session_message::CreatedTime {
                created: DateTimeUtcFromMillis(0),
            },
            text: id.to_string(),
            files: None,
            agents: None,
            skills: None,
        })
    }

    fn assistant() -> session_message::Info {
        session_message::Info::Assistant(Box::new(session_message::Assistant {
            id: session_message::ID::make("msg_2"),
            metadata: None,
            agent: agent::ID::make("build"),
            model: model::Ref {
                id: model::ID::make("model"),
                provider_id: crate::schema::provider::ID::make("provider"),
                variant: None,
                connection: None,
            },
            content: Vec::new(),
            snapshot: None,
            finish: None,
            raw_finish: None,
            provider_state: None,
            cost: Some(money::USD::ZERO),
            cost_assessment: None,
            tokens: Some(token_usage::Info::default()),
            error: None,
            retry: None,
            time: session_message::AssistantTime {
                created: DateTimeUtcFromMillis(0),
                first: None,
                streamed: None,
                completed: None,
            },
        }))
    }

    #[test]
    fn selects_user_history_strictly_before_the_revert_boundary() {
        let messages = vec![user("msg_a"), assistant(), user("msg_b"), user("msg_c")];
        let users = select_session_user_messages(&messages);
        let ids: Vec<&str> = users.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["msg_a", "msg_b", "msg_c"]);

        let visible: Vec<&str> = select_visible_session_user_messages(&users, Some("msg_b"))
            .iter()
            .map(|m| m.id.as_str())
            .collect();
        assert_eq!(visible, vec!["msg_a"]);

        assert!(select_visible_session_user_messages(&users[2..], Some("msg_b")).is_empty());
        assert_eq!(
            select_visible_session_user_messages(&users, None).len(),
            users.len()
        );
    }
}
