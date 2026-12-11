//! 1:1 port of `packages/app/src/session/composer/controller.ts`.
//!
//! Wires the session composer region controller, active composer adapter,
//! follow-up prompt queue, drag-drop state, and editor focus restoration
//! (Rule 6: headless Rust without DOM `HTMLDivElement` / `requestAnimationFrame`).

use crate::composer::adapter::{ComposerControls, ModelInputCapabilities};
use crate::composer::submit::{
    ComposerControlsSnapshot, ComposerStateTarget, ControlsAccessor, SelectedModelInfo,
};
use crate::composer::suggestions::machine::ComposerDragState;
use crate::runtime::i18n::language::LanguageContext;
use crate::session::composer::adapter::{
    ActiveComposerAdapterInput, ActiveComposerData, ActiveComposerSessionApi,
    ActiveComposerTransport, ActiveSessionComposerAdapter, DirectoryAccessor, ReadyAccessor,
    ToastCallback, create_active_composer_adapter,
};
use crate::session::composer::queue::{ComposerDelivery, SessionQueue, create_session_queue};
use crate::session::composer::session_composer_region_controller::{
    SessionComposerRegionController, SessionComposerRegionControllerInput,
    create_session_composer_region_controller,
};
use crate::settings::model::{FollowUpBehavior, SettingsModel};
use std::sync::{Arc, Mutex};

pub type ComposerControlsAccessor = Arc<dyn Fn() -> ComposerControls + Send + Sync>;
pub type DragLeaveCallback = Arc<dyn Fn() + Send + Sync>;

/// Headless editor surface supporting focus and cursor restoration (`restoreFocus` in `controller.ts`).
pub trait EditorFocusTarget: Send + Sync {
    fn focus(&self);
    fn set_cursor_position(&self, cursor: usize);
}

fn follow_up_delivery(behavior: FollowUpBehavior) -> ComposerDelivery {
    match behavior {
        FollowUpBehavior::Queue => ComposerDelivery::Queue,
        FollowUpBehavior::Steer => ComposerDelivery::Steer,
    }
}

fn snapshot_controls(controls: &ComposerControls) -> ComposerControlsSnapshot {
    let agent_current = (!controls.agents.current.is_empty())
        .then(|| controls.agents.current.clone());
    let model_current = (controls.model.selection.current)().map(|model| SelectedModelInfo {
        id: model.id,
        provider_id: model.provider_id,
        connection: model.connection,
    });
    let variant_current = (controls.model.selection.variant.current)();
    ComposerControlsSnapshot {
        agent_current,
        model_current,
        variant_current,
        model_loading: controls.model.loading,
        track_session_commit: controls.model.selection.track_session_commit.clone(),
    }
}

/// Headless composer interaction handle tracking drag state and forwarding `on_drag_leave`.
#[derive(Clone)]
pub struct SessionComposerHandle {
    pub adapter: ActiveSessionComposerAdapter,
    controls: ComposerControlsAccessor,
    drag: Arc<Mutex<ComposerDragState>>,
    on_drag_leave: Option<DragLeaveCallback>,
}

impl SessionComposerHandle {
    pub fn drag_state(&self) -> ComposerDragState {
        *self.drag.lock().unwrap()
    }

    pub fn on_drag_enter(&self) {
        *self.drag.lock().unwrap() = ComposerDragState::Active;
    }

    pub fn on_drag_leave(&self) {
        *self.drag.lock().unwrap() = ComposerDragState::Idle;
        if let Some(ref cb) = self.on_drag_leave {
            cb();
        }
    }

    pub fn model_input_capabilities(&self) -> Option<ModelInputCapabilities> {
        let controls = (self.controls)();
        (controls.model.selection.current)().map(|model| model.capabilities.input)
    }
}

/// Drop-zone facade exposed as `controller.drop` in `controller.ts`.
#[derive(Clone)]
pub struct SessionComposerDrop {
    region: SessionComposerRegionController,
    composer: SessionComposerHandle,
    last_editable: Arc<Mutex<bool>>,
}

impl SessionComposerDrop {
    fn editable(&self) -> bool {
        self.region.show_composer() && !self.region.child()
    }

    /// Synchronizes `editable` changes, invoking `composer.on_drag_leave()` whenever `editable` toggles.
    pub fn sync_editable(&self) -> bool {
        let next = self.editable();
        let mut last = self.last_editable.lock().unwrap();
        if *last == next {
            return false;
        }
        *last = next;
        drop(last);
        self.composer.on_drag_leave();
        true
    }

    pub fn active(&self) -> bool {
        self.sync_editable();
        self.editable() && self.composer.drag_state() == ComposerDragState::Active
    }

    pub fn input(&self) -> Option<ModelInputCapabilities> {
        self.composer.model_input_capabilities()
    }
}

/// Input parameters for [`create_session_composer_controller`].
pub struct SessionComposerControllerInput {
    pub session_id: String,
    pub controls: ComposerControlsAccessor,
    pub dock: SessionComposerRegionControllerInput,
    pub settings: SettingsModel,
    pub state: ComposerStateTarget,
    pub ready: ReadyAccessor,
    pub data: Arc<dyn ActiveComposerData>,
    pub api: Arc<dyn ActiveComposerSessionApi>,
    pub transport: ActiveComposerTransport,
    pub directory: DirectoryAccessor,
    pub language: LanguageContext,
    pub on_toast: ToastCallback,
    pub on_drag_leave: Option<DragLeaveCallback>,
}

/// Controller returned by [`create_session_composer_controller`] (`SessionComposerController`).
#[derive(Clone)]
pub struct SessionComposerController {
    pub session_id: String,
    pub region: SessionComposerRegionController,
    pub composer: SessionComposerHandle,
    pub drop: SessionComposerDrop,
    settings: SettingsModel,
    queue: Arc<Mutex<SessionQueue>>,
    editor: Arc<Mutex<Option<Arc<dyn EditorFocusTarget>>>>,
}

impl SessionComposerController {
    /// Attaches or clears the headless editor target and notifies `region.set_prompt_ref()`.
    pub fn set_editor(&self, target: Option<Arc<dyn EditorFocusTarget>>) {
        *self.editor.lock().unwrap() = target;
        (self.composer.adapter.set_editor)();
    }

    /// Restores focus and cursor position on the currently attached editor, if any.
    pub fn restore_focus(&self, cursor: usize) -> bool {
        let target = self.editor.lock().unwrap().clone();
        let Some(editor) = target else {
            return false;
        };
        editor.focus();
        editor.set_cursor_position(cursor);
        true
    }

    /// Returns whether the composer is currently editable (`region.showComposer() && !region.child()`).
    pub fn editable(&self) -> bool {
        self.region.show_composer() && !self.region.child()
    }

    /// Mirrors `createEffect(on(editable, () => composer.onDragLeave()))`.
    pub fn sync_editable(&self) -> bool {
        self.drop.sync_editable()
    }

    /// Returns a live snapshot of the session queue synchronized with `adapter.working()`
    /// and `settings.general().follow_up_behavior()`.
    pub fn queue(&self) -> SessionQueue {
        let mut guard = self.queue.lock().unwrap();
        guard.working = (self.composer.adapter.adapter.working)();
        guard.behavior = follow_up_delivery(self.settings.general().follow_up_behavior());
        guard.clone()
    }

    /// Mutates the underlying [`SessionQueue`] state (e.g. entering/leaving queue edit mode).
    pub fn with_queue_mut<R>(&self, f: impl FnOnce(&mut SessionQueue) -> R) -> R {
        let mut guard = self.queue.lock().unwrap();
        guard.working = (self.composer.adapter.adapter.working)();
        guard.behavior = follow_up_delivery(self.settings.general().follow_up_behavior());
        f(&mut guard)
    }
}

/// Builds a [`SessionComposerController`] (`createSessionComposerController`).
pub fn create_session_composer_controller(
    input: SessionComposerControllerInput,
) -> SessionComposerController {
    let region = create_session_composer_region_controller(input.dock);
    let region_for_submit = region.clone();
    let region_for_editor = region.clone();

    let controls_for_adapter = Arc::clone(&input.controls);
    let controls_accessor: ControlsAccessor =
        Arc::new(move || snapshot_controls(&controls_for_adapter()));

    let adapter = create_active_composer_adapter(ActiveComposerAdapterInput {
        session_id: input.session_id.clone(),
        state: input.state,
        ready: input.ready,
        controls: controls_accessor,
        submitted: Arc::new(move || region_for_submit.on_response_submit()),
        set_editor: Arc::new(move || region_for_editor.set_prompt_ref()),
        data: input.data,
        api: input.api,
        transport: input.transport,
        directory: input.directory,
        language: input.language,
        on_toast: input.on_toast,
    });

    let initial_working = (adapter.adapter.working)();
    let initial_behavior = follow_up_delivery(input.settings.general().follow_up_behavior());
    let queue = Arc::new(Mutex::new(create_session_queue(
        input.session_id.clone(),
        initial_working,
        initial_behavior,
    )));

    let composer = SessionComposerHandle {
        adapter,
        controls: input.controls,
        drag: Arc::new(Mutex::new(ComposerDragState::Idle)),
        on_drag_leave: input.on_drag_leave,
    };

    let initial_editable = region.show_composer() && !region.child();
    let last_editable = Arc::new(Mutex::new(initial_editable));
    let drop = SessionComposerDrop {
        region: region.clone(),
        composer: composer.clone(),
        last_editable,
    };

    SessionComposerController {
        session_id: input.session_id,
        region,
        composer,
        drop,
        settings: input.settings,
        queue,
        editor: Arc::new(Mutex::new(None)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::adapter::{
        ComposerAgentControls, ComposerAgentInfo, ComposerModelControls, ComposerModelSelection,
        ComposerSelectedModel, ComposerVariantSelection, ModelCapabilities,
    };
    use crate::composer::submit::{
        BoxFuture as ComposerBoxFuture, SessionCurrentState, SessionRunStatus,
        create_memory_composer_state,
    };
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
    use crate::session::composer::adapter::InterruptOutcome;
    use crate::session::requests::background::SessionRunStatus as ReqRunStatus;
    use crate::session::requests::model::{
        BoxFuture as ReqBoxFuture, SessionRequestApi, SessionRequestDataSource,
        SessionRequestModelInput, create_session_request_model,
    };
    use crate::settings::model::SettingsProviderProps;
    use serde_json::Value;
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
    struct StubReqData {
        sessions: Mutex<Vec<SessionInfo>>,
        permissions: Mutex<Vec<PermissionRequest>>,
    }

    impl SessionRequestDataSource for StubReqData {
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
        fn session_status(&self, _session_id: &str) -> ReqRunStatus {
            ReqRunStatus::Idle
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
        fn shell_sync(&self, _directory: &str) -> ReqBoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }
        fn form_sync(&self, _session_id: &str) -> ReqBoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }
        fn permission_sync(&self, _session_id: &str) -> ReqBoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }
    }

    struct StubReqApi;
    impl SessionRequestApi for StubReqApi {
        fn session_background(&self, _session_id: &str) -> ReqBoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }
        fn permission_reply(
            &self,
            _session_id: &str,
            _request_id: &str,
            _decision: PermissionReply,
        ) -> ReqBoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }
    }

    struct StubComposerData {
        status: Mutex<SessionRunStatus>,
    }

    impl ActiveComposerData for StubComposerData {
        fn session_status(&self, _session_id: &str) -> SessionRunStatus {
            *self.status.lock().unwrap()
        }
        fn session_current(&self, _session_id: &str) -> Option<SessionCurrentState> {
            None
        }
        fn session_input_has(&self, _session_id: &str, _message_id: &str) -> bool {
            false
        }
        fn session_message_get(&self, _session_id: &str, _message_id: &str) -> bool {
            false
        }
        fn session_message_list(&self, _session_id: &str) -> Vec<SessionMessageInfo> {
            Vec::new()
        }
        fn session_pending_list(&self, _session_id: &str) -> Vec<String> {
            Vec::new()
        }
        fn set_session_status(&self, _session_id: &str, status: SessionRunStatus) {
            *self.status.lock().unwrap() = status;
        }
    }

    struct StubComposerApi;
    impl ActiveComposerSessionApi for StubComposerApi {
        fn interrupt(
            &self,
            _session_id: &str,
            _resume: bool,
        ) -> ComposerBoxFuture<Result<InterruptOutcome, String>> {
            Box::pin(async { Ok(InterruptOutcome { interrupted: true }) })
        }
        fn wait(&self, _session_id: &str) -> ComposerBoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }
        fn message_list_desc(
            &self,
            _session_id: &str,
            _limit: usize,
        ) -> ComposerBoxFuture<Result<Vec<SessionMessageInfo>, String>> {
            Box::pin(async { Ok(Vec::new()) })
        }
        fn revert_stage(
            &self,
            _session_id: &str,
            _message_id: &str,
            _files: bool,
        ) -> ComposerBoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }
        fn revert_clear(&self, _session_id: &str) -> ComposerBoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }
    }

    struct StubEditor {
        focus_calls: AtomicUsize,
        last_cursor: Mutex<Option<usize>>,
    }

    impl EditorFocusTarget for StubEditor {
        fn focus(&self) {
            self.focus_calls.fetch_add(1, Ordering::SeqCst);
        }
        fn set_cursor_position(&self, cursor: usize) {
            *self.last_cursor.lock().unwrap() = Some(cursor);
        }
    }

    fn noop_transport() -> ActiveComposerTransport {
        ActiveComposerTransport {
            handoff: None,
            switch_agent: Arc::new(|_| Box::pin(async { Ok(()) })),
            switch_model: Arc::new(|_| Box::pin(async { Ok(()) })),
            shell: Arc::new(|_| Box::pin(async { Ok(()) })),
            command: Arc::new(|_| Box::pin(async { Ok(()) })),
            revert_commit: Arc::new(|_| Box::pin(async { Ok(()) })),
            file_list: Arc::new(|_| Box::pin(async { Ok(Vec::new()) })),
            prompt: Arc::new(|_| Box::pin(async { Ok(()) })),
        }
    }

    fn make_controls(image: bool, pdf: bool) -> ComposerControls {
        ComposerControls {
            agents: ComposerAgentControls {
                available: vec![ComposerAgentInfo {
                    name: "build".to_owned(),
                    hidden: None,
                    mode: "primary".to_owned(),
                }],
                options: vec!["build".to_owned()],
                color: Arc::new(|_| String::new()),
                current: "build".to_owned(),
                visible: true,
                select: Arc::new(|_| {}),
            },
            model: ComposerModelControls {
                selection: ComposerModelSelection {
                    ready: Arc::new(|| true),
                    current: Arc::new(move || {
                        Some(ComposerSelectedModel {
                            id: "claude-4".to_owned(),
                            provider_id: "anthropic".to_owned(),
                            connection: None,
                            capabilities: ModelCapabilities {
                                input: ModelInputCapabilities { image, pdf },
                            },
                        })
                    }),
                    variant: ComposerVariantSelection {
                        current: Arc::new(|| None),
                        list: Arc::new(Vec::new),
                        set: Arc::new(|_| {}),
                    },
                    track_session_commit: None,
                },
                paid: true,
                loading: false,
            },
        }
    }

    #[test]
    fn wires_region_queue_editor_focus_and_clears_drag_on_editable_change() {
        let req_data = Arc::new(StubReqData {
            sessions: Mutex::new(vec![make_session("ses_1")]),
            permissions: Mutex::new(Vec::new()),
        });
        let req_model = create_session_request_model(SessionRequestModelInput {
            session_id: Arc::new(|| Some("ses_1".to_owned())),
            directory: Arc::new(|| "/repo".to_owned()),
            connection_status: Arc::new(|| ServerConnectionStatus::Connected),
            auto_approve: Arc::new(|| false),
            data: Arc::clone(&req_data) as Arc<dyn SessionRequestDataSource>,
            api: Arc::new(StubReqApi),
            language: LanguageContext::default(),
            on_toast: Arc::new(|_, _| {}),
        });

        let parent_id = Arc::new(Mutex::new(None::<String>));
        let parent_reader = Arc::clone(&parent_id);
        let prompt_ref_calls = Arc::new(AtomicUsize::new(0));
        let prompt_ref_cb = Arc::clone(&prompt_ref_calls);
        let submit_calls = Arc::new(AtomicUsize::new(0));
        let submit_cb = Arc::clone(&submit_calls);
        let drag_leaves = Arc::new(AtomicUsize::new(0));
        let drag_leaves_cb = Arc::clone(&drag_leaves);

        let settings = SettingsModel::new(SettingsProviderProps::default());
        settings
            .general()
            .set_follow_up_behavior(FollowUpBehavior::Queue);

        let composer_data = Arc::new(StubComposerData {
            status: Mutex::new(SessionRunStatus::Running),
        });

        let controller = create_session_composer_controller(SessionComposerControllerInput {
            session_id: "ses_1".to_owned(),
            controls: Arc::new(|| make_controls(true, false)),
            dock: SessionComposerRegionControllerInput {
                state: req_model,
                parent_id: Arc::new(move || parent_reader.lock().unwrap().clone()),
                centered: Arc::new(|| false),
                on_response_submit: Arc::new(move || {
                    submit_cb.fetch_add(1, Ordering::SeqCst);
                }),
                open_parent: Arc::new(|| {}),
                set_prompt_ref: Arc::new(move || {
                    prompt_ref_cb.fetch_add(1, Ordering::SeqCst);
                }),
                set_dock_ref: Arc::new(|| {}),
            },
            settings: settings.clone(),
            state: create_memory_composer_state(None),
            ready: Arc::new(|| true),
            data: Arc::clone(&composer_data) as Arc<dyn ActiveComposerData>,
            api: Arc::new(StubComposerApi),
            transport: noop_transport(),
            directory: Arc::new(|| "/repo".to_owned()),
            language: LanguageContext::default(),
            on_toast: Arc::new(|_, _| {}),
            on_drag_leave: Some(Arc::new(move || {
                drag_leaves_cb.fetch_add(1, Ordering::SeqCst);
            })),
        });

        assert_eq!(controller.session_id, "ses_1");
        assert!(controller.editable());
        assert_eq!(
            controller.drop.input(),
            Some(ModelInputCapabilities {
                image: true,
                pdf: false,
            })
        );

        // Queue mirrors working state and follow-up behavior setting.
        assert_eq!(controller.queue().delivery(), ComposerDelivery::Queue);
        settings
            .general()
            .set_follow_up_behavior(FollowUpBehavior::Steer);
        assert_eq!(controller.queue().delivery(), ComposerDelivery::Steer);

        // Editor attachment notifies region.set_prompt_ref and enables restore_focus.
        assert!(!controller.restore_focus(4));
        let editor = Arc::new(StubEditor {
            focus_calls: AtomicUsize::new(0),
            last_cursor: Mutex::new(None),
        });
        controller.set_editor(Some(Arc::clone(&editor) as Arc<dyn EditorFocusTarget>));
        assert_eq!(prompt_ref_calls.load(Ordering::SeqCst), 1);
        assert!(controller.restore_focus(7));
        assert_eq!(editor.focus_calls.load(Ordering::SeqCst), 1);
        assert_eq!(*editor.last_cursor.lock().unwrap(), Some(7));

        // Adapter submitted callback forwards to region.on_response_submit.
        (controller.composer.adapter.adapter.submitted)();
        assert_eq!(submit_calls.load(Ordering::SeqCst), 1);

        // Drag active while editable -> true; blocking permission hides composer & triggers on_drag_leave.
        controller.composer.on_drag_enter();
        assert!(controller.drop.active());
        req_data
            .permissions
            .lock()
            .unwrap()
            .push(make_permission("per_1", "ses_1"));
        assert!(!controller.editable());
        assert!(!controller.drop.active());
        assert_eq!(drag_leaves.load(Ordering::SeqCst), 1);

        // Unblocking restores editable, and child session makes editable false again.
        req_data.permissions.lock().unwrap().clear();
        assert!(controller.editable());
        assert!(controller.sync_editable());
        assert_eq!(drag_leaves.load(Ordering::SeqCst), 2);

        *parent_id.lock().unwrap() = Some("ses_parent".to_owned());
        assert!(!controller.editable());
        assert!(!controller.drop.active());
        assert_eq!(drag_leaves.load(Ordering::SeqCst), 3);
    }
}
