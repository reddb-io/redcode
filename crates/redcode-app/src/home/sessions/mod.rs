//! 1:1 port of `packages/app/src/home/sessions/index.ts`.

pub mod archive;
pub mod open;
pub mod records;

use crate::runtime::server::global_sync::types::{SESSION_RECENT_LIMIT, SESSION_RECENT_WINDOW};
use crate::schema::session::Info as SessionInfo;
use crate::workspaces::path_key::path_key;
use std::collections::HashMap;
use std::future::Future;
use std::time::{SystemTime, UNIX_EPOCH};

/// Bootstrap only the newest root sessions. Older history remains available through server-backed
/// search, while a selected quiet project gets a scoped directory read from the Home controller.
pub const HOME_SESSION_PAGE_LIMIT: usize = 500;

pub const HOME_SESSION_LIMIT: usize = 64;

/// Rows kept per directory from the fetched index: the visible limit plus the
/// recent-window search bucket.
pub const HOME_SESSION_INDEX_LIMIT: usize = HOME_SESSION_LIMIT + SESSION_RECENT_LIMIT;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArchivedFilter {
    Exclude,
    Only,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeSessionListInput {
    pub limit: usize,
    pub order: &'static str,
    pub parent_id: Option<String>,
    pub archived: ArchivedFilter,
    pub cursor: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionsPageResponse {
    pub data: Vec<SessionInfo>,
    pub next_cursor: Option<String>,
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub async fn load_home_session_index<F, Fut>(
    mut list: F,
    archived: bool,
) -> Vec<SessionInfo>
where
    F: FnMut(HomeSessionListInput) -> Fut,
    Fut: Future<Output = SessionsPageResponse>,
{
    let response = list(HomeSessionListInput {
        limit: HOME_SESSION_PAGE_LIMIT,
        order: "desc",
        parent_id: None,
        archived: if archived {
            ArchivedFilter::Only
        } else {
            ArchivedFilter::Exclude
        },
        cursor: None,
    })
    .await;
    retain_home_sessions(
        parse_home_session_index(&response.data, archived),
        HOME_SESSION_INDEX_LIMIT,
        now_millis(),
    )
}

/// Keep this filter for locally known sessions merged into the fetched index.
pub fn parse_home_session_index(sessions: &[SessionInfo], archived: bool) -> Vec<SessionInfo> {
    sessions
        .iter()
        .filter(|session| session.parent_id.is_none() && session.time.archived.is_some() == archived)
        .cloned()
        .collect()
}

pub fn merge_home_session_index(
    fetched: &[SessionInfo],
    known: &[SessionInfo],
    archived: bool,
) -> Vec<SessionInfo> {
    let mut order: Vec<String> = Vec::new();
    let mut by_id: HashMap<String, SessionInfo> = HashMap::new();
    for session in fetched.iter().chain(known.iter()) {
        let key = session.id.as_str().to_string();
        if !by_id.contains_key(&key) {
            order.push(key.clone());
        }
        by_id.insert(key, session.clone());
    }
    let merged: Vec<SessionInfo> = order
        .into_iter()
        .filter_map(|k| by_id.remove(&k))
        .collect();
    parse_home_session_index(&merged, archived)
}

pub fn retain_home_sessions(
    sessions: Vec<SessionInfo>,
    limit: usize,
    now: i64,
) -> Vec<SessionInfo> {
    let mut group_order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, Vec<SessionInfo>> = HashMap::new();

    for session in sessions {
        let key = path_key(session.location.directory.as_str());
        if !groups.contains_key(&key) {
            group_order.push(key.clone());
        }
        groups.entry(key).or_default().push(session);
    }

    let window_cutoff = now - (SESSION_RECENT_WINDOW as i64);
    let mut result = Vec::new();
    for key in group_order {
        let mut items = groups.remove(&key).unwrap_or_default();
        items.sort_by(|a, b| {
            let b_ts = b.time.updated.0;
            let a_ts = a.time.updated.0;
            b_ts.cmp(&a_ts).then_with(|| a.id.as_str().cmp(b.id.as_str()))
        });

        let head_len = limit.min(items.len());
        let tail = items.split_off(head_len);
        result.extend(items);
        result.extend(
            tail.into_iter()
                .filter(|s| s.time.updated.0 > window_cutoff)
                .take(SESSION_RECENT_LIMIT),
        );
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::location;
    use crate::schema::money::USD;
    use crate::schema::project;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session::Time;
    use crate::schema::session_id::SessionID;
    use crate::schema::token_usage;
    use serde_json::Value;
    use std::collections::HashSet;
    use std::sync::{Arc, Mutex};

    fn sid(id: &str) -> SessionID {
        serde_json::from_value(Value::String(id.to_string())).unwrap()
    }

    fn make_session(
        id: &str,
        dir: &str,
        created: i64,
        updated: i64,
        parent: Option<&str>,
        archived: Option<i64>,
    ) -> SessionInfo {
        SessionInfo {
            id: sid(id),
            parent_id: parent.map(sid),
            fork: None,
            project_id: project::ID::new("project"),
            agent: None,
            model: None,
            cost: USD(0.0),
            tokens: token_usage::Info::default(),
            outcome: None,
            time: Time {
                created: DateTimeUtcFromMillis(created),
                updated: DateTimeUtcFromMillis(updated),
                idle: None,
                viewed: None,
                archived: archived.map(DateTimeUtcFromMillis),
            },
            title: Some(id.to_string()),
            share: None,
            location: location::Ref {
                directory: AbsolutePath::new(dir),
                workspace_id: None,
            },
            subpath: None,
            metadata: None,
            permissions: None,
            revert: None,
        }
    }

    const MINUTE: i64 = 60_000;

    fn history(directory: &str, count: usize, now: i64) -> Vec<SessionInfo> {
        (0..count)
            .map(|index| {
                let idx = index as i64;
                make_session(
                    &format!("{directory}-{index:05}"),
                    directory,
                    now - (idx + 1) * MINUTE - 1000,
                    now - (idx + 1) * MINUTE,
                    None,
                    None,
                )
            })
            .collect()
    }

    fn ids(sessions: &[SessionInfo]) -> Vec<String> {
        sessions.iter().map(|s| s.id.as_str().to_string()).collect()
    }

    #[tokio::test]
    async fn loads_one_bounded_page_and_retains_the_newest_rows_per_directory() {
        let now = now_millis();
        let all = history("/repo", HOME_SESSION_PAGE_LIMIT + 1, now);
        let calls = Arc::new(Mutex::new(Vec::<HomeSessionListInput>::new()));
        let calls_ref = calls.clone();
        let all_clone = all.clone();

        let result = load_home_session_index(
            move |input| {
                let calls_ref = calls_ref.clone();
                let page = all_clone[..HOME_SESSION_PAGE_LIMIT].to_vec();
                async move {
                    calls_ref.lock().unwrap().push(input);
                    SessionsPageResponse {
                        data: page,
                        next_cursor: Some("next".into()),
                    }
                }
            },
            false,
        )
        .await;

        let logged = calls.lock().unwrap();
        assert_eq!(logged.len(), 1);
        assert_eq!(logged[0].cursor, None);
        assert_eq!(logged[0].parent_id, None);
        assert_eq!(
            ids(&result),
            ids(&all[..(HOME_SESSION_INDEX_LIMIT + SESSION_RECENT_LIMIT)])
        );
    }

    #[tokio::test]
    async fn does_not_follow_a_cursor_into_older_global_history() {
        let now = now_millis();
        let calls = Arc::new(Mutex::new(0usize));
        let calls_ref = calls.clone();
        let _ = load_home_session_index(
            move |_| {
                let calls_ref = calls_ref.clone();
                async move {
                    *calls_ref.lock().unwrap() += 1;
                    SessionsPageResponse {
                        data: history("/busy", HOME_SESSION_PAGE_LIMIT, now),
                        next_cursor: Some("older".into()),
                    }
                }
            },
            false,
        )
        .await;
        assert_eq!(*calls.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn drops_archived_sessions_before_they_can_occupy_a_retained_slot() {
        let now = now_millis();
        let mut archived = history("/repo", 200, now);
        for item in &mut archived {
            item.time.archived = Some(DateTimeUtcFromMillis(now));
        }
        let live: Vec<SessionInfo> = history("/repo", 10, now)
            .into_iter()
            .map(|mut item| {
                item.id = sid(&format!("live-{}", item.id.as_str()));
                item.time.created = DateTimeUtcFromMillis(item.time.created.0 - 300 * MINUTE);
                item.time.updated = DateTimeUtcFromMillis(item.time.updated.0 - 300 * MINUTE);
                item
            })
            .collect();

        let mut combined = archived;
        combined.extend(live.clone());

        let result = load_home_session_index(
            move |_| {
                let data = combined.clone();
                async move {
                    SessionsPageResponse {
                        data,
                        next_cursor: None,
                    }
                }
            },
            false,
        )
        .await;
        assert_eq!(ids(&result), ids(&live));
    }

    #[test]
    fn keeps_only_visible_roots() {
        let list = vec![
            make_session("root", "/repo", 1, 1, None, None),
            make_session("child", "/repo", 1, 1, Some("root"), None),
            make_session("archived", "/repo", 1, 1, None, Some(2)),
        ];
        assert_eq!(ids(&parse_home_session_index(&list, false)), vec!["root"]);
    }

    fn view(
        index: &[SessionInfo],
        known: &[SessionInfo],
        removed: &HashSet<String>,
        now: i64,
    ) -> Vec<String> {
        let filtered: Vec<SessionInfo> = merge_home_session_index(index, known, false)
            .into_iter()
            .filter(|item| !removed.contains(item.id.as_str()))
            .collect();
        let mut out = ids(&retain_home_sessions(filtered, HOME_SESSION_LIMIT, now));
        out.sort();
        out
    }

    #[tokio::test]
    async fn parity_without_local_changes() {
        let now = now_millis();
        let mut complete = history("/a", 400, now);
        complete.extend(history("/b", 90, now));
        complete.extend(history("/c", 5, now));

        let data = complete.clone();
        let loaded = load_home_session_index(
            move |_| {
                let data = data.clone();
                async move {
                    SessionsPageResponse {
                        data,
                        next_cursor: None,
                    }
                }
            },
            false,
        )
        .await;

        let empty = HashSet::new();
        let result = view(&loaded, &[], &empty, now);
        assert_eq!(result, view(&complete, &[], &empty, now));
        assert_eq!(result.len(), HOME_SESSION_LIMIT + SESSION_RECENT_LIMIT + 90 + 5);
    }

    #[tokio::test]
    async fn parity_with_new_re_timed_and_unlisted_directory_local_sessions() {
        let now = now_millis();
        let mut complete = history("/a", 400, now);
        complete.extend(history("/b", 90, now));
        complete.extend(history("/c", 5, now));

        let mut retimed = complete[300].clone();
        retimed.time.created = DateTimeUtcFromMillis(now - 1);
        retimed.time.updated = DateTimeUtcFromMillis(now);

        let known = vec![
            make_session("a-fresh", "/a", now, now, None, None),
            retimed.clone(),
            make_session("d-new", "/d", now, now, None, None),
        ];

        let data = complete.clone();
        let loaded = load_home_session_index(
            move |_| {
                let data = data.clone();
                async move {
                    SessionsPageResponse {
                        data,
                        next_cursor: None,
                    }
                }
            },
            false,
        )
        .await;

        let empty = HashSet::new();
        let result = view(&loaded, &known, &empty, now);
        assert_eq!(result, view(&complete, &known, &empty, now));
        assert!(result.contains(&"a-fresh".to_string()));
        assert!(result.contains(&retimed.id.as_str().to_string()));
        assert!(result.contains(&"d-new".to_string()));
    }

    #[tokio::test]
    async fn parity_with_pending_removals_up_to_the_recent_window_bucket_size() {
        let now = now_millis();
        let mut complete = history("/a", 400, now);
        complete.extend(history("/b", 90, now));
        complete.extend(history("/c", 5, now));

        let removed: HashSet<String> = ids(&complete[..SESSION_RECENT_LIMIT]).into_iter().collect();
        let data = complete.clone();
        let loaded = load_home_session_index(
            move |_| {
                let data = data.clone();
                async move {
                    SessionsPageResponse {
                        data,
                        next_cursor: None,
                    }
                }
            },
            false,
        )
        .await;

        let result = view(&loaded, &[], &removed, now);
        assert_eq!(result, view(&complete, &[], &removed, now));
        assert_eq!(result.len(), HOME_SESSION_LIMIT + SESSION_RECENT_LIMIT + 90 + 5);
        assert!(!result.iter().any(|id| removed.contains(id)));
    }

    #[tokio::test]
    async fn parity_with_a_directory_entirely_inside_the_recent_window() {
        let now = now_millis();
        let hot: Vec<SessionInfo> = history("/hot", 300, now)
            .into_iter()
            .enumerate()
            .map(|(index, mut item)| {
                let i = index as i64;
                item.time.created = DateTimeUtcFromMillis(now - i * 1000 - 500);
                item.time.updated = DateTimeUtcFromMillis(now - i * 1000);
                item
            })
            .collect();

        assert!(
            hot.iter()
                .all(|item| item.time.updated.0 > now - (SESSION_RECENT_WINDOW as i64))
        );
        let data = hot.clone();
        let index = load_home_session_index(
            move |_| {
                let data = data.clone();
                async move {
                    SessionsPageResponse {
                        data,
                        next_cursor: None,
                    }
                }
            },
            false,
        )
        .await;

        assert_eq!(index.len(), HOME_SESSION_INDEX_LIMIT + SESSION_RECENT_LIMIT);
        let empty = HashSet::new();
        assert_eq!(view(&index, &[], &empty, now), view(&hot, &[], &empty, now));
    }
}
pub mod command_palette;
pub mod controller;
pub mod search;
