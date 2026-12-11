//! 1:1 port of `packages/app/src/shell/layout/project-avatar-state.ts`.

use crate::runtime::server::registry::{
    ServerConnection, ServerConnectionAny, ServerConnectionKey,
};
use crate::schema::form::Info as FormInfo;
use crate::schema::permission::Request as PermissionRequest;
use crate::schema::session::Info as SessionInfo;
use crate::session::requests::session_request_tree::{
    session_form_request, session_permission_request,
};
use crate::shell::notifications::notification::ServerNotificationState;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingInboxItem {
    pub kind: String,
}

pub trait SessionAvatarDataSource {
    fn session_list(&self) -> Vec<SessionInfo>;
    fn session_family(&self, session_id: &str) -> Vec<String>;
    fn session_get(&self, session_id: &str) -> Option<SessionInfo>;
    fn session_root(&self, session_id: &str) -> Option<String>;
    fn session_status(&self, session_id: &str) -> &str;
    fn session_pending_list(&self, session_id: &str) -> Vec<PendingInboxItem>;
    fn session_permissions(&self, session_id: &str) -> Option<&[PermissionRequest]>;
    fn session_forms(&self, session_id: &str) -> Option<&[FormInfo]>;
}

pub trait SessionAvatarNotificationSource {
    fn session_unseen_count(&self, session_id: &str) -> usize;
    fn session_unseen_has_error(&self, session_id: &str) -> bool;
}

impl SessionAvatarNotificationSource for ServerNotificationState {
    fn session_unseen_count(&self, session_id: &str) -> usize {
        ServerNotificationState::session_unseen_count(self, session_id)
    }

    fn session_unseen_has_error(&self, session_id: &str) -> bool {
        ServerNotificationState::session_unseen_has_error(self, session_id)
    }
}

pub struct SessionTabAvatarContext<'a, D, N>
where
    D: SessionAvatarDataSource + ?Sized,
    N: SessionAvatarNotificationSource + ?Sized,
{
    pub data: &'a D,
    pub notification: &'a N,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionTabAvatarState {
    pub unread: bool,
    pub failed: bool,
    pub loading: bool,
}

pub fn resolve_server_connection<'a>(
    servers: &'a [ServerConnectionAny],
    server_key: &ServerConnectionKey,
) -> Option<&'a ServerConnectionAny> {
    servers
        .iter()
        .find(|item| ServerConnection::key(item) == *server_key)
}

pub fn use_session_tab_avatar_state<D, N>(
    ctx: Option<SessionTabAvatarContext<'_, D, N>>,
    auto_approve_permissions: bool,
    session_id: &str,
    root: bool,
) -> SessionTabAvatarState
where
    D: SessionAvatarDataSource + ?Sized,
    N: SessionAvatarNotificationSource + ?Sized,
{
    let Some(ctx) = ctx else {
        return SessionTabAvatarState::default();
    };

    let sessions: Vec<SessionInfo> = if !root {
        ctx.data.session_list()
    } else {
        let mut seen = HashSet::new();
        seen.insert(session_id.to_owned());
        let mut ids = vec![session_id.to_owned()];
        for id in ctx.data.session_family(session_id) {
            if seen.insert(id.clone()) {
                ids.push(id);
            }
        }
        ids.into_iter()
            .filter_map(|id| ctx.data.session_get(&id))
            .collect()
    };

    let has_permissions = if auto_approve_permissions {
        false
    } else {
        session_permission_request(
            &sessions,
            |id| ctx.data.session_permissions(id),
            Some(session_id),
            |_| true,
        )
        .is_some()
    };

    let has_forms = session_form_request(
        &sessions,
        |id| ctx.data.session_forms(id),
        Some(session_id),
    )
    .is_some();

    let needs_attention = has_permissions || has_forms;

    let unread = needs_attention || ctx.notification.session_unseen_count(session_id) > 0;

    let failed = !needs_attention
        && sessions
            .iter()
            .any(|session| ctx.notification.session_unseen_has_error(session.id.as_str()));

    let loading = if needs_attention {
        false
    } else {
        // Like the TUI, work waiting in the inbox counts as busy; parked synthetic context does not.
        let busy = |id: &str| {
            ctx.data.session_status(id) == "running"
                || ctx
                    .data
                    .session_pending_list(id)
                    .iter()
                    .any(|item| item.kind != "synthetic")
        };

        if root {
            ctx.data.session_list().iter().any(|session| {
                ctx.data.session_root(session.id.as_str()).as_deref() == Some(session_id)
                    && busy(session.id.as_str())
            })
        } else {
            busy(session_id)
        }
    };

    SessionTabAvatarState {
        unread,
        failed,
        loading,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::form::{self, Field, StringField};
    use crate::schema::location;
    use crate::schema::money::USD;
    use crate::schema::permission;
    use crate::schema::project;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session::{self, Time};
    use crate::schema::session_id::SessionID;
    use crate::schema::token_usage;
    use serde_json::{Map, Value, json};
    use std::collections::HashMap;

    fn sid(s: &str) -> SessionID {
        serde_json::from_value(Value::String(s.to_owned())).unwrap()
    }

    fn make_session(id: &str, parent: Option<&str>) -> SessionInfo {
        session::Info {
            id: sid(id),
            parent_id: parent.map(sid),
            fork: None,
            project_id: project::ID::new("prj_1"),
            agent: None,
            model: None,
            cost: USD(0.0),
            tokens: token_usage::Info::default(),
            outcome: None,
            time: Time {
                created: DateTimeUtcFromMillis(0),
                updated: DateTimeUtcFromMillis(0),
                idle: None,
                viewed: None,
                archived: None,
            },
            title: None,
            share: None,
            location: location::Ref {
                directory: AbsolutePath::new("/repo"),
                workspace_id: None,
            },
            subpath: None,
            metadata: None,
            permissions: None,
            revert: None,
        }
    }

    fn make_permission(id: &str, session_id: &str) -> PermissionRequest {
        PermissionRequest {
            id: permission::ID::parse(id).unwrap(),
            created: None,
            session_id: sid(session_id),
            action: "bash".to_owned(),
            resources: Vec::new(),
            save: None,
            metadata: None,
            source: None,
            message: None,
        }
    }

    fn make_form(id: &str, session_id: &str, kind: &str) -> FormInfo {
        let mut meta = Map::new();
        meta.insert("kind".to_owned(), json!(kind));
        FormInfo {
            id: form::ID::parse(id).unwrap(),
            session_id: session_id.to_owned(),
            title: "Question".to_owned(),
            metadata: Some(meta),
            fields: vec![Field::String(StringField {
                key: "q0".to_owned(),
                ..Default::default()
            })],
        }
    }

    #[derive(Default)]
    struct FakeData {
        sessions: Vec<SessionInfo>,
        families: HashMap<String, Vec<String>>,
        roots: HashMap<String, String>,
        statuses: HashMap<String, String>,
        pending: HashMap<String, Vec<PendingInboxItem>>,
        permissions: HashMap<String, Vec<PermissionRequest>>,
        forms: HashMap<String, Vec<FormInfo>>,
    }

    impl SessionAvatarDataSource for FakeData {
        fn session_list(&self) -> Vec<SessionInfo> {
            self.sessions.clone()
        }

        fn session_family(&self, session_id: &str) -> Vec<String> {
            self.families.get(session_id).cloned().unwrap_or_default()
        }

        fn session_get(&self, session_id: &str) -> Option<SessionInfo> {
            self.sessions
                .iter()
                .find(|s| s.id.as_str() == session_id)
                .cloned()
        }

        fn session_root(&self, session_id: &str) -> Option<String> {
            self.roots.get(session_id).cloned()
        }

        fn session_status(&self, session_id: &str) -> &str {
            self.statuses
                .get(session_id)
                .map(String::as_str)
                .unwrap_or("idle")
        }

        fn session_pending_list(&self, session_id: &str) -> Vec<PendingInboxItem> {
            self.pending.get(session_id).cloned().unwrap_or_default()
        }

        fn session_permissions(&self, session_id: &str) -> Option<&[PermissionRequest]> {
            self.permissions.get(session_id).map(Vec::as_slice)
        }

        fn session_forms(&self, session_id: &str) -> Option<&[FormInfo]> {
            self.forms.get(session_id).map(Vec::as_slice)
        }
    }

    #[derive(Default)]
    struct FakeNotif {
        unseen: HashMap<String, usize>,
        errors: HashMap<String, bool>,
    }

    impl SessionAvatarNotificationSource for FakeNotif {
        fn session_unseen_count(&self, session_id: &str) -> usize {
            self.unseen.get(session_id).copied().unwrap_or(0)
        }

        fn session_unseen_has_error(&self, session_id: &str) -> bool {
            self.errors.get(session_id).copied().unwrap_or(false)
        }
    }

    #[test]
    fn returns_all_false_when_server_context_is_missing() {
        let state = use_session_tab_avatar_state::<FakeData, FakeNotif>(None, false, "root", false);
        assert_eq!(state, SessionTabAvatarState::default());
    }

    #[test]
    fn attention_sets_unread_and_suppresses_failed_and_loading() {
        let mut data = FakeData {
            sessions: vec![make_session("root", None), make_session("child", Some("root"))],
            ..FakeData::default()
        };
        data.statuses.insert("root".to_owned(), "running".to_owned());
        data.permissions
            .insert("child".to_owned(), vec![make_permission("perm-1", "child")]);

        let mut notif = FakeNotif::default();
        notif.errors.insert("root".to_owned(), true);

        let ctx = SessionTabAvatarContext {
            data: &data,
            notification: &notif,
        };

        // Permission request needs attention -> unread=true, failed=false, loading=false.
        assert_eq!(
            use_session_tab_avatar_state(Some(ctx), false, "root", false),
            SessionTabAvatarState {
                unread: true,
                failed: false,
                loading: false,
            }
        );

        // Auto-approve suppresses permission attention -> failed & loading become visible.
        let ctx2 = SessionTabAvatarContext {
            data: &data,
            notification: &notif,
        };
        assert_eq!(
            use_session_tab_avatar_state(Some(ctx2), true, "root", false),
            SessionTabAvatarState {
                unread: false,
                failed: true,
                loading: true,
            }
        );

        // Form request still demands attention even with auto-approve enabled.
        data.forms
            .insert("child".to_owned(), vec![make_form("frm_1", "child", "question")]);
        let ctx3 = SessionTabAvatarContext {
            data: &data,
            notification: &notif,
        };
        assert_eq!(
            use_session_tab_avatar_state(Some(ctx3), true, "root", false),
            SessionTabAvatarState {
                unread: true,
                failed: false,
                loading: false,
            }
        );
    }

    #[test]
    fn parked_synthetic_inbox_does_not_count_as_loading_but_real_inbox_work_does() {
        let mut data = FakeData {
            sessions: vec![make_session("s1", None)],
            ..FakeData::default()
        };
        data.pending.insert(
            "s1".to_owned(),
            vec![PendingInboxItem {
                kind: "synthetic".to_owned(),
            }],
        );
        let notif = FakeNotif::default();

        assert_eq!(
            use_session_tab_avatar_state(
                Some(SessionTabAvatarContext {
                    data: &data,
                    notification: &notif,
                }),
                false,
                "s1",
                false,
            ),
            SessionTabAvatarState {
                unread: false,
                failed: false,
                loading: false,
            }
        );

        data.pending.insert(
            "s1".to_owned(),
            vec![
                PendingInboxItem {
                    kind: "synthetic".to_owned(),
                },
                PendingInboxItem {
                    kind: "user".to_owned(),
                },
            ],
        );

        assert_eq!(
            use_session_tab_avatar_state(
                Some(SessionTabAvatarContext {
                    data: &data,
                    notification: &notif,
                }),
                false,
                "s1",
                false,
            ),
            SessionTabAvatarState {
                unread: false,
                failed: false,
                loading: true,
            }
        );
    }

    #[test]
    fn root_mode_scopes_errors_to_family_and_loading_to_sessions_with_matching_root() {
        let mut data = FakeData {
            sessions: vec![
                make_session("root", None),
                make_session("child", Some("root")),
                make_session("other", None),
            ],
            ..FakeData::default()
        };
        data.families
            .insert("root".to_owned(), vec!["child".to_owned()]);
        data.roots.insert("root".to_owned(), "root".to_owned());
        data.roots.insert("child".to_owned(), "root".to_owned());
        data.roots.insert("other".to_owned(), "other".to_owned());
        data.statuses
            .insert("child".to_owned(), "running".to_owned());

        let mut notif = FakeNotif::default();
        notif.errors.insert("other".to_owned(), true);
        notif.unseen.insert("root".to_owned(), 2);

        // In root mode, error on unrelated session "other" does not fail "root",
        // while running child under root makes "root" loading=true.
        assert_eq!(
            use_session_tab_avatar_state(
                Some(SessionTabAvatarContext {
                    data: &data,
                    notification: &notif,
                }),
                false,
                "root",
                true,
            ),
            SessionTabAvatarState {
                unread: true,
                failed: false,
                loading: true,
            }
        );
    }
}
