//! 1:1 port of `packages/app/src/session/commands/export.ts`.

use crate::runtime::platform::platform::{Platform, SaveFileOptions};
use crate::runtime::server::api::ServerRequestOptions;
use crate::schema::session::Info as SessionInfo;
use crate::schema::session_message::Info as SessionMessageInfo;
use serde::{Deserialize, Serialize};
use std::future::Future;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionExportData {
    pub info: SessionInfo,
    pub messages: Vec<SessionMessageInfo>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageListInput {
    #[serde(rename = "sessionID")]
    pub session_id: String,
    pub limit: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageListCursor {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MessageListPage {
    pub data: Vec<SessionMessageInfo>,
    pub cursor: MessageListCursor,
}

pub trait SessionExportApi {
    type Error;

    fn get_session(&self, session_id: &str) -> impl Future<Output = Result<SessionInfo, Self::Error>>;

    fn list_messages(
        &self,
        input: MessageListInput,
        options: ServerRequestOptions,
    ) -> impl Future<Output = Result<MessageListPage, Self::Error>>;
}

pub async fn fetch_session_export<A: SessionExportApi>(
    session_id: &str,
    api: &A,
) -> Result<SessionExportData, A::Error> {
    let no_media_refs = ServerRequestOptions {
        media_refs: Some(false),
        ..Default::default()
    };

    let first_input = MessageListInput {
        session_id: session_id.to_string(),
        limit: 200,
        order: Some("asc".to_string()),
        cursor: None,
    };

    let (info, first) = tokio::try_join!(
        api.get_session(session_id),
        api.list_messages(first_input, no_media_refs.clone()),
    )?;

    let mut pages = vec![first];
    while let Some(next_cursor) = pages
        .last()
        .and_then(|page| page.cursor.next.as_deref())
        .filter(|c| !c.is_empty())
        .map(str::to_string)
    {
        let page = api
            .list_messages(
                MessageListInput {
                    session_id: session_id.to_string(),
                    limit: 200,
                    order: None,
                    cursor: Some(next_cursor),
                },
                no_media_refs.clone(),
            )
            .await?;
        pages.push(page);
    }

    let messages = pages.into_iter().flat_map(|page| page.data).collect();
    Ok(SessionExportData { info, messages })
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionFilenameInput<'a> {
    pub id: &'a str,
    pub title: Option<&'a str>,
    pub slug: Option<&'a str>,
}

pub fn session_export_filename(session: SessionFilenameInput<'_>) -> String {
    let name = session
        .title
        .filter(|s| !s.is_empty())
        .or_else(|| session.slug.filter(|s| !s.is_empty()))
        .unwrap_or(session.id);

    let mut collapsed = String::with_capacity(name.len());
    let mut in_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            collapsed.push(ch.to_ascii_lowercase());
            in_dash = false;
        } else if !in_dash {
            collapsed.push('-');
            in_dash = true;
        }
    }

    let sliced: String = collapsed.chars().take(250).collect();
    let clean = sliced.trim_matches('-');
    let stem = if clean.is_empty() { session.id } else { clean };
    format!("{stem}.json")
}

/// Formats `data` as pretty-printed JSON (matching `JSON.stringify(data, null, 2)`).
pub fn download_session_export<T: Serialize>(
    filename: &str,
    data: &T,
    mut sink: impl FnMut(&str, String),
) {
    let json = serde_json::to_string_pretty(data).unwrap_or_default();
    sink(filename, json);
}

pub async fn save_session_export<T: Serialize, P: Platform>(
    filename: &str,
    data: &T,
    platform: &P,
) -> bool {
    let json = serde_json::to_string_pretty(data).unwrap_or_default();
    match platform.save_file(
        SaveFileOptions {
            default_path: Some(filename.to_string()),
        },
        json,
    ) {
        Some(fut) => fut.await,
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::location;
    use crate::schema::money;
    use crate::schema::project;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session::{self, Time as SessionTime};
    use crate::schema::session_message::{self, CreatedTime, User};
    use crate::schema::token_usage;
    use serde_json::json;
    use std::sync::Mutex;

    fn sample_session_info(id: &str, title: &str) -> SessionInfo {
        SessionInfo {
            id: session::ID::parse(id).unwrap(),
            parent_id: None,
            fork: None,
            project_id: project::ID::new("proj_1"),
            agent: None,
            model: None,
            cost: money::USD(0.0),
            tokens: token_usage::Info::default(),
            outcome: None,
            time: SessionTime {
                created: DateTimeUtcFromMillis(1),
                updated: DateTimeUtcFromMillis(1),
                idle: None,
                viewed: None,
                archived: None,
            },
            title: Some(title.to_string()),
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

    fn sample_user_message(id: &str, text: &str) -> SessionMessageInfo {
        SessionMessageInfo::User(User {
            id: session_message::ID::make(id),
            metadata: None,
            time: CreatedTime {
                created: DateTimeUtcFromMillis(1),
            },
            text: text.to_string(),
            files: None,
            agents: None,
            skills: None,
        })
    }

    #[test]
    fn names_session_exports_and_truncates_long_titles() {
        assert_eq!(
            session_export_filename(SessionFilenameInput {
                id: "ses_123",
                title: Some("Clone PR in worktree from fork"),
                slug: None,
            }),
            "clone-pr-in-worktree-from-fork.json"
        );
        assert_eq!(
            session_export_filename(SessionFilenameInput {
                id: "ses_123",
                title: None,
                slug: Some("my-session-slug"),
            }),
            "my-session-slug.json"
        );
        assert_eq!(
            session_export_filename(SessionFilenameInput {
                id: "ses_123",
                title: None,
                slug: None,
            }),
            "ses_123.json"
        );

        let long_title = "a".repeat(300);
        assert_eq!(
            session_export_filename(SessionFilenameInput {
                id: "ses_123",
                title: Some(&long_title),
                slug: None,
            }),
            format!("{}.json", "a".repeat(250))
        );
    }

    struct MockExportApi {
        info: SessionInfo,
        first: SessionMessageInfo,
        second: SessionMessageInfo,
        calls: Mutex<Vec<(MessageListInput, ServerRequestOptions)>>,
    }

    impl SessionExportApi for MockExportApi {
        type Error = ();

        async fn get_session(&self, _session_id: &str) -> Result<SessionInfo, ()> {
            Ok(self.info.clone())
        }

        async fn list_messages(
            &self,
            input: MessageListInput,
            options: ServerRequestOptions,
        ) -> Result<MessageListPage, ()> {
            let cursor = input.cursor.clone();
            self.calls.lock().unwrap().push((input, options));
            if cursor.is_none() {
                Ok(MessageListPage {
                    data: vec![self.first.clone()],
                    cursor: MessageListCursor {
                        next: Some("page-2".to_string()),
                    },
                })
            } else {
                Ok(MessageListPage {
                    data: vec![self.second.clone()],
                    cursor: MessageListCursor { next: None },
                })
            }
        }
    }

    #[tokio::test]
    async fn fetches_every_native_message_page_without_exporting_cursors() {
        let info = sample_session_info("ses_1", "Test Session");
        let first = sample_user_message("msg_1", "first");
        let second = sample_user_message("msg_2", "second");
        let api = MockExportApi {
            info: info.clone(),
            first: first.clone(),
            second: second.clone(),
            calls: Mutex::new(Vec::new()),
        };

        let result = fetch_session_export("ses_1", &api).await.unwrap();
        assert_eq!(
            result,
            SessionExportData {
                info,
                messages: vec![first, second],
            }
        );
        let serialized = serde_json::to_value(&result).unwrap();
        assert!(serialized.get("cursor").is_none());

        let expected_opts = ServerRequestOptions {
            media_refs: Some(false),
            ..Default::default()
        };
        assert_eq!(
            *api.calls.lock().unwrap(),
            vec![
                (
                    MessageListInput {
                        session_id: "ses_1".to_string(),
                        limit: 200,
                        order: Some("asc".to_string()),
                        cursor: None,
                    },
                    expected_opts.clone(),
                ),
                (
                    MessageListInput {
                        session_id: "ses_1".to_string(),
                        limit: 200,
                        order: None,
                        cursor: Some("page-2".to_string()),
                    },
                    expected_opts,
                ),
            ]
        );
    }

    struct MockPlatform {
        saved: bool,
        writes: Mutex<Vec<(String, String)>>,
    }

    impl Platform for MockPlatform {
        fn save_file(
            &self,
            options: SaveFileOptions,
            content: String,
        ) -> Option<impl Future<Output = bool>> {
            self.writes
                .lock()
                .unwrap()
                .push((options.default_path.unwrap_or_default(), content));
            let saved = self.saved;
            Some(async move { saved })
        }
    }

    #[tokio::test]
    async fn writes_pretty_json_to_native_save_dialog_and_returns_saved_flag() {
        for saved in [true, false] {
            let platform = MockPlatform {
                saved,
                writes: Mutex::new(Vec::new()),
            };
            let result = save_session_export("session.json", &json!({ "id": "ses_1" }), &platform).await;
            assert_eq!(result, saved);
            assert_eq!(
                *platform.writes.lock().unwrap(),
                vec![(
                    "session.json".to_string(),
                    "{\n  \"id\": \"ses_1\"\n}".to_string()
                )]
            );
        }
    }
}
