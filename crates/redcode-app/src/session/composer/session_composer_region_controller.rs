//! 1:1 port of `packages/app/src/session/composer/session-composer-region-controller.ts`.
//!
//! Pure headless controller (Rule 6: no DOM `HTMLDivElement` handles).

use crate::session::requests::model::SessionRequestModel;
use std::sync::Arc;

pub type ParentIdAccessor = Arc<dyn Fn() -> Option<String> + Send + Sync>;
pub type CenteredAccessor = Arc<dyn Fn() -> bool + Send + Sync>;
pub type RegionActionCallback = Arc<dyn Fn() + Send + Sync>;

/// Input configuration for [`create_session_composer_region_controller`].
pub struct SessionComposerRegionControllerInput {
    pub state: SessionRequestModel,
    pub parent_id: ParentIdAccessor,
    pub centered: CenteredAccessor,
    pub on_response_submit: RegionActionCallback,
    pub open_parent: RegionActionCallback,
    pub set_prompt_ref: RegionActionCallback,
    pub set_dock_ref: RegionActionCallback,
}

/// Controller governing visibility and callbacks for the session composer region,
/// mirroring `SessionComposerRegionController`.
#[derive(Clone)]
pub struct SessionComposerRegionController {
    pub state: SessionRequestModel,
    parent_id: ParentIdAccessor,
    centered: CenteredAccessor,
    on_response_submit: RegionActionCallback,
    open_parent: RegionActionCallback,
    set_prompt_ref: RegionActionCallback,
    set_dock_ref: RegionActionCallback,
}

impl SessionComposerRegionController {
    pub fn new(input: SessionComposerRegionControllerInput) -> Self {
        Self {
            state: input.state,
            parent_id: input.parent_id,
            centered: input.centered,
            on_response_submit: input.on_response_submit,
            open_parent: input.open_parent,
            set_prompt_ref: input.set_prompt_ref,
            set_dock_ref: input.set_dock_ref,
        }
    }

    pub fn centered(&self) -> bool {
        (self.centered)()
    }

    pub fn on_response_submit(&self) {
        (self.on_response_submit)()
    }

    pub fn open_parent(&self) {
        (self.open_parent)()
    }

    pub fn set_prompt_ref(&self) {
        (self.set_prompt_ref)()
    }

    pub fn set_dock_ref(&self) {
        (self.set_dock_ref)()
    }

    pub fn parent_id(&self) -> Option<String> {
        (self.parent_id)()
    }

    pub fn child(&self) -> bool {
        self.parent_id().is_some_and(|id| !id.is_empty())
    }

    pub fn show_composer(&self) -> bool {
        !self.state.blocked() || self.child()
    }
}

pub fn create_session_composer_region_controller(
    input: SessionComposerRegionControllerInput,
) -> SessionComposerRegionController {
    SessionComposerRegionController::new(input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::i18n::language::LanguageContext;
    use crate::runtime::server::client::ServerConnectionStatus;
    use crate::schema::form::Info as FormInfo;
    use crate::schema::location;
    use crate::schema::money::USD;
    use crate::schema::permission::{self, Reply as PermissionReply, Request as PermissionRequest};
    use crate::schema::project;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session::{Info as SessionInfo, Time};
    use crate::schema::session_id::SessionID;
    use crate::schema::session_message::Info as SessionMessageInfo;
    use crate::schema::shell::Info as ShellInfo;
    use crate::schema::token_usage;
    use crate::session::requests::background::SessionRunStatus;
    use crate::session::requests::model::{
        BoxFuture, SessionRequestApi, SessionRequestDataSource, SessionRequestModelInput,
        create_session_request_model,
    };
    use serde_json::Value;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn sid(s: &str) -> SessionID {
        serde_json::from_value(Value::String(s.to_owned())).unwrap()
    }

    fn make_session(id: &str) -> SessionInfo {
        SessionInfo {
            id: sid(id),
            parent_id: None,
            fork: None,
            project_id: project::ID::new("prj_1"),
            agent: None,
            model: None,
            cost: USD::ZERO,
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

    #[derive(Default)]
    struct StubData {
        sessions: Mutex<Vec<SessionInfo>>,
        permissions: Mutex<Vec<PermissionRequest>>,
    }

    impl SessionRequestDataSource for StubData {
        fn session_list(&self) -> Vec<SessionInfo> {
            self.sessions.lock().unwrap().clone()
        }
        fn session_get(&self, session_id: &str) -> Option<SessionInfo> {
            self.sessions
                .lock()
                .unwrap()
                .iter()
                .find(|s| s.id.as_str() == session_id)
                .cloned()
        }
        fn session_status(&self, _session_id: &str) -> SessionRunStatus {
            SessionRunStatus::Idle
        }
        fn session_messages(&self, _session_id: &str) -> Vec<SessionMessageInfo> {
            Vec::new()
        }
        fn session_forms(&self, _session_id: &str) -> Vec<FormInfo> {
            Vec::new()
        }
        fn session_permissions(&self, _session_id: &str) -> Vec<PermissionRequest> {
            self.permissions.lock().unwrap().clone()
        }
        fn shell_list(&self, _directory: &str) -> Vec<ShellInfo> {
            Vec::new()
        }
        fn shell_sync(&self, _directory: &str) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }
        fn form_sync(&self, _session_id: &str) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }
        fn permission_sync(&self, _session_id: &str) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }
    }

    struct StubApi;

    impl SessionRequestApi for StubApi {
        fn session_background(&self, _session_id: &str) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }
        fn permission_reply(
            &self,
            _session_id: &str,
            _request_id: &str,
            _decision: PermissionReply,
        ) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }
    }

    #[test]
    fn hides_composer_when_root_session_is_blocked_and_keeps_it_for_child_sessions() {
        let data = Arc::new(StubData {
            sessions: Mutex::new(vec![make_session("ses_1")]),
            permissions: Mutex::new(Vec::new()),
        });
        let request_model = create_session_request_model(SessionRequestModelInput {
            session_id: Arc::new(|| Some("ses_1".to_owned())),
            directory: Arc::new(|| "/repo".to_owned()),
            connection_status: Arc::new(|| ServerConnectionStatus::Connected),
            auto_approve: Arc::new(|| false),
            data: Arc::clone(&data) as Arc<dyn SessionRequestDataSource>,
            api: Arc::new(StubApi),
            language: LanguageContext::default(),
            on_toast: Arc::new(|_, _| {}),
        });

        let parent_id = Arc::new(Mutex::new(None::<String>));
        let parent_reader = Arc::clone(&parent_id);
        let centered = Arc::new(Mutex::new(true));
        let centered_reader = Arc::clone(&centered);

        let submits = Arc::new(AtomicUsize::new(0));
        let opens = Arc::new(AtomicUsize::new(0));
        let prompt_refs = Arc::new(AtomicUsize::new(0));
        let dock_refs = Arc::new(AtomicUsize::new(0));

        let submits_cb = Arc::clone(&submits);
        let opens_cb = Arc::clone(&opens);
        let prompt_refs_cb = Arc::clone(&prompt_refs);
        let dock_refs_cb = Arc::clone(&dock_refs);

        let controller =
            create_session_composer_region_controller(SessionComposerRegionControllerInput {
                state: request_model,
                parent_id: Arc::new(move || parent_reader.lock().unwrap().clone()),
                centered: Arc::new(move || *centered_reader.lock().unwrap()),
                on_response_submit: Arc::new(move || {
                    submits_cb.fetch_add(1, Ordering::SeqCst);
                }),
                open_parent: Arc::new(move || {
                    opens_cb.fetch_add(1, Ordering::SeqCst);
                }),
                set_prompt_ref: Arc::new(move || {
                    prompt_refs_cb.fetch_add(1, Ordering::SeqCst);
                }),
                set_dock_ref: Arc::new(move || {
                    dock_refs_cb.fetch_add(1, Ordering::SeqCst);
                }),
            });

        assert!(controller.centered());
        assert!(!controller.child());
        assert!(controller.show_composer());

        // Block the root session with a pending permission -> composer hides.
        data.permissions
            .lock()
            .unwrap()
            .push(make_permission("per_1", "ses_1"));
        assert!(controller.state.blocked());
        assert!(!controller.show_composer());

        // Empty parent string still counts as non-child (matching JS `!!"" === false`).
        *parent_id.lock().unwrap() = Some(String::new());
        assert!(!controller.child());
        assert!(!controller.show_composer());

        // Non-empty parent ID marks child session -> composer remains visible even when blocked.
        *parent_id.lock().unwrap() = Some("ses_parent".to_owned());
        assert!(controller.child());
        assert_eq!(controller.parent_id().as_deref(), Some("ses_parent"));
        assert!(controller.show_composer());

        // Verify forwarded callbacks and centered accessor.
        *centered.lock().unwrap() = false;
        assert!(!controller.centered());

        controller.on_response_submit();
        controller.open_parent();
        controller.set_prompt_ref();
        controller.set_dock_ref();

        assert_eq!(submits.load(Ordering::SeqCst), 1);
        assert_eq!(opens.load(Ordering::SeqCst), 1);
        assert_eq!(prompt_refs.load(Ordering::SeqCst), 1);
        assert_eq!(dock_refs.load(Ordering::SeqCst), 1);
    }
}
