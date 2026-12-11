//! 1:1 port of `packages/app/src/session/timeline/controller.tsx`.
//!
//! Headless timeline controller, projection wiring, rename/export/delete actions, and
//! delete confirmation model (Rule 6: no JSX / DOM dialog elements; Rule 8: English-only).

use crate::runtime::i18n::language::LanguageContext;
use crate::runtime::platform::platform::Platform;
use crate::runtime::server::persistence::ServerKey;
use crate::runtime::server::scope::SessionStateKey;
use crate::schema::session::Info as SessionInfo;
use crate::schema::session_inbox::{Delivery, Info as SessionInboxInfo};
use crate::schema::session_message::{
    AssistantContent, Info as SessionMessageInfo, ToolState, User as SessionMessageUser,
};
use crate::session::commands::export::{
    SessionExportApi, SessionFilenameInput, fetch_session_export, save_session_export,
    session_export_filename,
};
use crate::session::model::{SessionModel, SessionStatus as SessionModelStatus};
use crate::session::requests::session_request_tree::session_tree_ids;
use crate::session::session_layout::SessionRouteParams;
use crate::session::timeline::controller_projection::{
    TimelineChildTitleInput, apply_timeline_message_handoff, timeline_child_title,
    visible_timeline_messages,
};
use crate::session::timeline::projection::{
    ReactiveTimelineProjection, ReactiveTimelineProjectionInput, create_timeline_projection,
};
use crate::session::title::session_title;
use crate::session_ui::timeline::detail::{TimelineDetail, TimelineExpansion, TimelinePlacement};
use crate::session_ui::timeline::projection::{
    ReasoningMode, SessionStatus as ProjectionSessionStatus, TimelineRow, TurnDisclosure,
};
use crate::settings::model::SettingsModel;
use crate::shell::routes::session::session_href;
use crate::shell::tabs::tabs::{NewDraftInput, TabsController};
use crate::shell::titlebar::session_events::{
    SessionTabsRemovedDetail, notify_session_tabs_removed,
};
use crate::ui::context::dialog::DialogStack;
use crate::ui::context::i18n::{UiI18nParamValue, UiI18nParams};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type SessionSourceAccessor = Arc<dyn Fn() -> TimelineSessionSource + Send + Sync>;
pub type DirectoryAccessor = Arc<dyn Fn() -> String + Send + Sync>;
pub type NavigateCallback = Arc<dyn Fn(&str) + Send + Sync>;
pub type ToastHandler = Arc<dyn Fn(TimelineToast) + Send + Sync>;
pub type TabsRemovedHandler = Arc<dyn Fn(&'static str, SessionTabsRemovedDetail) + Send + Sync>;

/// Error payload passed to `errorMessage` (matching Effect `decodeErrorData` + `Error` fallback).
#[derive(Clone, Debug, PartialEq)]
pub enum TimelineError {
    /// Structured error object possibly shaped as `{ data: { message: string } }`.
    Structured(Value),
    /// Standard error message (`cause instanceof Error`).
    Message(String),
    /// Unknown non-Error value without a structured `data.message`.
    Unknown,
}

/// Decodes `{ data: { message: string } }` matching `decodeErrorData` in `controller.tsx`.
pub fn decode_error_data(value: &Value) -> Option<String> {
    value
        .get("data")?
        .get("message")?
        .as_str()
        .map(str::to_owned)
}

/// Toast notification emitted by timeline controller actions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TimelineToast {
    pub variant: Option<String>,
    pub icon: Option<String>,
    pub title: String,
    pub description: String,
}

/// Headless descriptor for the delete-session confirmation modal (`DeleteDialog` in `controller.tsx`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeleteDialogState {
    pub dialog_id: Option<String>,
    pub session_id: String,
    pub session_name: String,
    pub title: String,
    pub description: String,
    pub cancel_label: String,
    pub confirm_label: String,
}

/// Shared turn disclosure map keyed by globally unique prompt ID so choices survive session switches.
#[derive(Clone, Default)]
pub struct TurnDisclosureStore {
    inner: Arc<Mutex<HashMap<String, bool>>>,
}

impl TurnDisclosureStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open(&self, id: &str) -> Option<bool> {
        self.inner.lock().unwrap().get(id).copied()
    }

    pub fn set(&self, id: impl Into<String>, open: bool) {
        self.inner.lock().unwrap().insert(id.into(), open);
    }

    pub fn clear(&self) {
        self.inner.lock().unwrap().clear();
    }
}

/// Extracts the latest `task` or `subagent` tool call description targeting `session_id`.
pub fn task_description(message: &SessionMessageInfo, session_id: &str) -> Option<String> {
    let SessionMessageInfo::Assistant(assistant) = message else {
        return None;
    };

    let tool = assistant.content.iter().rev().find_map(|item| {
        let AssistantContent::Tool(tool) = item else {
            return None;
        };
        if tool.name != "task" && tool.name != "subagent" {
            return None;
        }
        let metadata = match &tool.state {
            ToolState::Running(r) => Some(&r.metadata),
            ToolState::Completed(c) => c.metadata.as_ref(),
            ToolState::Streaming(_) | ToolState::Error(_) => None,
        }?;
        let matches = metadata
            .get("sessionId")
            .and_then(Value::as_str)
            .is_some_and(|v| v == session_id)
            || metadata
                .get("sessionID")
                .and_then(Value::as_str)
                .is_some_and(|v| v == session_id);
        if matches { Some(tool) } else { None }
    })?;

    let input = match &tool.state {
        ToolState::Streaming(_) => return None,
        ToolState::Running(r) => &r.input,
        ToolState::Completed(c) => &c.input,
        ToolState::Error(e) => &e.input,
    };

    input
        .get("description")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

/// Converts [`SessionModelStatus`] into the projection's [`ProjectionSessionStatus`].
pub fn to_projection_status(status: SessionModelStatus) -> ProjectionSessionStatus {
    match status {
        SessionModelStatus::Idle => ProjectionSessionStatus::Idle,
        SessionModelStatus::Busy => ProjectionSessionStatus::Busy,
    }
}

/// Minimal session slice consumed by [`create_timeline_controller`] (`TimelineSessionSource`).
#[derive(Clone, Debug)]
pub struct TimelineSessionSource {
    pub params: SessionRouteParams,
    pub session_id: Option<String>,
    pub session_key: SessionStateKey,
    pub info: Option<SessionInfo>,
    pub parent: Option<SessionInfo>,
    pub parent_id: Option<String>,
    pub status: ProjectionSessionStatus,
    pub messages: Vec<SessionMessageInfo>,
}

impl From<&SessionModel> for TimelineSessionSource {
    fn from(model: &SessionModel) -> Self {
        Self {
            params: model.identity.params.clone(),
            session_id: model.identity.session_id.clone(),
            session_key: model.identity.session_key.clone(),
            info: model.data.info.clone(),
            parent: model.data.parent.clone(),
            parent_id: model.data.parent_id.clone(),
            status: to_projection_status(model.data.status),
            messages: model.history.messages.clone(),
        }
    }
}

/// Server data store surface required by [`TimelineController`].
pub trait TimelineControllerData: Send + Sync {
    fn handoff_message(&self, session_id: Option<&str>) -> Option<SessionMessageUser>;
    fn pending_list(&self, session_id: &str) -> Vec<SessionInboxInfo>;
    fn message_list(&self, session_id: &str) -> Vec<SessionMessageInfo>;
    fn session_get(&self, session_id: &str) -> Option<SessionInfo>;
    fn session_list(&self) -> Vec<SessionInfo>;
    fn session_remember(&self, session: SessionInfo);
    fn session_remove(&self, session_id: &str) -> BoxFuture<Result<(), TimelineError>>;
    fn session_sync(&self, session_id: &str) -> BoxFuture<Result<(), TimelineError>>;
    fn message_sync(&self, session_id: &str) -> BoxFuture<Result<(), TimelineError>>;
}

/// Server SDK mutation surface required by [`TimelineController`].
pub trait TimelineControllerApi: Send + Sync {
    fn update_session_title(
        &self,
        session_id: &str,
        title: &str,
    ) -> BoxFuture<Result<(), TimelineError>>;
}

/// Inputs for [`create_timeline_controller`].
pub struct TimelineControllerInput {
    pub session: SessionSourceAccessor,
    pub data: Arc<dyn TimelineControllerData>,
    pub api: Arc<dyn TimelineControllerApi>,
    pub settings: SettingsModel,
    pub tabs: Arc<Mutex<TabsController>>,
    pub dialog: Arc<Mutex<DialogStack>>,
    pub language: LanguageContext,
    pub server_key: ServerKey,
    pub directory: DirectoryAccessor,
    pub navigate: NavigateCallback,
    pub on_toast: ToastHandler,
    pub on_tabs_removed: TabsRemovedHandler,
    pub turns: Option<TurnDisclosureStore>,
}

/// Headless timeline controller mirroring `createTimelineController` (`TimelineController`).
#[derive(Clone)]
pub struct TimelineController {
    session: SessionSourceAccessor,
    data: Arc<dyn TimelineControllerData>,
    api: Arc<dyn TimelineControllerApi>,
    settings: SettingsModel,
    tabs: Arc<Mutex<TabsController>>,
    dialog: Arc<Mutex<DialogStack>>,
    language: LanguageContext,
    server_key: ServerKey,
    directory: DirectoryAccessor,
    navigate: NavigateCallback,
    on_toast: ToastHandler,
    on_tabs_removed: TabsRemovedHandler,
    turns: TurnDisclosureStore,
    pending_rename: Arc<Mutex<bool>>,
    previous_rows: Arc<Mutex<Option<Vec<TimelineRow>>>>,
}

impl TimelineController {
    pub fn new(input: TimelineControllerInput) -> Self {
        Self {
            session: input.session,
            data: input.data,
            api: input.api,
            settings: input.settings,
            tabs: input.tabs,
            dialog: input.dialog,
            language: input.language,
            server_key: input.server_key,
            directory: input.directory,
            navigate: input.navigate,
            on_toast: input.on_toast,
            on_tabs_removed: input.on_tabs_removed,
            turns: input.turns.unwrap_or_default(),
            pending_rename: Arc::new(Mutex::new(false)),
            previous_rows: Arc::new(Mutex::new(None)),
        }
    }

    pub fn session_key(&self) -> SessionStateKey {
        (self.session)().session_key
    }

    pub fn session_id(&self) -> Option<String> {
        (self.session)().session_id
    }

    pub fn status(&self) -> ProjectionSessionStatus {
        (self.session)().status
    }

    pub fn parent_id(&self) -> Option<String> {
        (self.session)().parent_id
    }

    pub fn show_header(&self) -> bool {
        self.session_id().as_deref().is_some_and(|id| !id.is_empty())
    }

    pub fn handed_off_messages(&self) -> Vec<SessionMessageInfo> {
        let src = (self.session)();
        let handoff = self.data.handoff_message(src.session_id.as_deref());
        apply_timeline_message_handoff(&src.messages, handoff.as_ref())
    }

    pub fn projected_messages(&self) -> Vec<SessionMessageInfo> {
        let src = (self.session)();
        let handed_off = {
            let handoff = self.data.handoff_message(src.session_id.as_deref());
            apply_timeline_message_handoff(&src.messages, handoff.as_ref())
        };
        let pending = src
            .session_id
            .as_deref()
            .filter(|id| !id.is_empty())
            .map(|id| self.data.pending_list(id))
            .unwrap_or_default();
        let revert_id = src
            .info
            .as_ref()
            .and_then(|info| info.revert.as_ref())
            .map(|rev| rev.message_id.as_str());
        visible_timeline_messages(&handed_off, &pending, revert_id)
    }

    pub fn pending_input_ids(&self) -> HashSet<String> {
        let Some(id) = self.session_id().filter(|id| !id.is_empty()) else {
            return HashSet::new();
        };
        self.data
            .pending_list(&id)
            .into_iter()
            .filter_map(|item| match item {
                SessionInboxInfo::User(u) if u.delivery == Delivery::Steer => {
                    Some(u.id.as_str().to_owned())
                }
                SessionInboxInfo::Synthetic(s) => Some(s.id.as_str().to_owned()),
                _ => None,
            })
            .collect()
    }

    pub fn queued_compaction_ids(&self) -> Vec<String> {
        let Some(id) = self.session_id().filter(|id| !id.is_empty()) else {
            return Vec::new();
        };
        self.data
            .pending_list(&id)
            .into_iter()
            .filter_map(|item| match item {
                SessionInboxInfo::Compaction(c) => Some(c.id.as_str().to_owned()),
                _ => None,
            })
            .collect()
    }

    pub fn title_value(&self) -> Option<String> {
        (self.session)().info.and_then(|info| info.title)
    }

    pub fn title_label(&self) -> String {
        let title = self.title_value();
        session_title(title.as_deref())
            .map(str::to_owned)
            .unwrap_or_else(|| self.language.t("session.tab.session", None))
    }

    pub fn parent_messages(&self) -> Vec<SessionMessageInfo> {
        match self.parent_id().as_deref().filter(|id| !id.is_empty()) {
            Some(id) => self.data.message_list(id),
            None => Vec::new(),
        }
    }

    pub fn parent_title(&self) -> String {
        let title = (self.session)().parent.and_then(|parent| parent.title);
        session_title(title.as_deref())
            .map(str::to_owned)
            .unwrap_or_else(|| self.language.t("session.tab.session", None))
    }

    pub fn child_task_description(&self) -> Option<String> {
        let id = self.session_id().filter(|s| !s.is_empty())?;
        self.parent_messages()
            .iter()
            .rev()
            .find_map(|message| task_description(message, &id))
    }

    pub fn child_title(&self) -> String {
        let src = (self.session)();
        let label = self.title_label();
        let fallback = self.language.t("session.tab.session", None);
        let desc = self.child_task_description();
        timeline_child_title(TimelineChildTitleInput {
            parent_id: src.parent_id.as_deref(),
            task_description: desc.as_deref(),
            title: Some(&label),
            fallback: &fallback,
        })
    }

    pub fn timeline_detail(&self) -> TimelineDetail {
        self.settings.general().timeline_detail()
    }

    pub fn reasoning_mode(&self) -> ReasoningMode {
        let detail = self.timeline_detail();
        if detail.thinking.placement == TimelinePlacement::Hidden {
            ReasoningMode::Hidden
        } else if detail.thinking.details == TimelineExpansion::Expanded {
            ReasoningMode::Full
        } else {
            ReasoningMode::Compact
        }
    }

    pub fn shell_tool_parts_expanded(&self) -> bool {
        self.timeline_detail().shell.details == TimelineExpansion::Expanded
    }

    pub fn edit_tool_parts_expanded(&self) -> bool {
        self.timeline_detail().edit.details == TimelineExpansion::Expanded
    }

    pub fn turn_open(&self, id: &str) -> Option<bool> {
        self.turns.open(id)
    }

    pub fn set_turn_open(&self, id: &str, open: bool) {
        self.turns.set(id, open);
    }

    pub fn turns_store(&self) -> &TurnDisclosureStore {
        &self.turns
    }

    /// Computes the reactive timeline projection with incremental row reuse and turn disclosure.
    pub fn projection(&self) -> ReactiveTimelineProjection {
        let messages = self.projected_messages();
        let status = self.status();
        let detail = self.timeline_detail();
        let reasoning_mode = self.reasoning_mode();
        let shell_open = self.shell_tool_parts_expanded();
        let edit_open = self.edit_tool_parts_expanded();
        let pending_ids = self.pending_input_ids();
        let queued_compactions = self.queued_compaction_ids();
        let turns = self.turns.clone();
        let turn_open_fn = move |id: &str| turns.open(id);

        let mut prev_guard = self.previous_rows.lock().unwrap();
        let projected = create_timeline_projection(&ReactiveTimelineProjectionInput {
            session_messages: &messages,
            status,
            reasoning_mode,
            shell_tool_default_open: shell_open,
            edit_tool_default_open: edit_open,
            timeline_detail: Some(detail),
            pending_input_ids: Some(&pending_ids),
            queued_compaction_ids: &queued_compactions,
            previous_rows: prev_guard.as_deref(),
            turns: Some(TurnDisclosure {
                open: &turn_open_fn,
            }),
        });
        *prev_guard = Some(projected.rows.clone());
        projected
    }

    pub fn pending_rename(&self) -> bool {
        *self.pending_rename.lock().unwrap()
    }

    pub fn error_message(&self, cause: &TimelineError) -> String {
        match cause {
            TimelineError::Structured(value) => decode_error_data(value)
                .unwrap_or_else(|| self.language.t("common.requestFailed", None)),
            TimelineError::Message(message) => message.clone(),
            TimelineError::Unknown => self.language.t("common.requestFailed", None),
        }
    }

    pub fn href(&self, id: &str) -> String {
        session_href(&self.server_key, id)
    }

    /// Renames the active session, trimming whitespace and skipping redundant updates.
    pub async fn rename(&self, title: &str) -> bool {
        let Some(id) = self.session_id().filter(|s| !s.is_empty()) else {
            return false;
        };
        if self.pending_rename() {
            return false;
        }
        let next = title.trim();
        if next.is_empty() || next == self.title_label() {
            return true;
        }

        *self.pending_rename.lock().unwrap() = true;
        let result = self.api.update_session_title(&id, next).await;
        *self.pending_rename.lock().unwrap() = false;

        if let Err(error) = result {
            (self.on_toast)(TimelineToast {
                variant: None,
                icon: None,
                title: self.language.t("common.requestFailed", None),
                description: self.error_message(&error),
            });
            return false;
        }

        if let Some(mut current) = self.data.session_get(&id) {
            current.title = Some(next.to_owned());
            self.data.session_remember(current);
        }
        true
    }

    fn navigate_after_removal(&self, id: &str, parent: Option<&str>, next: Option<&str>) {
        if (self.session)().params.id.as_deref() != Some(id) {
            return;
        }
        if let Some(parent_id) = parent.filter(|s| !s.is_empty()) {
            (self.navigate)(&self.href(parent_id));
            return;
        }
        if let Some(next_id) = next.filter(|s| !s.is_empty()) {
            (self.navigate)(&self.href(next_id));
            return;
        }
        self.tabs.lock().unwrap().new_draft(NewDraftInput {
            server: self.server_key.clone(),
            directory: (self.directory)(),
            ..Default::default()
        });
    }

    /// Exports a session transcript through `fetch_session_export` + `save_session_export`.
    pub async fn export_session<A, P>(&self, id: &str, export_api: &A, platform: &P)
    where
        A: SessionExportApi,
        A::Error: std::fmt::Display,
        P: Platform,
    {
        match fetch_session_export(id, export_api).await {
            Ok(data) => {
                let filename = session_export_filename(SessionFilenameInput {
                    id: data.info.id.as_str(),
                    title: data.info.title.as_deref(),
                    slug: None,
                });
                if !save_session_export(&filename, &data, platform).await {
                    return;
                }
                let mut params = UiI18nParams::new();
                params.insert(
                    "filename".to_owned(),
                    UiI18nParamValue::String(filename),
                );
                (self.on_toast)(TimelineToast {
                    variant: Some("success".to_owned()),
                    icon: Some("circle-check".to_owned()),
                    title: self.language.t("toast.session.export.success.title", None),
                    description: self
                        .language
                        .t("toast.session.export.success.description", Some(&params)),
                });
            }
            Err(error) => {
                let message = error.to_string();
                let description = if message.is_empty() {
                    self.language
                        .t("toast.session.export.failed.description", None)
                } else {
                    message
                };
                (self.on_toast)(TimelineToast {
                    variant: Some("error".to_owned()),
                    icon: None,
                    title: self.language.t("toast.session.export.failed.title", None),
                    description,
                });
            }
        }
    }

    /// Deletes session `id` (and notifies open tabs for its entire descendant tree).
    pub async fn remove(&self, id: &str) -> bool {
        let Some(session) = self.data.session_get(id) else {
            return false;
        };
        let all = self.data.session_list();
        let sessions: Vec<&SessionInfo> = all
            .iter()
            .filter(|item| item.parent_id.is_none() && item.time.archived.is_none())
            .collect();
        let index = sessions.iter().position(|item| item.id.as_str() == id);
        let next = index
            .and_then(|idx| {
                sessions
                    .get(idx + 1)
                    .or_else(|| idx.checked_sub(1).and_then(|prev| sessions.get(prev)))
            })
            .map(|item| item.id.as_str().to_owned());
        let removed = session_tree_ids(&all, Some(id));

        if let Err(error) = self.data.session_remove(id).await {
            (self.on_toast)(TimelineToast {
                variant: None,
                icon: None,
                title: self.language.t("session.delete.failed.title", None),
                description: self.error_message(&error),
            });
            return false;
        }

        self.navigate_after_removal(
            id,
            session.parent_id.as_ref().map(|p| p.as_str()),
            next.as_deref(),
        );
        notify_session_tabs_removed(
            SessionTabsRemovedDetail {
                server: self.server_key.clone(),
                directory: (self.directory)(),
                session_ids: removed,
            },
            |event, detail| (self.on_tabs_removed)(event, detail),
        );
        true
    }

    /// Opens the headless delete confirmation dialog in [`DialogStack`] and returns its copy model.
    pub fn show_delete(&self, id: &str) -> DeleteDialogState {
        let raw_title = self.data.session_get(id).and_then(|s| s.title);
        let session_name = session_title(raw_title.as_deref())
            .map(str::to_owned)
            .unwrap_or_else(|| self.language.t("session.tab.session", None));
        let mut params = UiI18nParams::new();
        params.insert(
            "name".to_owned(),
            UiI18nParamValue::String(session_name.clone()),
        );
        let dialog_id = self
            .dialog
            .lock()
            .unwrap()
            .show(Some(format!("delete-session:{id}")), None, None, None);

        DeleteDialogState {
            dialog_id,
            session_id: id.to_owned(),
            session_name,
            title: self.language.t("session.delete.title", None),
            description: self.language.t("session.delete.confirm", Some(&params)),
            cancel_label: self.language.t("common.cancel", None),
            confirm_label: self.language.t("session.delete.button", None),
        }
    }

    /// Confirms deletion from the delete dialog, awaiting [`Self::remove`] and closing the dialog.
    pub async fn confirm_delete(&self, id: &str, now_ms: u64) -> bool {
        let removed = self.remove(id).await;
        let _ = self.dialog.lock().unwrap().close(None, now_ms);
        removed
    }

    pub fn navigate_parent(&self) {
        if let Some(id) = self.parent_id().filter(|s| !s.is_empty()) {
            (self.navigate)(&self.href(&id));
        }
    }

    /// Mirrors `createEffect` syncing parent session and messages when a child session
    /// does not yet have its parent task description loaded.
    pub async fn sync_parent_if_needed(&self) -> bool {
        let Some(id) = self.parent_id().filter(|s| !s.is_empty()) else {
            return false;
        };
        if self.child_task_description().is_some() || !self.data.message_list(&id).is_empty() {
            return false;
        }
        let _ = tokio::join!(self.data.session_sync(&id), self.data.message_sync(&id));
        true
    }
}

pub fn create_timeline_controller(input: TimelineControllerInput) -> TimelineController {
    TimelineController::new(input)
}

#[cfg(test)]
#[allow(clippy::arc_with_non_send_sync)]
mod tests {
    use super::*;
    use crate::runtime::platform::platform::SaveFileOptions;
    use crate::runtime::server::api::ServerRequestOptions;
    use crate::runtime::server::scope::{ServerScope, SessionRouteKey};
    use crate::schema::agent;
    use crate::schema::location;
    use crate::schema::model;
    use crate::schema::money::USD;
    use crate::schema::project;
    use crate::schema::provider;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session::{self, Time as SessionTime};
    use crate::schema::session_id::SessionID;
    use crate::schema::session_inbox::{
        Compaction as InboxCompaction, CompactionPayload, EnqueuedTime, User as InboxUser,
        UserPayload,
    };
    use crate::schema::session_message::{
        self, Assistant, AssistantTime, AssistantTool, AssistantToolTime, CreatedTime,
        ToolStateCompleted, ToolStateRunning,
    };
    use crate::schema::token_usage;
    use crate::schema::tool;
    use crate::session::commands::export::{MessageListCursor, MessageListInput, MessageListPage};
    use crate::settings::model::SettingsProviderProps;
    use serde_json::{Map, json};

    fn sid(s: &str) -> SessionID {
        serde_json::from_value(Value::String(s.to_owned())).unwrap()
    }

    fn make_session(
        id: &str,
        parent: Option<&str>,
        title: Option<&str>,
        archived: Option<i64>,
    ) -> SessionInfo {
        session::Info {
            id: sid(id),
            parent_id: parent.map(sid),
            fork: None,
            project_id: project::ID::new("prj_1"),
            agent: None,
            model: None,
            cost: USD::ZERO,
            tokens: token_usage::Info::default(),
            outcome: None,
            time: SessionTime {
                created: DateTimeUtcFromMillis(1),
                updated: DateTimeUtcFromMillis(1),
                idle: None,
                viewed: None,
                archived: archived.map(DateTimeUtcFromMillis),
            },
            title: title.map(str::to_owned),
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

    fn make_user(id: &str, text: &str) -> SessionMessageUser {
        SessionMessageUser {
            id: session_message::ID::make(id),
            metadata: None,
            time: CreatedTime {
                created: DateTimeUtcFromMillis(1),
            },
            text: text.to_owned(),
            files: None,
            agents: None,
            skills: None,
        }
    }

    fn make_task_assistant(
        id: &str,
        tool_name: &str,
        child_session_id: &str,
        description: &str,
        running: bool,
    ) -> SessionMessageInfo {
        let mut input = Map::new();
        input.insert("description".to_owned(), json!(description));
        let mut metadata = Map::new();
        metadata.insert("sessionID".to_owned(), json!(child_session_id));

        let state = if running {
            ToolState::Running(ToolStateRunning { input, metadata })
        } else {
            ToolState::Completed(ToolStateCompleted {
                input,
                content: vec![tool::Content::Text(tool::TextContent {
                    text: "done".to_owned(),
                })],
                metadata: Some(metadata),
            })
        };

        SessionMessageInfo::Assistant(Box::new(Assistant {
            id: session_message::ID::make(id),
            metadata: None,
            agent: agent::ID::make("build"),
            model: model::Ref {
                id: model::ID::make("claude"),
                provider_id: provider::ID::make("anthropic"),
                connection: None,
                variant: None,
            },
            content: vec![AssistantContent::Tool(Box::new(AssistantTool {
                id: "call_1".to_owned(),
                name: tool_name.to_owned(),
                executed: None,
                provider_state: None,
                provider_result_state: None,
                state,
                time: AssistantToolTime {
                    created: DateTimeUtcFromMillis(1),
                    ran: None,
                    completed: None,
                },
            }))],
            snapshot: None,
            finish: None,
            raw_finish: None,
            provider_state: None,
            cost: None,
            cost_assessment: None,
            tokens: None,
            error: None,
            retry: None,
            time: AssistantTime {
                created: DateTimeUtcFromMillis(2),
                first: None,
                streamed: None,
                completed: None,
            },
        }))
    }

    #[derive(Default)]
    struct StubData {
        sessions: Mutex<HashMap<String, SessionInfo>>,
        messages: Mutex<HashMap<String, Vec<SessionMessageInfo>>>,
        pending: Mutex<HashMap<String, Vec<SessionInboxInfo>>>,
        handoff: Mutex<HashMap<String, SessionMessageUser>>,
        synced: Mutex<Vec<String>>,
        fail_remove: Mutex<Option<TimelineError>>,
    }

    impl TimelineControllerData for StubData {
        fn handoff_message(&self, session_id: Option<&str>) -> Option<SessionMessageUser> {
            let id = session_id?;
            self.handoff.lock().unwrap().get(id).cloned()
        }
        fn pending_list(&self, session_id: &str) -> Vec<SessionInboxInfo> {
            self.pending
                .lock()
                .unwrap()
                .get(session_id)
                .cloned()
                .unwrap_or_default()
        }
        fn message_list(&self, session_id: &str) -> Vec<SessionMessageInfo> {
            self.messages
                .lock()
                .unwrap()
                .get(session_id)
                .cloned()
                .unwrap_or_default()
        }
        fn session_get(&self, session_id: &str) -> Option<SessionInfo> {
            self.sessions.lock().unwrap().get(session_id).cloned()
        }
        fn session_list(&self) -> Vec<SessionInfo> {
            let mut list: Vec<SessionInfo> =
                self.sessions.lock().unwrap().values().cloned().collect();
            list.sort_by(|a, b| a.id.cmp(&b.id));
            list
        }
        fn session_remember(&self, session: SessionInfo) {
            self.sessions
                .lock()
                .unwrap()
                .insert(session.id.as_str().to_owned(), session);
        }
        fn session_remove(&self, session_id: &str) -> BoxFuture<Result<(), TimelineError>> {
            if let Some(err) = self.fail_remove.lock().unwrap().clone() {
                return Box::pin(async move { Err(err) });
            }
            self.sessions.lock().unwrap().remove(session_id);
            Box::pin(async { Ok(()) })
        }
        fn session_sync(&self, session_id: &str) -> BoxFuture<Result<(), TimelineError>> {
            self.synced
                .lock()
                .unwrap()
                .push(format!("session:{session_id}"));
            Box::pin(async { Ok(()) })
        }
        fn message_sync(&self, session_id: &str) -> BoxFuture<Result<(), TimelineError>> {
            self.synced
                .lock()
                .unwrap()
                .push(format!("message:{session_id}"));
            Box::pin(async { Ok(()) })
        }
    }

    #[derive(Default)]
    struct StubApi {
        updates: Mutex<Vec<(String, String)>>,
        fail_update: Mutex<Option<TimelineError>>,
    }

    impl TimelineControllerApi for StubApi {
        fn update_session_title(
            &self,
            session_id: &str,
            title: &str,
        ) -> BoxFuture<Result<(), TimelineError>> {
            self.updates
                .lock()
                .unwrap()
                .push((session_id.to_owned(), title.to_owned()));
            let err = self.fail_update.lock().unwrap().clone();
            Box::pin(async move {
                match err {
                    Some(e) => Err(e),
                    None => Ok(()),
                }
            })
        }
    }

    fn make_source(
        id: Option<&str>,
        info: Option<SessionInfo>,
        parent: Option<SessionInfo>,
        messages: Vec<SessionMessageInfo>,
    ) -> TimelineSessionSource {
        let scope = ServerScope::local();
        let route = SessionRouteKey::from_route(Some("L3JlcG8"), id).unwrap();
        let key = SessionStateKey::from(&scope, &route).unwrap();
        let parent_id = parent.as_ref().map(|p| p.id.as_str().to_owned());
        TimelineSessionSource {
            params: SessionRouteParams {
                id: id.map(str::to_owned),
            },
            session_id: id.map(str::to_owned),
            session_key: key,
            info,
            parent,
            parent_id,
            status: ProjectionSessionStatus::Idle,
            messages,
        }
    }

    #[test]
    fn extracts_task_description_and_derives_titles_pending_ids_and_reasoning_mode() {
        let parent_info = make_session("ses_parent", None, Some("Parent work"), None);
        let child_info = make_session(
            "ses_child",
            Some("ses_parent"),
            Some("Fallback title (@explore subagent)"),
            None,
        );

        let data = Arc::new(StubData::default());
        data.sessions
            .lock()
            .unwrap()
            .insert("ses_parent".to_owned(), parent_info.clone());
        data.sessions
            .lock()
            .unwrap()
            .insert("ses_child".to_owned(), child_info.clone());
        data.messages.lock().unwrap().insert(
            "ses_parent".to_owned(),
            vec![
                make_task_assistant("msg_a1", "task", "ses_child", "Earlier task", false),
                make_task_assistant("msg_a2", "subagent", "ses_child", "Inspect timeline", true),
            ],
        );
        data.pending.lock().unwrap().insert(
            "ses_child".to_owned(),
            vec![
                SessionInboxInfo::User(InboxUser {
                    id: session_message::ID::make("msg_steer"),
                    session_id: sid("ses_child"),
                    time: EnqueuedTime {
                        created: DateTimeUtcFromMillis(3),
                    },
                    payload: UserPayload {
                        text: "steer".to_owned(),
                        files: None,
                        agents: None,
                        skills: None,
                        metadata: None,
                    },
                    delivery: Delivery::Steer,
                }),
                SessionInboxInfo::Compaction(InboxCompaction {
                    id: session_message::ID::make("msg_compact"),
                    session_id: sid("ses_child"),
                    time: EnqueuedTime {
                        created: DateTimeUtcFromMillis(4),
                    },
                    payload: CompactionPayload::default(),
                    delivery: Delivery::Queue,
                }),
            ],
        );

        let source = Arc::new(Mutex::new(make_source(
            Some("ses_child"),
            Some(child_info),
            Some(parent_info),
            vec![SessionMessageInfo::User(make_user("msg_u1", "hi"))],
        )));
        let settings = SettingsModel::new(SettingsProviderProps::default());
        let controller = create_timeline_controller(TimelineControllerInput {
            session: {
                let source = Arc::clone(&source);
                Arc::new(move || source.lock().unwrap().clone())
            },
            data: Arc::clone(&data) as Arc<dyn TimelineControllerData>,
            api: Arc::new(StubApi::default()),
            settings: settings.clone(),
            tabs: Arc::new(Mutex::new(TabsController::new())),
            dialog: Arc::new(Mutex::new(DialogStack::new())),
            language: LanguageContext::default(),
            server_key: ServerKey::make("local"),
            directory: Arc::new(|| "/repo".to_owned()),
            navigate: Arc::new(|_| {}),
            on_toast: Arc::new(|_| {}),
            on_tabs_removed: Arc::new(|_, _| {}),
            turns: None,
        });

        assert!(controller.show_header());
        assert_eq!(controller.parent_title(), "Parent work");
        assert_eq!(
            controller.child_task_description().as_deref(),
            Some("Inspect timeline")
        );
        assert_eq!(controller.child_title(), "Inspect timeline");
        assert!(controller.pending_input_ids().contains("msg_steer"));
        assert_eq!(
            controller.queued_compaction_ids(),
            vec!["msg_compact".to_owned()]
        );

        // Reasoning mode reflects timelineDetail.thinking placement and details.
        let mut detail = settings.general().timeline_detail();
        detail.thinking.placement = TimelinePlacement::Hidden;
        settings.general().set_timeline_detail(detail);
        assert_eq!(controller.reasoning_mode(), ReasoningMode::Hidden);

        detail.thinking.placement = TimelinePlacement::Separate;
        detail.thinking.details = TimelineExpansion::Expanded;
        settings.general().set_timeline_detail(detail);
        assert_eq!(controller.reasoning_mode(), ReasoningMode::Full);

        detail.thinking.details = TimelineExpansion::Collapsed;
        settings.general().set_timeline_detail(detail);
        assert_eq!(controller.reasoning_mode(), ReasoningMode::Compact);

        // Turn disclosure choices persist in turns store and feed projection.
        assert_eq!(controller.turn_open("msg_u1"), None);
        controller.set_turn_open("msg_u1", true);
        assert_eq!(controller.turn_open("msg_u1"), Some(true));
        let proj = controller.projection();
        assert!(!proj.rows.is_empty());
    }

    #[tokio::test]
    async fn renames_syncs_parent_removes_tree_and_handles_delete_dialog() {
        let s1 = make_session("ses_1", None, Some("First"), None);
        let s2 = make_session("ses_2", None, Some("Second"), None);
        let child = make_session("ses_child", Some("ses_1"), Some("Sub"), None);

        let data = Arc::new(StubData::default());
        data.sessions
            .lock()
            .unwrap()
            .insert("ses_1".to_owned(), s1.clone());
        data.sessions
            .lock()
            .unwrap()
            .insert("ses_2".to_owned(), s2.clone());
        data.sessions
            .lock()
            .unwrap()
            .insert("ses_child".to_owned(), child.clone());

        let api = Arc::new(StubApi::default());
        let source = Arc::new(Mutex::new(make_source(
            Some("ses_1"),
            Some(s1),
            None,
            Vec::new(),
        )));
        let navigated = Arc::new(Mutex::new(Vec::<String>::new()));
        let navigated_cb = Arc::clone(&navigated);
        let toasts = Arc::new(Mutex::new(Vec::<TimelineToast>::new()));
        let toasts_cb = Arc::clone(&toasts);
        let removed_events = Arc::new(Mutex::new(Vec::<SessionTabsRemovedDetail>::new()));
        let removed_cb = Arc::clone(&removed_events);
        let dialog = Arc::new(Mutex::new(DialogStack::new()));
        let server_key = ServerKey::make("local");

        let controller = create_timeline_controller(TimelineControllerInput {
            session: {
                let source = Arc::clone(&source);
                Arc::new(move || source.lock().unwrap().clone())
            },
            data: Arc::clone(&data) as Arc<dyn TimelineControllerData>,
            api: Arc::clone(&api) as Arc<dyn TimelineControllerApi>,
            settings: SettingsModel::new(SettingsProviderProps::default()),
            tabs: Arc::new(Mutex::new(TabsController::new())),
            dialog: Arc::clone(&dialog),
            language: LanguageContext::default(),
            server_key: server_key.clone(),
            directory: Arc::new(|| "/repo".to_owned()),
            navigate: Arc::new(move |url| navigated_cb.lock().unwrap().push(url.to_owned())),
            on_toast: Arc::new(move |toast| toasts_cb.lock().unwrap().push(toast)),
            on_tabs_removed: Arc::new(move |_, detail| {
                removed_cb.lock().unwrap().push(detail);
            }),
            turns: None,
        });

        // No-op rename on whitespace or unchanged title returns true without API call.
        assert!(controller.rename("   ").await);
        assert!(controller.rename("First").await);
        assert!(api.updates.lock().unwrap().is_empty());

        // Structured error decodes `{ data: { message } }` and emits toast.
        *api.fail_update.lock().unwrap() = Some(TimelineError::Structured(
            json!({ "data": { "message": "title rejected" } }),
        ));
        assert!(!controller.rename("Renamed").await);
        assert_eq!(toasts.lock().unwrap().last().unwrap().description, "title rejected");

        // Successful rename updates server and remembers new title in data store.
        *api.fail_update.lock().unwrap() = None;
        assert!(controller.rename("  Renamed  ").await);
        assert_eq!(
            data.session_get("ses_1").and_then(|s| s.title).as_deref(),
            Some("Renamed")
        );

        // Delete dialog opens in DialogStack, confirm_delete removes ses_1 + ses_child,
        // navigates to sibling ses_2, emits tabs-removed event, and closes dialog.
        let dlg = controller.show_delete("ses_1");
        assert_eq!(dlg.session_name, "Renamed");
        assert_eq!(dialog.lock().unwrap().len(), 1);

        assert!(controller.confirm_delete("ses_1", 100).await);
        assert_eq!(
            *navigated.lock().unwrap(),
            vec![session_href(&server_key, "ses_2")]
        );
        {
            let events = removed_events.lock().unwrap();
            assert_eq!(events.len(), 1);
            assert_eq!(
                events[0].session_ids,
                vec!["ses_1".to_owned(), "ses_child".to_owned()]
            );
        }
        assert!(dialog.lock().unwrap().active().is_some_and(|d| d.is_closing()));

        // Parent sync triggers when viewing a child whose parent has no loaded messages.
        *source.lock().unwrap() = make_source(
            Some("ses_child"),
            Some(child),
            Some(make_session("ses_parent_unloaded", None, None, None)),
            Vec::new(),
        );
        assert!(controller.sync_parent_if_needed().await);
        assert_eq!(
            *data.synced.lock().unwrap(),
            vec![
                "session:ses_parent_unloaded".to_owned(),
                "message:ses_parent_unloaded".to_owned()
            ]
        );
    }

    struct StubExportApi {
        info: SessionInfo,
        fail: bool,
    }

    impl SessionExportApi for StubExportApi {
        type Error = String;

        async fn get_session(&self, _session_id: &str) -> Result<SessionInfo, String> {
            if self.fail {
                Err("network down".to_owned())
            } else {
                Ok(self.info.clone())
            }
        }

        async fn list_messages(
            &self,
            _input: MessageListInput,
            _options: ServerRequestOptions,
        ) -> Result<MessageListPage, String> {
            Ok(MessageListPage {
                data: Vec::new(),
                cursor: MessageListCursor { next: None },
            })
        }
    }

    struct StubPlatform {
        saved: bool,
    }

    impl Platform for StubPlatform {
        fn save_file(
            &self,
            _options: SaveFileOptions,
            _content: String,
        ) -> Option<impl Future<Output = bool>> {
            let saved = self.saved;
            Some(async move { saved })
        }
    }

    #[tokio::test]
    async fn exports_session_and_emits_success_or_error_toasts() {
        let info = make_session("ses_exp", None, Some("Export Me"), None);
        let source = make_source(Some("ses_exp"), Some(info.clone()), None, Vec::new());
        let toasts = Arc::new(Mutex::new(Vec::<TimelineToast>::new()));
        let toasts_cb = Arc::clone(&toasts);

        let controller = create_timeline_controller(TimelineControllerInput {
            session: Arc::new(move || source.clone()),
            data: Arc::new(StubData::default()),
            api: Arc::new(StubApi::default()),
            settings: SettingsModel::new(SettingsProviderProps::default()),
            tabs: Arc::new(Mutex::new(TabsController::new())),
            dialog: Arc::new(Mutex::new(DialogStack::new())),
            language: LanguageContext::default(),
            server_key: ServerKey::make("local"),
            directory: Arc::new(|| "/repo".to_owned()),
            navigate: Arc::new(|_| {}),
            on_toast: Arc::new(move |toast| toasts_cb.lock().unwrap().push(toast)),
            on_tabs_removed: Arc::new(|_, _| {}),
            turns: None,
        });

        // Cancelled save dialog emits no toast.
        let ok_api = StubExportApi {
            info: info.clone(),
            fail: false,
        };
        controller
            .export_session("ses_exp", &ok_api, &StubPlatform { saved: false })
            .await;
        assert!(toasts.lock().unwrap().is_empty());

        // Successful save emits success toast with circle-check icon.
        controller
            .export_session("ses_exp", &ok_api, &StubPlatform { saved: true })
            .await;
        {
            let list = toasts.lock().unwrap();
            assert_eq!(list.len(), 1);
            assert_eq!(list[0].variant.as_deref(), Some("success"));
            assert_eq!(list[0].icon.as_deref(), Some("circle-check"));
        }

        // Failed export emits error toast with error description.
        let err_api = StubExportApi { info, fail: true };
        controller
            .export_session("ses_exp", &err_api, &StubPlatform { saved: true })
            .await;
        {
            let list = toasts.lock().unwrap();
            assert_eq!(list.len(), 2);
            assert_eq!(list[1].variant.as_deref(), Some("error"));
            assert_eq!(list[1].description, "network down");
        }
    }
}
