//! 1:1 port of `packages/app/src/session/list.ts`.

use crate::schema::session::Info as SessionInfo;
use serde::{Deserialize, Serialize};
use std::future::Future;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionListInput {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionListCursor {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionListOutput {
    pub data: Vec<SessionInfo>,
    pub cursor: SessionListCursor,
}

pub trait SessionListApi {
    type Error;

    fn list(
        &self,
        input: SessionListInput,
    ) -> impl Future<Output = Result<SessionListOutput, Self::Error>>;
}

pub async fn list_all_sessions<A: SessionListApi>(
    api: &A,
    input: SessionListInput,
) -> Result<Vec<SessionInfo>, A::Error> {
    let limit = input.limit.unwrap_or(100);
    let mut all = Vec::new();
    let mut cursor: Option<String> = None;

    loop {
        let query = SessionListInput {
            directory: input.directory.clone(),
            order: input.order.clone(),
            limit: Some(limit),
            cursor: cursor.clone(),
        };
        let result = api.list(query).await?;
        let empty = result.data.is_empty();
        all.extend(result.data);
        if empty {
            break;
        }
        match result.cursor.next {
            Some(next) if !next.is_empty() => cursor = Some(next),
            _ => break,
        }
    }

    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::agent;
    use crate::schema::location;
    use crate::schema::model;
    use crate::schema::money;
    use crate::schema::project;
    use crate::schema::provider;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session::{self, Time as SessionTime};
    use crate::schema::token_usage;
    use std::collections::HashMap;
    use std::sync::Mutex;

    fn session_info(id: &str, archived: bool) -> SessionInfo {
        SessionInfo {
            id: session::ID::parse(id).unwrap(),
            parent_id: None,
            fork: None,
            project_id: project::ID::new("project-1"),
            agent: Some(agent::ID::make("build")),
            model: Some(model::Ref {
                id: model::ID::make("model-1"),
                provider_id: provider::ID::make("provider-1"),
                connection: None,
                variant: None,
            }),
            cost: money::USD(0.0),
            tokens: token_usage::Info::default(),
            outcome: None,
            time: SessionTime {
                created: DateTimeUtcFromMillis(1),
                updated: DateTimeUtcFromMillis(1),
                idle: None,
                viewed: None,
                archived: if archived {
                    Some(DateTimeUtcFromMillis(2))
                } else {
                    None
                },
            },
            title: Some(id.to_string()),
            share: None,
            location: location::Ref {
                directory: AbsolutePath("/repo".to_string()),
                workspace_id: None,
            },
            subpath: None,
            metadata: None,
            permissions: None,
            revert: None,
        }
    }

    struct MapApi {
        calls: Mutex<Vec<SessionListInput>>,
        pages: HashMap<Option<String>, SessionListOutput>,
    }

    impl SessionListApi for MapApi {
        type Error = ();

        async fn list(&self, input: SessionListInput) -> Result<SessionListOutput, ()> {
            let cursor = input.cursor.clone();
            self.calls.lock().unwrap().push(input);
            Ok(self.pages.get(&cursor).cloned().unwrap_or_default())
        }
    }

    #[tokio::test]
    async fn loads_every_page_in_server_order_and_retains_the_query() {
        let mut pages = HashMap::new();
        pages.insert(
            None,
            SessionListOutput {
                data: vec![
                    session_info("session-3", false),
                    session_info("session-2", false),
                ],
                cursor: SessionListCursor {
                    next: Some("next".to_string()),
                },
            },
        );
        pages.insert(
            Some("next".to_string()),
            SessionListOutput {
                data: vec![session_info("session-1", true)],
                cursor: SessionListCursor { next: None },
            },
        );

        let api = MapApi {
            calls: Mutex::new(Vec::new()),
            pages,
        };

        let result = list_all_sessions(
            &api,
            SessionListInput {
                directory: Some("/repo".to_string()),
                order: Some("desc".to_string()),
                limit: None,
                cursor: None,
            },
        )
        .await
        .unwrap();

        let ids: Vec<&str> = result.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, vec!["session-3", "session-2", "session-1"]);
        assert_eq!(result[2].time.archived, Some(DateTimeUtcFromMillis(2)));
        assert_eq!(
            *api.calls.lock().unwrap(),
            vec![
                SessionListInput {
                    directory: Some("/repo".to_string()),
                    order: Some("desc".to_string()),
                    limit: Some(100),
                    cursor: None,
                },
                SessionListInput {
                    directory: Some("/repo".to_string()),
                    order: Some("desc".to_string()),
                    limit: Some(100),
                    cursor: Some("next".to_string()),
                },
            ]
        );
    }

    struct TerminalApi {
        cursors: Mutex<Vec<Option<String>>>,
    }

    impl SessionListApi for TerminalApi {
        type Error = ();

        async fn list(&self, input: SessionListInput) -> Result<SessionListOutput, ()> {
            self.cursors.lock().unwrap().push(input.cursor.clone());
            if input.cursor.is_some() {
                return Ok(SessionListOutput {
                    data: Vec::new(),
                    cursor: SessionListCursor {
                        next: Some("unused".to_string()),
                    },
                });
            }
            Ok(SessionListOutput {
                data: vec![session_info("session-1", false)],
                cursor: SessionListCursor {
                    next: Some("terminal".to_string()),
                },
            })
        }
    }

    #[tokio::test]
    async fn requests_the_terminal_empty_page_when_the_server_returns_a_next_cursor() {
        let api = TerminalApi {
            cursors: Mutex::new(Vec::new()),
        };

        let result = list_all_sessions(
            &api,
            SessionListInput {
                directory: Some("/repo".to_string()),
                order: None,
                limit: Some(25),
                cursor: None,
            },
        )
        .await
        .unwrap();

        let ids: Vec<&str> = result.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, vec!["session-1"]);
        assert_eq!(
            *api.cursors.lock().unwrap(),
            vec![None, Some("terminal".to_string())]
        );
    }
}
