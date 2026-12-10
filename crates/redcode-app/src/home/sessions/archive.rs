//! 1:1 port of `packages/app/src/home/sessions/archive.ts`.

use crate::runtime::server::persistence::ServerKey;
use crate::shell::titlebar::session_events::{
    SessionTabsRemovedDetail, notify_session_tabs_removed,
};
use std::future::Future;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeSessionRef {
    pub id: String,
    pub directory: String,
}

pub struct ArchiveHomeSessionInput<FA, FutA, FR, FD, FE, E>
where
    FA: FnOnce(String) -> FutA,
    FutA: Future<Output = Result<(), E>>,
    FR: FnOnce(),
    FD: FnMut(&'static str, SessionTabsRemovedDetail),
    FE: FnOnce(E),
{
    pub server: ServerKey,
    pub session: HomeSessionRef,
    pub archive: FA,
    pub remove: FR,
    pub dispatch: FD,
    pub on_error: Option<FE>,
}

pub async fn archive_home_session<FA, FutA, FR, FD, FE, E>(
    input: ArchiveHomeSessionInput<FA, FutA, FR, FD, FE, E>,
) where
    FA: FnOnce(String) -> FutA,
    FutA: Future<Output = Result<(), E>>,
    FR: FnOnce(),
    FD: FnMut(&'static str, SessionTabsRemovedDetail),
    FE: FnOnce(E),
{
    let session_id = input.session.id.clone();
    match (input.archive)(session_id).await {
        Ok(()) => {
            (input.remove)();
            notify_session_tabs_removed(
                SessionTabsRemovedDetail {
                    server: input.server,
                    directory: input.session.directory,
                    session_ids: vec![input.session.id],
                },
                input.dispatch,
            );
        }
        Err(error) => {
            if let Some(on_error) = input.on_error {
                on_error(error);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::titlebar::session_events::{
        SESSION_TABS_REMOVED_EVENT, read_session_tabs_removed_detail,
    };

    #[tokio::test]
    async fn archiving_a_home_session_removes_its_open_titlebar_tab() {
        let remote = ServerKey::make("remote");
        let mut detail = None;
        let mut removed = false;

        archive_home_session(ArchiveHomeSessionInput {
            server: remote.clone(),
            session: HomeSessionRef {
                id: "ses_1".into(),
                directory: "/workspace".into(),
            },
            archive: |_| async { Ok::<(), String>(()) },
            remove: || {
                removed = true;
            },
            dispatch: |event, payload| {
                assert_eq!(event, SESSION_TABS_REMOVED_EVENT);
                let json = serde_json::to_value(&payload).unwrap();
                detail = read_session_tabs_removed_detail(&json);
            },
            on_error: None::<fn(String)>,
        })
        .await;

        assert!(removed);
        assert_eq!(
            detail,
            Some(SessionTabsRemovedDetail {
                server: remote,
                directory: "/workspace".into(),
                session_ids: vec!["ses_1".into()],
            })
        );
    }

    #[tokio::test]
    async fn reports_archive_failures_without_removing_the_session() {
        let remote = ServerKey::make("remote");
        let mut error = None;
        let mut removed = false;

        archive_home_session(ArchiveHomeSessionInput {
            server: remote,
            session: HomeSessionRef {
                id: "ses_1".into(),
                directory: "/workspace".into(),
            },
            archive: |_| async { Err("offline".to_string()) },
            remove: || {
                removed = true;
            },
            dispatch: |_, _| {},
            on_error: Some(|value| {
                error = Some(value);
            }),
        })
        .await;

        assert_eq!(error.as_deref(), Some("offline"));
        assert!(!removed);
    }
}
