//! 1:1 port of `packages/gui-extensions/src/context/export.ts`.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::future::Future;
use std::pin::Pin;

/// Page size requested when paginating session messages for export.
pub const SESSION_EXPORT_PAGE_LIMIT: usize = 200;

/// Boxed `Send` future returned by [`SessionExportApi`] methods.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Request parameters passed to `api.message.list`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageListRequest {
    #[serde(rename = "sessionID")]
    pub session_id: String,
    pub limit: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

/// Cursor metadata returned alongside a message list page.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageListCursor {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// One page returned by `api.message.list`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MessageListPage<M = Value> {
    pub data: Vec<M>,
    #[serde(default)]
    pub cursor: MessageListCursor,
}

/// Exported session snapshot containing session info and all paginated messages.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionExportData<S = Value, M = Value> {
    pub info: S,
    pub messages: Vec<M>,
}

/// Minimal `OpenCodeClient` surface (`Pick<OpenCodeClient, "session" | "message">`)
/// required by [`fetch_session_export`].
pub trait SessionExportApi: Send + Sync {
    type Session: Send;
    type Message: Send;

    fn get_session<'a>(&'a self, session_id: &'a str) -> BoxFuture<'a, Result<Self::Session>>;

    fn list_messages<'a>(
        &'a self,
        request: MessageListRequest,
    ) -> BoxFuture<'a, Result<MessageListPage<Self::Message>>>;
}

/// Input bundle for [`fetch_session_export`].
pub struct FetchSessionExportInput<'a, A: SessionExportApi> {
    pub session_id: String,
    pub api: &'a A,
}

/// Fetches a session's metadata and drains every message page in order.
pub async fn fetch_session_export<A: SessionExportApi>(
    input: FetchSessionExportInput<'_, A>,
) -> Result<SessionExportData<A::Session, A::Message>> {
    let first_request = MessageListRequest {
        session_id: input.session_id.clone(),
        limit: SESSION_EXPORT_PAGE_LIMIT,
        order: Some("asc".to_string()),
        cursor: None,
    };

    let (info, first) = tokio::try_join!(
        input.api.get_session(&input.session_id),
        input.api.list_messages(first_request),
    )?;

    let mut pages = vec![first];

    while let Some(next_cursor) = pages
        .last()
        .and_then(|page| page.cursor.next.as_deref())
        .filter(|cursor| !cursor.is_empty())
        .map(str::to_string)
    {
        let next_page = input
            .api
            .list_messages(MessageListRequest {
                session_id: input.session_id.clone(),
                limit: SESSION_EXPORT_PAGE_LIMIT,
                order: None,
                cursor: Some(next_cursor),
            })
            .await?;
        pages.push(next_page);
    }

    let messages = pages.into_iter().flat_map(|page| page.data).collect();

    Ok(SessionExportData { info, messages })
}

/// Session identity fields used to build a sanitized JSON export filename.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionFilenameInput {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
}

/// Builds a filesystem-safe `<name>.json` export filename from a session's title, slug, or id.
pub fn session_export_filename(session: &SessionFilenameInput) -> String {
    let name = session
        .title
        .as_deref()
        .filter(|value| !value.is_empty())
        .or_else(|| session.slug.as_deref().filter(|value| !value.is_empty()))
        .unwrap_or(&session.id);

    let lowered = name.to_lowercase();
    let mut clean = String::with_capacity(lowered.len());
    let mut in_separator = false;

    for ch in lowered.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            clean.push(ch);
            in_separator = false;
        } else if !in_separator {
            clean.push('-');
            in_separator = true;
        }
    }

    let trimmed = clean.trim_matches('-');
    let stem = if trimmed.is_empty() {
        session.id.as_str()
    } else {
        trimmed
    };

    format!("{stem}.json")
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::bail;
    use serde_json::json;
    use std::collections::HashMap;
    use std::sync::Mutex;

    struct MockApi {
        session: Value,
        pages_by_cursor: HashMap<Option<String>, MessageListPage<Value>>,
        requests: Mutex<Vec<MessageListRequest>>,
        fail_session: bool,
    }

    impl SessionExportApi for MockApi {
        type Session = Value;
        type Message = Value;

        fn get_session<'a>(&'a self, _session_id: &'a str) -> BoxFuture<'a, Result<Self::Session>> {
            let fail = self.fail_session;
            let session = self.session.clone();
            Box::pin(async move {
                if fail {
                    bail!("session fetch failed");
                }
                Ok(session)
            })
        }

        fn list_messages<'a>(
            &'a self,
            request: MessageListRequest,
        ) -> BoxFuture<'a, Result<MessageListPage<Self::Message>>> {
            self.requests.lock().unwrap().push(request.clone());
            let page = self.pages_by_cursor.get(&request.cursor).cloned();
            Box::pin(async move {
                match page {
                    Some(p) => Ok(p),
                    None => bail!("unexpected cursor {:?}", request.cursor),
                }
            })
        }
    }

    #[tokio::test]
    async fn fetch_session_export_paginates_until_cursor_is_exhausted() {
        let mut pages = HashMap::new();
        pages.insert(
            None,
            MessageListPage {
                data: vec![json!({ "id": "msg_1" }), json!({ "id": "msg_2" })],
                cursor: MessageListCursor {
                    next: Some("cur_2".to_string()),
                },
            },
        );
        pages.insert(
            Some("cur_2".to_string()),
            MessageListPage {
                data: vec![json!({ "id": "msg_3" })],
                cursor: MessageListCursor {
                    next: Some("cur_3".to_string()),
                },
            },
        );
        pages.insert(
            Some("cur_3".to_string()),
            MessageListPage {
                data: vec![json!({ "id": "msg_4" })],
                cursor: MessageListCursor { next: None },
            },
        );

        let api = MockApi {
            session: json!({ "id": "ses_1", "title": "Refactor" }),
            pages_by_cursor: pages,
            requests: Mutex::new(Vec::new()),
            fail_session: false,
        };

        let exported = fetch_session_export(FetchSessionExportInput {
            session_id: "ses_1".to_string(),
            api: &api,
        })
        .await
        .unwrap();

        assert_eq!(exported.info, json!({ "id": "ses_1", "title": "Refactor" }));
        assert_eq!(
            exported.messages,
            vec![
                json!({ "id": "msg_1" }),
                json!({ "id": "msg_2" }),
                json!({ "id": "msg_3" }),
                json!({ "id": "msg_4" }),
            ]
        );

        let recorded = api.requests.lock().unwrap().clone();
        assert_eq!(
            recorded,
            vec![
                MessageListRequest {
                    session_id: "ses_1".to_string(),
                    limit: 200,
                    order: Some("asc".to_string()),
                    cursor: None,
                },
                MessageListRequest {
                    session_id: "ses_1".to_string(),
                    limit: 200,
                    order: None,
                    cursor: Some("cur_2".to_string()),
                },
                MessageListRequest {
                    session_id: "ses_1".to_string(),
                    limit: 200,
                    order: None,
                    cursor: Some("cur_3".to_string()),
                },
            ]
        );
    }

    #[tokio::test]
    async fn fetch_session_export_stops_on_empty_cursor_and_propagates_errors() {
        let mut pages = HashMap::new();
        pages.insert(
            None,
            MessageListPage {
                data: vec![json!({ "id": "msg_only" })],
                cursor: MessageListCursor {
                    next: Some(String::new()),
                },
            },
        );
        let api = MockApi {
            session: json!({ "id": "ses_2" }),
            pages_by_cursor: pages,
            requests: Mutex::new(Vec::new()),
            fail_session: false,
        };
        let exported = fetch_session_export(FetchSessionExportInput {
            session_id: "ses_2".to_string(),
            api: &api,
        })
        .await
        .unwrap();
        assert_eq!(exported.messages.len(), 1);
        assert_eq!(api.requests.lock().unwrap().len(), 1);

        let failing = MockApi {
            session: json!({}),
            pages_by_cursor: HashMap::new(),
            requests: Mutex::new(Vec::new()),
            fail_session: true,
        };
        assert!(
            fetch_session_export(FetchSessionExportInput {
                session_id: "ses_err".to_string(),
                api: &failing,
            })
            .await
            .is_err()
        );
    }

    #[test]
    fn session_export_filename_sanitizes_and_falls_back_through_title_slug_and_id() {
        assert_eq!(
            session_export_filename(&SessionFilenameInput {
                id: "ses_1".to_string(),
                title: Some("Fix Auth & Login (v2)!".to_string()),
                slug: Some("fix-auth".to_string()),
            }),
            "fix-auth-login-v2.json"
        );
        assert_eq!(
            session_export_filename(&SessionFilenameInput {
                id: "ses_2".to_string(),
                title: Some(String::new()),
                slug: Some("my_slug-1".to_string()),
            }),
            "my_slug-1.json"
        );
        assert_eq!(
            session_export_filename(&SessionFilenameInput {
                id: "ses_3".to_string(),
                title: Some("!!! --- ???".to_string()),
                slug: None,
            }),
            "ses_3.json"
        );
        assert_eq!(
            session_export_filename(&SessionFilenameInput {
                id: "ses_4".to_string(),
                title: None,
                slug: None,
            }),
            "ses_4.json"
        );
    }
}
