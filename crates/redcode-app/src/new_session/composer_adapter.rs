//! 1:1 port of `packages/app/src/new-session/composer-adapter.ts`.
//!
//! Coordinates new-session composer startup phases (worktree creation, MCP preparation,
//! session creation, reasoning mode application, draft promotion, and rollback),
//! plus reusable goal session initialization (Rule 6: no DOM/JSX).

use crate::composer::adapter::{ComposerControls, ComposerSelection, NewSessionComposerAdapter};
use crate::composer::persistence::{ComposerPersistence, PromptTarget};
use crate::composer::reasoning::state::{ComposerReasoning, ReasoningChoice, create_composer_reasoning};
use crate::composer::schema::{ComposerStore, ContextEntry, ContextItem, Prompt};
use crate::composer::selection::{
    ComposerControlsHandle, ComposerControlsModelSource, ComposerModelAgentInfo,
    ComposerProvidersSource, CreateComposerControlsInput, CreateComposerModelSelectionInput,
    DraftComposerModelSelection, create_composer_controls, create_composer_model_selection,
};
use crate::composer::state::PromptScope;
use crate::composer::submit::{
    BoxFuture, CommandRequest, ComposerControlsSnapshot, ComposerModelKey, ComposerSession,
    ComposerSessionHandoff, ComposerStateTarget, FileListEntry, FileListRequest, PromptAdmission,
    RevertCommitRequest, SelectedModelInfo, SessionCurrentState, SessionRunStatus, ShellRequest,
    StartedSession, SwitchAgentRequest, SwitchModelRequest,
};
use crate::new_session::mcp::DraftMcpControls;
use crate::new_session::phase_runner::{
    NEW_SESSION_CREATE_TIMEOUT_MS, NEW_SESSION_MCP_TIMEOUT_MS, NEW_SESSION_WORKTREE_TIMEOUT_MS,
    NewSessionPhase, PhaseRunError, create_new_session_phase_runner,
};
use crate::new_session::project::controller::{
    ComposerProjectController, ComposerProjectControlsInput, create_composer_project_controls,
};
use crate::providers::connect::mcp::McpToggleHost;
use crate::providers::models::configured::ConfiguredModelHandle;
use crate::providers::models::models::ModelsController;
use crate::providers::models::selection::{LocalController, ModelKey, SelectionState};
use crate::runtime::i18n::language::LanguageContext;
use crate::runtime::server::global_sync::utils::AgentListInput;
use crate::runtime::server::persistence::ServerKey;
use crate::runtime::server::scope::ServerScope;
use crate::schema::intelligence::Reasoning;
use crate::schema::session_id::SessionID;
use crate::shell::notifications::toast::{AppToastOptions, ToastVariant, show_toast};
use crate::shell::state::layout::LayoutRoute;
use crate::shell::tabs::tabs::{
    ComposerSelection as TabComposerSelection, ComposerSelectionModel as TabComposerSelectionModel,
    DraftTabUpdate, SessionTab, TabsController,
};
use crate::util::encode::base64_encode;
use crate::workspaces::create::{
    CreateWorktreeInput, LocationProject, WorktreeCreateApi, WorktreeLocationData, create_worktree,
};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;

pub type StringAccessorFn = Arc<dyn Fn() -> String + Send + Sync>;
pub type OptionalStringAccessorFn = Arc<dyn Fn() -> Option<String> + Send + Sync>;
pub type VoidCallbackFn = Arc<dyn Fn() + Send + Sync>;
pub type ToastFn = Arc<dyn Fn(AppToastOptions) + Send + Sync>;
pub type AgentListAccessorFn = Arc<dyn Fn(&str) -> Option<AgentListInput> + Send + Sync>;
pub type CurrentRouteFn = Arc<dyn Fn() -> LayoutRoute + Send + Sync>;

/// Parameters passed to `data.session.create(...)` on new-session startup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateSessionInput {
    pub id: String,
    pub agent: String,
    pub model_id: String,
    pub provider_id: String,
    pub connection: Option<crate::schema::connection::Ref>,
    pub variant: Option<String>,
    pub directory: String,
}

/// Handle returned by [`NewSessionBackend::create_session`].
pub struct CreatedSessionRequest {
    pub id: String,
    pub request: BoxFuture<Result<(), String>>,
}

/// Parameters passed to `serverSDK.api.session.goal.start(...)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartGoalInput {
    pub session_id: String,
    pub objective: String,
    pub agent: String,
}

/// Server & data backend consumed by [`create_new_session_composer_adapter`].
pub trait NewSessionBackend: Send + Sync + 'static {
    fn location_project(&self, directory: &str) -> Option<LocationProject>;
    fn create_worktree_dir(
        &self,
        directory: &str,
        project: Option<LocationProject>,
        branch: Option<String>,
    ) -> BoxFuture<Result<String, String>>;
    fn invalidate_projects(&self);
    fn sync_projects(&self) -> BoxFuture<Result<(), String>>;
    fn create_session(&self, input: CreateSessionInput) -> CreatedSessionRequest;
    fn remove_session(&self, session_id: &str) -> BoxFuture<Result<(), String>>;
    fn apply_reasoning(
        &self,
        session_id: &str,
        mode: Option<Reasoning>,
    ) -> BoxFuture<Result<(), String>>;
    fn goal_start(&self, input: StartGoalInput) -> BoxFuture<Result<(), String>>;
    fn handoff_for_session(&self, session_id: &str) -> Option<ComposerSessionHandoff>;
    fn session_command(&self, req: CommandRequest) -> BoxFuture<Result<(), String>>;
    fn session_shell(&self, req: ShellRequest) -> BoxFuture<Result<(), String>>;
    fn session_switch_agent(&self, req: SwitchAgentRequest) -> BoxFuture<Result<(), String>>;
    fn session_switch_model(&self, req: SwitchModelRequest) -> BoxFuture<Result<(), String>>;
    fn session_revert_commit(&self, req: RevertCommitRequest) -> BoxFuture<Result<(), String>>;
    fn file_list(&self, req: FileListRequest) -> BoxFuture<Result<Vec<FileListEntry>, String>>;
    fn session_set_status(&self, session_id: &str, status: SessionRunStatus);
    fn session_prompt(&self, admission: PromptAdmission) -> BoxFuture<Result<(), String>>;
    fn session_current(&self, session_id: &str) -> Option<SessionCurrentState>;
    fn session_admitted(&self, session_id: &str, message_id: &str) -> bool;
}

/// Helper implementing worktree creation on top of [`create_worktree`] for standard API/Data pairs.
pub async fn resolve_worktree_via_api<A, D>(
    api: &A,
    data: &D,
    directory: &str,
    project: Option<LocationProject>,
    branch: Option<String>,
) -> Result<String, String>
where
    A: WorktreeCreateApi<Error = String>,
    D: WorktreeLocationData<Error = String>,
{
    create_worktree(CreateWorktreeInput {
        api,
        data,
        directory,
        project,
        branch,
    })
    .await
}

/// Optional timeout overrides for deterministic unit tests (defaults match `phase_runner.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewSessionPhaseTimeouts {
    pub worktree_ms: u64,
    pub mcp_ms: u64,
    pub create_ms: u64,
}

impl Default for NewSessionPhaseTimeouts {
    fn default() -> Self {
        Self {
            worktree_ms: NEW_SESSION_WORKTREE_TIMEOUT_MS,
            mcp_ms: NEW_SESSION_MCP_TIMEOUT_MS,
            create_ms: NEW_SESSION_CREATE_TIMEOUT_MS,
        }
    }
}

/// Inputs for [`create_new_session_composer_adapter`].
pub struct CreateNewSessionComposerAdapterInput<H: McpToggleHost + 'static> {
    pub draft_id: String,
    pub worktree: StringAccessorFn,
    pub root: StringAccessorFn,
    pub branch: OptionalStringAccessorFn,
    pub submitted: VoidCallbackFn,
    pub mcp: DraftMcpControls<H>,
    pub prompt: ComposerPersistence,
    pub state_target: ComposerStateTarget,
    pub local: LocalController,
    pub models: ModelsController,
    pub configured_model: ConfiguredModelHandle,
    pub providers: Arc<dyn ComposerProvidersSource>,
    pub agent_list: AgentListAccessorFn,
    pub server_key: ServerKey,
    pub server_scope: ServerScope,
    pub tabs: Arc<Mutex<TabsController>>,
    pub language: LanguageContext,
    pub project_input: ComposerProjectControlsInput,
    pub backend: Arc<dyn NewSessionBackend>,
    pub current_route: Option<CurrentRouteFn>,
    pub on_toast: Option<ToastFn>,
    pub timeouts: Option<NewSessionPhaseTimeouts>,
}

#[derive(Clone)]
struct GoalSessionCache {
    id: String,
    directory: String,
    selection: ComposerSelection,
    identity: String,
}

/// Bundle returned by [`create_new_session_composer_adapter`].
pub struct NewSessionComposerBundle<H: McpToggleHost + 'static> {
    pub adapter: NewSessionComposerAdapter,
    pub project: ComposerProjectController,
    pub model: DraftComposerModelSelection,
    pub controls: ComposerControlsHandle,
    pub reasoning: Arc<Mutex<ComposerReasoning>>,
    draft_id: String,
    worktree: StringAccessorFn,
    root: StringAccessorFn,
    branch: OptionalStringAccessorFn,
    submitted: VoidCallbackFn,
    mcp: DraftMcpControls<H>,
    prompt: ComposerPersistence,
    state_target: ComposerStateTarget,
    local: LocalController,
    server_key: ServerKey,
    server_scope: ServerScope,
    tabs: Arc<Mutex<TabsController>>,
    language: LanguageContext,
    backend: Arc<dyn NewSessionBackend>,
    current_route: CurrentRouteFn,
    timeouts: NewSessionPhaseTimeouts,
    goal_session: Arc<Mutex<Option<GoalSessionCache>>>,
}

fn extract_error_message(language: &LanguageContext, raw: &str) -> String {
    if let Ok(parsed) = serde_json::from_str::<Value>(raw) {
        if let Some(msg) = parsed.get("message").and_then(Value::as_str) {
            return msg.to_owned();
        }
        if let Some(msg) = parsed
            .get("data")
            .and_then(|d| d.get("message"))
            .and_then(Value::as_str)
            && !msg.is_empty()
        {
            return msg.to_owned();
        }
        return language.t("common.requestFailed", None);
    }
    if raw.is_empty() {
        language.t("common.requestFailed", None)
    } else {
        raw.to_owned()
    }
}

fn phase_error_string(err: PhaseRunError<String>) -> String {
    match err {
        PhaseRunError::Timeout(t) => t.to_string(),
        PhaseRunError::AlreadyActive(msg) => msg,
        PhaseRunError::Failed(msg) => msg,
    }
}

async fn resolve_session_directory(
    project_directory: &str,
    worktree: &str,
    branch: Option<String>,
    backend: &Arc<dyn NewSessionBackend>,
    language: &LanguageContext,
    toast: &ToastFn,
) -> Option<String> {
    if worktree == "main" {
        return Some(project_directory.to_owned());
    }
    if worktree != "create" {
        return Some(worktree.to_owned());
    }
    let project = backend.location_project(project_directory);
    match backend
        .create_worktree_dir(project_directory, project, branch)
        .await
    {
        Ok(dir) => Some(dir),
        Err(error) => {
            toast(AppToastOptions {
                title: Some(language.t("prompt.toast.worktreeCreateFailed.title", None)),
                description: Some(extract_error_message(language, &error)),
                ..AppToastOptions::default()
            });
            None
        }
    }
}

fn context_entry_to_item(entry: ContextEntry) -> ContextItem {
    match entry {
        ContextEntry::File { item, .. } => ContextItem::File(item),
        ContextEntry::Note { item, .. } => ContextItem::Note(item),
    }
}

fn controls_to_submit_snapshot(controls: ComposerControls) -> ComposerControlsSnapshot {
    let selected = (controls.model.selection.current)();
    ComposerControlsSnapshot {
        agent_current: if controls.agents.current.is_empty() {
            None
        } else {
            Some(controls.agents.current)
        },
        model_current: selected.map(|m| SelectedModelInfo {
            id: m.id,
            provider_id: m.provider_id,
            connection: m.connection,
        }),
        variant_current: (controls.model.selection.variant.current)(),
        model_loading: controls.model.loading,
        track_session_commit: controls.model.selection.track_session_commit,
    }
}

fn composer_state_to_target(
    state: &crate::composer::state::ComposerState,
) -> ComposerStateTarget {
    let target = ComposerStateTarget::new(None);
    target.set(
        state.current(),
        state.cursor().map(|c| c.max(0.0) as usize),
    );
    target.mode_set(state.mode_current());
    target.retry_set(state.retry_current());
    target.context_set_items(state.context_items());
    target
}

impl<H: McpToggleHost + 'static> NewSessionComposerBundle<H> {
    pub fn ready(&self) -> bool {
        self.prompt.ready().is_ready()
    }

    /// Starts a goal-mode session from the new-session draft, reusing the cached workspace/session
    /// if the selection & workspace identity are unchanged across retries (`startGoal`).
    pub async fn start_goal(&self, objective: &str) -> Result<(), String> {
        let selected = self.controls.get();
        let selected_model = (selected.model.selection.current)();
        let agent = selected.agents.current;
        let Some(selected_model) = selected_model.filter(|_| !agent.is_empty()) else {
            return Err(self.language.t("goal.selectionRequired", None));
        };

        let selection = ComposerSelection {
            agent: agent.clone(),
            model: ComposerModelKey {
                provider_id: selected_model.provider_id.clone(),
                model_id: selected_model.id.clone(),
                connection: selected_model.connection.clone(),
            },
            variant: (selected.model.selection.variant.current)(),
        };

        let project_directory = (self.root)();
        let worktree = (self.worktree)();
        let branch = (self.branch)();
        let identity = serde_json::to_string(&(
            &project_directory,
            &worktree,
            &branch,
            &selection,
        ))
        .unwrap_or_default();

        let existing = {
            let mut cache = self.goal_session.lock().unwrap();
            if cache
                .as_ref()
                .is_some_and(|cached| cached.identity != identity)
            {
                *cache = None;
            }
            cache.clone()
        };

        let goal_session = match existing {
            Some(cached) => cached,
            None => {
                let phases = create_new_session_phase_runner();
                let backend = Arc::clone(&self.backend);
                let proj_dir_clone = project_directory.clone();
                let wt_clone = worktree.clone();
                let branch_clone = branch.clone();

                let dir_fut = async move {
                    if wt_clone == "main" {
                        return Ok(proj_dir_clone);
                    }
                    if wt_clone != "create" {
                        return Ok(wt_clone);
                    }
                    let project = backend.location_project(&proj_dir_clone);
                    backend
                        .create_worktree_dir(&proj_dir_clone, project, branch_clone)
                        .await
                };

                let session_directory = if worktree == "create" {
                    phases
                        .run(
                            NewSessionPhase::Worktree,
                            dir_fut,
                            self.timeouts.worktree_ms,
                            None::<fn(String)>,
                        )
                        .await
                        .map_err(phase_error_string)?
                } else {
                    dir_fut.await?
                };
                if session_directory.is_empty() {
                    return Err(self.language.t("goal.workspaceFailed", None));
                }

                let mcp = self.mcp.clone();
                let mcp_states = mcp.capture();
                let dir_for_mcp = session_directory.clone();
                let mcp_ok = phases
                    .run(
                        NewSessionPhase::Mcp,
                        async move { Ok::<bool, String>(mcp.prepare(&dir_for_mcp, &mcp_states).await) },
                        self.timeouts.mcp_ms,
                        None::<fn(bool)>,
                    )
                    .await
                    .map_err(phase_error_string)?;
                if !mcp_ok {
                    return Err(self.language.t("goal.workspaceFailed", None));
                }

                let created_id = SessionID::create().to_string();
                let created = self.backend.create_session(CreateSessionInput {
                    id: created_id,
                    agent: agent.clone(),
                    model_id: selection.model.model_id.clone(),
                    provider_id: selection.model.provider_id.clone(),
                    connection: selection.model.connection.clone(),
                    variant: selection.variant.clone(),
                    directory: session_directory.clone(),
                });

                let remove_backend = Arc::clone(&self.backend);
                let late_id = created.id.clone();
                phases
                    .run(
                        NewSessionPhase::Session,
                        created.request,
                        self.timeouts.create_ms,
                        Some(move |()| {
                            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                                handle.spawn(async move {
                                    let _ = remove_backend.remove_session(&late_id).await;
                                });
                            }
                        }),
                    )
                    .await
                    .map_err(phase_error_string)?;

                let next = GoalSessionCache {
                    id: created.id,
                    directory: session_directory,
                    selection,
                    identity,
                };
                *self.goal_session.lock().unwrap() = Some(next.clone());
                next
            }
        };

        let pending_reasoning = self.reasoning.lock().unwrap().pending_apply();
        if let Some(mode) = pending_reasoning {
            self.backend
                .apply_reasoning(&goal_session.id, Some(mode))
                .await?;
        }

        self.backend
            .goal_start(StartGoalInput {
                session_id: goal_session.id.clone(),
                objective: objective.to_owned(),
                agent: goal_session.selection.agent.clone(),
            })
            .await?;

        (self.submitted)();

        self.local.session().promote(
            &goal_session.directory,
            &goal_session.id,
            Some(SelectionState {
                agent: Some(goal_session.selection.agent.clone()),
                model: Some(ModelKey {
                    provider_id: goal_session.selection.model.provider_id.clone(),
                    model_id: goal_session.selection.model.model_id.clone(),
                    variant: None,
                    connection: goal_session.selection.model.connection.clone(),
                }),
                variant: Some(goal_session.selection.variant.clone()),
                choices: Some(self.model.remembered()),
            }),
        );

        let target_state = self.prompt.capture(
            Some(&PromptScope::Scoped {
                dir: base64_encode(&goal_session.directory),
                id: Some(goal_session.id.clone()),
            }),
            Some(&PromptTarget {
                server: Some(self.server_key.clone()),
                scope: self.server_scope.clone(),
            }),
        );
        let current_prompt: Prompt = self.state_target.current();
        let current_cursor = self.state_target.cursor().map(|c| c as f64);
        target_state.set(current_prompt, current_cursor);
        let ctx_items: Vec<ContextItem> = self
            .state_target
            .context_items()
            .into_iter()
            .map(context_entry_to_item)
            .collect();
        target_state.context_replace(ctx_items);

        let (pathname, active_draft) = match (self.current_route)() {
            LayoutRoute::Draft { draft_id } => ("/new-session".to_owned(), Some(draft_id)),
            _ => ("/".to_owned(), None),
        };
        {
            let mut tabs = self.tabs.lock().unwrap();
            tabs.update_draft(
                &self.draft_id,
                DraftTabUpdate {
                    worktree: Some(None),
                    branch: Some(None),
                    ..DraftTabUpdate::default()
                },
            );
            tabs.promote_draft(
                &self.draft_id,
                SessionTab {
                    server: self.server_key.clone(),
                    session_id: goal_session.id,
                    route_session_id: None,
                    route_parent_id: None,
                },
                &pathname,
                active_draft.as_deref(),
            );
        }

        Ok(())
    }
}

/// Builds a [`NewSessionComposerBundle`] mirroring `createNewSessionComposerAdapter`.
pub fn create_new_session_composer_adapter<H: McpToggleHost + 'static>(
    input: CreateNewSessionComposerAdapterInput<H>,
) -> NewSessionComposerBundle<H> {
    let local_for_agent = input.local.clone();
    let root_for_model = Arc::clone(&input.root);
    let model = create_composer_model_selection(CreateComposerModelSelectionInput {
        agent: Arc::new(move || {
            local_for_agent
                .agent()
                .current()
                .map(ComposerModelAgentInfo::from)
        }),
        directory: root_for_model,
        models: input.models,
        local: input.local.clone(),
        prompt: Arc::new(input.prompt.clone()),
        configured_model: input.configured_model,
        providers: Arc::clone(&input.providers),
    });

    let controls = create_composer_controls(CreateComposerControlsInput {
        local: input.local.clone(),
        directory: Arc::clone(&input.root),
        agent_list: input.agent_list,
        providers: input.providers,
        model: Some(ComposerControlsModelSource::Draft(model.clone())),
    });

    // The server scopes a reasoning mode to an existing session, so a draft's choice waits for creation.
    let reasoning = Arc::new(Mutex::new(create_composer_reasoning()));
    let project = create_composer_project_controls(input.project_input);
    let toast_fn: ToastFn = input.on_toast.unwrap_or_else(|| {
        Arc::new(|opts| {
            show_toast(opts);
        })
    });
    let current_route: CurrentRouteFn = input
        .current_route
        .unwrap_or_else(|| Arc::new(|| LayoutRoute::Home));
    let timeouts = input.timeouts.unwrap_or_default();

    let draft_id_start = input.draft_id.clone();
    let root_start = Arc::clone(&input.root);
    let worktree_start = Arc::clone(&input.worktree);
    let branch_start = Arc::clone(&input.branch);
    let mcp_start = input.mcp.clone();
    let prompt_start = input.prompt.clone();
    let local_start = input.local.clone();
    let model_start = model.clone();
    let reasoning_start = Arc::clone(&reasoning);
    let server_key_start = input.server_key.clone();
    let server_scope_start = input.server_scope.clone();
    let tabs_start = Arc::clone(&input.tabs);
    let lang_start = input.language.clone();
    let backend_start = Arc::clone(&input.backend);
    let route_start = Arc::clone(&current_route);
    let toast_start = Arc::clone(&toast_fn);

    let controls_for_adapter = controls.clone();
    let adapter = NewSessionComposerAdapter {
        state: input.state_target.clone(),
        controls: Arc::new(move || controls_to_submit_snapshot(controls_for_adapter.get())),
        working: Arc::new(|| false),
        submitted: Arc::clone(&input.submitted),
        start: Arc::new(move |selection, submission, message| {
            let draft_id = draft_id_start.clone();
            let root = Arc::clone(&root_start);
            let worktree_fn = Arc::clone(&worktree_start);
            let branch_fn = Arc::clone(&branch_start);
            let mcp = mcp_start.clone();
            let prompt = prompt_start.clone();
            let local = local_start.clone();
            let model = model_start.clone();
            let reasoning = Arc::clone(&reasoning_start);
            let server_key = server_key_start.clone();
            let server_scope = server_scope_start.clone();
            let tabs = Arc::clone(&tabs_start);
            let language = lang_start.clone();
            let backend = Arc::clone(&backend_start);
            let current_route = Arc::clone(&route_start);
            let toast = Arc::clone(&toast_start);

            Box::pin(async move {
                let phases = create_new_session_phase_runner();
                let project_directory = root();
                let worktree = worktree_fn();
                let branch = branch_fn();
                let captured_mcp = mcp.capture();
                let id = SessionID::create().to_string();

                let route = current_route();
                let (pathname, active_draft) = match &route {
                    LayoutRoute::Draft { draft_id: active } => {
                        ("/new-session".to_owned(), Some(active.clone()))
                    }
                    _ => ("/".to_owned(), None),
                };

                let pending_key = if worktree == "create" {
                    let tab_sel = TabComposerSelection {
                        agent: selection.agent.clone(),
                        model: TabComposerSelectionModel {
                            provider_id: selection.model.provider_id.clone(),
                            model_id: selection.model.model_id.clone(),
                        },
                        variant: selection.variant.clone(),
                    };
                    tabs.lock()
                        .unwrap()
                        .prepare_session(
                            &draft_id,
                            SessionTab {
                                server: server_key.clone(),
                                session_id: id.clone(),
                                route_session_id: None,
                                route_parent_id: None,
                            },
                            message,
                            tab_sel,
                            &pathname,
                            active_draft.as_deref(),
                        )
                        .ok()
                } else {
                    None
                };

                let dir_backend = Arc::clone(&backend);
                let dir_lang = language.clone();
                let dir_toast = Arc::clone(&toast);
                let dir_proj = project_directory.clone();
                let dir_wt = worktree.clone();
                let dir_branch = branch.clone();

                let dir_fut = async move {
                    resolve_session_directory(
                        &dir_proj,
                        &dir_wt,
                        dir_branch,
                        &dir_backend,
                        &dir_lang,
                        &dir_toast,
                    )
                    .await
                    .ok_or_else(String::new)
                };

                let session_directory = if worktree == "create" {
                    match phases
                        .run(
                            NewSessionPhase::Worktree,
                            dir_fut,
                            timeouts.worktree_ms,
                            None::<fn(String)>,
                        )
                        .await
                    {
                        Ok(dir) => Some(dir),
                        Err(PhaseRunError::Failed(msg)) if msg.is_empty() => None,
                        Err(err) => {
                            let msg = phase_error_string(err);
                            toast(AppToastOptions {
                                variant: Some(ToastVariant::Error),
                                title: Some(
                                    language.t("prompt.toast.worktreeCreateFailed.title", None),
                                ),
                                description: Some(extract_error_message(&language, &msg)),
                                ..AppToastOptions::default()
                            });
                            None
                        }
                    }
                } else {
                    dir_fut.await.ok()
                };

                let Some(session_directory) = session_directory else {
                    if let Some(ref key) = pending_key {
                        let r = current_route();
                        tabs.lock()
                            .unwrap()
                            .rollback_pending_session(key, None, &r);
                    }
                    return None;
                };

                let rollback = {
                    let pending_key = pending_key.clone();
                    let backend = Arc::clone(&backend);
                    let tabs = Arc::clone(&tabs);
                    let current_route = Arc::clone(&current_route);
                    let session_dir = session_directory.clone();
                    move || {
                        let pending_key = pending_key.clone();
                        let backend = Arc::clone(&backend);
                        let tabs = Arc::clone(&tabs);
                        let current_route = Arc::clone(&current_route);
                        let session_dir = session_dir.clone();
                        async move {
                            let Some(key) = pending_key else {
                                return;
                            };
                            backend.invalidate_projects();
                            let _ = backend.sync_projects().await;
                            let r = current_route();
                            tabs.lock().unwrap().rollback_pending_session(
                                &key,
                                Some(session_dir),
                                &r,
                            );
                        }
                    }
                };

                let mcp_runner = mcp.clone();
                let mcp_dir = session_directory.clone();
                let mcp_states_run = captured_mcp.clone();
                let mcp_ready = match phases
                    .run(
                        NewSessionPhase::Mcp,
                        async move {
                            Ok::<bool, String>(mcp_runner.prepare(&mcp_dir, &mcp_states_run).await)
                        },
                        timeouts.mcp_ms,
                        None::<fn(bool)>,
                    )
                    .await
                {
                    Ok(ok) => ok,
                    Err(err) => {
                        let msg = phase_error_string(err);
                        toast(AppToastOptions {
                            variant: Some(ToastVariant::Error),
                            title: Some(language.t("session.summary.mcp.prepareFailed", None)),
                            description: Some(extract_error_message(&language, &msg)),
                            ..AppToastOptions::default()
                        });
                        false
                    }
                };

                if !mcp_ready {
                    rollback().await;
                    if pending_key.is_some() {
                        mcp.remember(&session_directory, &captured_mcp);
                    }
                    return None;
                }

                let created = backend.create_session(CreateSessionInput {
                    id,
                    agent: selection.agent.clone(),
                    model_id: selection.model.model_id.clone(),
                    provider_id: selection.model.provider_id.clone(),
                    connection: selection.model.connection.clone(),
                    variant: selection.variant.clone(),
                    directory: session_directory.clone(),
                });

                let created_id = created.id.clone();
                let late_backend = Arc::clone(&backend);
                let late_id = created_id.clone();
                let creation_res = phases
                    .run(
                        NewSessionPhase::Session,
                        created.request,
                        timeouts.create_ms,
                        Some(move |()| {
                            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                                handle.spawn(async move {
                                    let _ = late_backend.remove_session(&late_id).await;
                                });
                            }
                        }),
                    )
                    .await;

                let creation_result: Result<(), String> = match creation_res {
                    Ok(()) => Ok(()),
                    Err(err) => {
                        let msg = phase_error_string(err);
                        toast(AppToastOptions {
                            title: Some(
                                language.t("prompt.toast.sessionCreateFailed.title", None),
                            ),
                            description: Some(extract_error_message(&language, &msg)),
                            ..AppToastOptions::default()
                        });
                        Err(msg)
                    }
                };

                if pending_key.is_some() && creation_result.is_err() {
                    rollback().await;
                    return None;
                }

                let draft_choice = reasoning.lock().unwrap().draft_choice();
                let reasoning_result: Result<(), String> = match &creation_result {
                    Ok(()) => {
                        if let Some(mode) = draft_choice.into_reasoning() {
                            backend.apply_reasoning(&created_id, Some(mode)).await
                        } else {
                            Ok(())
                        }
                    }
                    Err(err) => Err(err.clone()),
                };

                if draft_choice != ReasoningChoice::Default
                    && let Err(ref error) = reasoning_result
                {
                    toast(AppToastOptions {
                        variant: Some(ToastVariant::Error),
                        title: Some(language.t("composer.reasoning.failed", None)),
                        description: Some(extract_error_message(&language, error)),
                        ..AppToastOptions::default()
                    });
                    rollback().await;
                    return None;
                }

                let gate_result: Result<(), String> =
                    creation_result.and(reasoning_result);

                if pending_key.is_none() {
                    tabs.lock().unwrap().update_draft(
                        &draft_id,
                        DraftTabUpdate {
                            worktree: Some(None),
                            branch: Some(None),
                            ..DraftTabUpdate::default()
                        },
                    );
                }

                local.session().promote(
                    &session_directory,
                    &created_id,
                    Some(SelectionState {
                        agent: Some(selection.agent.clone()),
                        model: Some(ModelKey {
                            provider_id: selection.model.provider_id.clone(),
                            model_id: selection.model.model_id.clone(),
                            variant: None,
                            connection: selection.model.connection.clone(),
                        }),
                        variant: Some(selection.variant.clone()),
                        choices: Some(model.remembered()),
                    }),
                );

                if pending_key.is_none() {
                    let r = current_route();
                    let (pn, ad) = match &r {
                        LayoutRoute::Draft { draft_id: active } => {
                            ("/new-session".to_owned(), Some(active.clone()))
                        }
                        _ => ("/".to_owned(), None),
                    };
                    tabs.lock().unwrap().promote_draft(
                        &draft_id,
                        SessionTab {
                            server: server_key.clone(),
                            session_id: created_id.clone(),
                            route_session_id: None,
                            route_parent_id: None,
                        },
                        &pn,
                        ad.as_deref(),
                    );
                }

                let promoted_state = prompt.capture(
                    Some(&PromptScope::Scoped {
                        dir: base64_encode(&session_directory),
                        id: Some(created_id.clone()),
                    }),
                    Some(&PromptTarget {
                        server: Some(server_key),
                        scope: server_scope,
                    }),
                );
                let promoted_target = composer_state_to_target(&promoted_state);
                submission.retarget(promoted_target, pending_key.is_some());

                let (cleanup_tx, cleanup_rx) = oneshot::channel::<()>();
                let _ = cleanup_tx.send(());
                let cleanup_ready: BoxFuture<()> = Box::pin(async move {
                    let _ = cleanup_rx.await;
                });

                let complete = pending_key.map(|key| {
                    let tabs = Arc::clone(&tabs);
                    let sub = submission.clone();
                    Box::pin(async move {
                        let target = sub.target();
                        let mut dst = ComposerStore {
                            prompt: target.current(),
                            cursor: target.cursor().map(|c| c as f64),
                            model: None,
                            mode: Some(target.mode_current()),
                            retry: target.retry_current(),
                            context: crate::composer::schema::ComposerContext {
                                items: target.context_items(),
                            },
                        };
                        tabs.lock()
                            .unwrap()
                            .complete_pending_session(&key, Some(&mut dst));
                        target.set(dst.prompt, dst.cursor.map(|c| c.max(0.0) as usize));
                    }) as BoxFuture<()>
                });

                let gate_cmd = gate_result.clone();
                let b_cmd = Arc::clone(&backend);
                let gate_shell = gate_result.clone();
                let b_shell = Arc::clone(&backend);
                let gate_agent = gate_result.clone();
                let b_agent = Arc::clone(&backend);
                let gate_model = gate_result.clone();
                let b_model = Arc::clone(&backend);
                let gate_revert = gate_result.clone();
                let b_revert = Arc::clone(&backend);
                let b_file = Arc::clone(&backend);
                let gate_prompt = gate_result;
                let b_prompt = Arc::clone(&backend);
                let b_status = Arc::clone(&backend);
                let b_current = Arc::clone(&backend);
                let cid_current = created_id.clone();
                let b_admitted = Arc::clone(&backend);
                let cid_admitted = created_id.clone();

                Some(StartedSession {
                    cleanup_ready: Some(cleanup_ready),
                    complete,
                    session: ComposerSession {
                        id: created_id.clone(),
                        directory: session_directory,
                        handoff: backend.handoff_for_session(&created_id),
                        switch_agent: Arc::new(move |req| {
                            let gate = gate_agent.clone();
                            let b = Arc::clone(&b_agent);
                            Box::pin(async move {
                                gate?;
                                b.session_switch_agent(req).await
                            })
                        }),
                        switch_model: Arc::new(move |req| {
                            let gate = gate_model.clone();
                            let b = Arc::clone(&b_model);
                            Box::pin(async move {
                                gate?;
                                b.session_switch_model(req).await
                            })
                        }),
                        shell: Arc::new(move |req| {
                            let gate = gate_shell.clone();
                            let b = Arc::clone(&b_shell);
                            Box::pin(async move {
                                gate?;
                                b.session_shell(req).await
                            })
                        }),
                        command: Arc::new(move |req| {
                            let gate = gate_cmd.clone();
                            let b = Arc::clone(&b_cmd);
                            Box::pin(async move {
                                gate?;
                                b.session_command(req).await
                            })
                        }),
                        revert_commit: Arc::new(move |req| {
                            let gate = gate_revert.clone();
                            let b = Arc::clone(&b_revert);
                            Box::pin(async move {
                                gate?;
                                b.session_revert_commit(req).await
                            })
                        }),
                        file_list: Arc::new(move |req| b_file.file_list(req)),
                        prompt: Arc::new(move |admission| {
                            let gate = gate_prompt.clone();
                            let b = Arc::clone(&b_prompt);
                            Box::pin(async move {
                                gate?;
                                b.session_prompt(admission).await
                            })
                        }),
                        set_status: Arc::new(move |sid, status| {
                            b_status.session_set_status(sid, status);
                        }),
                        current: Arc::new(move || b_current.session_current(&cid_current)),
                        admitted: Arc::new(move |msg_id| {
                            b_admitted.session_admitted(&cid_admitted, msg_id)
                        }),
                    },
                })
            })
        }),
    };

    NewSessionComposerBundle {
        adapter,
        project,
        model,
        controls,
        reasoning,
        draft_id: input.draft_id,
        worktree: input.worktree,
        root: input.root,
        branch: input.branch,
        submitted: input.submitted,
        mcp: input.mcp,
        prompt: input.prompt,
        state_target: input.state_target,
        local: input.local,
        server_key: input.server_key,
        server_scope: input.server_scope,
        tabs: input.tabs,
        language: input.language,
        backend: input.backend,
        current_route,
        timeouts,
        goal_session: Arc::new(Mutex::new(None)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::persistence::{ComposerPersistenceProps, ComposerRouteContext};
    use crate::composer::reasoning::state::ComposerReasoningSnapshot;
    use crate::composer::submit::{create_composer_submission, create_memory_composer_state};
    use crate::new_session::mcp::{CreateDraftMcpControlsInput, create_draft_mcp_controls};
    use crate::new_session::project::controller::{
        ComposerLocationSnapshot, ServerProjectRegistry,
    };
    use crate::new_session::project::selector::PromptProject;
    use crate::providers::connect::mcp::{McpFuture, McpLocationRef, McpServerInfo, McpServerStatus};
    use crate::providers::models::configured::{
        ConfigModelEntry, ConfiguredModelDataSource, UseConfiguredModelInput, use_configured_model,
    };
    use crate::providers::models::models::{
        ModelsDirectory, ModelsProvider, ModelsProviderProps,
    };
    use crate::providers::models::selection::{
        DurableSession, LocalDataSource, LocalProvider, LocalProviderProps,
    };
    use crate::runtime::server::client::ServerConnectionStatus;
    use crate::runtime::server::intelligence::{
        IntelligenceSettingsInput, use_intelligence_settings,
    };
    use crate::runtime::server::persistence::{ModelState, ServerHttp, ServerHttpBase};
    use crate::runtime::server::registry::{ServerConnection, ServerConnectionAny};
    use crate::runtime::server::runtime::GlobalModels;
    use crate::runtime::server::types::{
        Agent, AgentMode, Model, ModelCapabilities, ModelModalities, Provider,
    };
    use crate::schema::integration::{Attempt, Info as IntegrationInfo};
    use crate::schema::location::Ref as LocationRef;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session_message;
    use crate::settings::model::{SettingsModel, SettingsProviderProps};
    use crate::shell::tabs::tabs::{NewDraftInput, Tab};
    use serde_json::json;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct MockMcpHost {
        fail_prepare: Mutex<bool>,
    }

    impl McpToggleHost for MockMcpHost {
        fn default_directory(&self) -> Option<String> {
            Some("/repo".to_owned())
        }

        fn list_mcp_servers(
            &self,
            _location: Option<McpLocationRef>,
        ) -> McpFuture<Result<Vec<McpServerInfo>, String>> {
            let fail = *self.fail_prepare.lock().unwrap();
            Box::pin(async move {
                if fail {
                    Ok(vec![McpServerInfo {
                        name: "docs".to_owned(),
                        status: McpServerStatus::NeedsAuth,
                        integration_id: None,
                    }])
                } else {
                    Ok(vec![McpServerInfo {
                        name: "docs".to_owned(),
                        status: McpServerStatus::Connected,
                        integration_id: None,
                    }])
                }
            })
        }

        fn connect_mcp(
            &self,
            _server: String,
            _location: Option<McpLocationRef>,
        ) -> McpFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn disconnect_mcp(
            &self,
            _server: String,
            _location: Option<McpLocationRef>,
        ) -> McpFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn invalidate_mcp_servers(&self, _location: Option<&McpLocationRef>) {}

        fn sync_mcp_servers(
            &self,
            _location: Option<McpLocationRef>,
        ) -> McpFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn cached_mcp_servers(
            &self,
            _location: Option<&McpLocationRef>,
        ) -> Option<Vec<McpServerInfo>> {
            Some(Vec::new())
        }

        fn get_integration(
            &self,
            _integration_id: String,
            _location: Option<McpLocationRef>,
        ) -> McpFuture<Result<Option<IntegrationInfo>, String>> {
            Box::pin(async { Ok(None) })
        }

        fn connect_integration_oauth(
            &self,
            _integration_id: String,
            _method_id: String,
            _location: Option<McpLocationRef>,
        ) -> McpFuture<Result<Attempt, String>> {
            Box::pin(async { Err("none".to_owned()) })
        }

        fn open_external(&self, _url: &str) {}
        fn invalidate_mcp_resources(&self, _location: Option<&McpLocationRef>) {}

        fn sync_mcp_resources(
            &self,
            _location: Option<McpLocationRef>,
        ) -> McpFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn translate(&self, key: &str, _params: Option<&BTreeMap<String, String>>) -> String {
            key.to_owned()
        }

        fn show_error_toast(&self, _title: String, _description: String) {}
    }

    struct StubProviders {
        provider: Provider,
    }

    impl ComposerProvidersSource for StubProviders {
        fn all(&self, _directory: &str) -> BTreeMap<String, Provider> {
            BTreeMap::from([(self.provider.id.clone(), self.provider.clone())])
        }

        fn connected(&self, _directory: &str) -> Vec<Provider> {
            vec![self.provider.clone()]
        }

        fn paid_count(&self, _directory: &str) -> usize {
            1
        }

        fn ready(&self, _directory: &str) -> bool {
            true
        }
    }

    struct StubLocalData {
        agent: Agent,
        providers: Arc<StubProviders>,
    }

    impl LocalDataSource for StubLocalData {
        fn agent_list(&self, _directory: &str) -> Option<AgentListInput> {
            Some(AgentListInput::Normalized(vec![self.agent.clone()]))
        }

        fn session_get(&self, _session_id: &str) -> Option<DurableSession> {
            None
        }

        fn providers_all(&self, directory: &str) -> BTreeMap<String, Provider> {
            self.providers.all(directory)
        }

        fn providers_connected(&self, directory: &str) -> Vec<Provider> {
            self.providers.connected(directory)
        }
    }

    struct StubConfigData;

    impl ConfiguredModelDataSource for StubConfigData {
        fn sync_config(
            &self,
            _directory: &str,
        ) -> crate::providers::models::configured::BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn list_config(&self, _directory: &str) -> Option<Vec<ConfigModelEntry>> {
            Some(Vec::new())
        }
    }

    struct StubProjectRegistry;

    impl ServerProjectRegistry for StubProjectRegistry {
        fn list(&self) -> Vec<PromptProject> {
            Vec::new()
        }
        fn open(&self, _worktree: &str) {}
        fn touch(&self, _worktree: &str) {}
    }

    #[derive(Default)]
    struct MockBackend {
        events: Mutex<Vec<String>>,
        fail_reasoning: Mutex<bool>,
        fail_goal_once: Mutex<bool>,
        created_sessions: Mutex<Vec<CreateSessionInput>>,
    }

    impl NewSessionBackend for MockBackend {
        fn location_project(&self, directory: &str) -> Option<LocationProject> {
            Some(LocationProject {
                id: "prj_1".to_owned(),
                directory: directory.to_owned(),
                canonical: directory.to_owned(),
            })
        }

        fn create_worktree_dir(
            &self,
            _directory: &str,
            _project: Option<LocationProject>,
            _branch: Option<String>,
        ) -> BoxFuture<Result<String, String>> {
            self.events.lock().unwrap().push("worktree".to_owned());
            Box::pin(async { Ok("/repo/.worktrees/wt-1".to_owned()) })
        }

        fn invalidate_projects(&self) {
            self.events.lock().unwrap().push("invalidate".to_owned());
        }

        fn sync_projects(&self) -> BoxFuture<Result<(), String>> {
            self.events.lock().unwrap().push("sync".to_owned());
            Box::pin(async { Ok(()) })
        }

        fn create_session(&self, input: CreateSessionInput) -> CreatedSessionRequest {
            let id = input.id.clone();
            self.events.lock().unwrap().push(format!("create:{id}"));
            self.created_sessions.lock().unwrap().push(input);
            CreatedSessionRequest {
                id,
                request: Box::pin(async { Ok(()) }),
            }
        }

        fn remove_session(&self, session_id: &str) -> BoxFuture<Result<(), String>> {
            self.events
                .lock()
                .unwrap()
                .push(format!("remove:{session_id}"));
            Box::pin(async { Ok(()) })
        }

        fn apply_reasoning(
            &self,
            session_id: &str,
            mode: Option<Reasoning>,
        ) -> BoxFuture<Result<(), String>> {
            self.events
                .lock()
                .unwrap()
                .push(format!("reasoning:{session_id}:{mode:?}"));
            let fail = *self.fail_reasoning.lock().unwrap();
            Box::pin(async move {
                if fail {
                    Err("reasoning rejected".to_owned())
                } else {
                    Ok(())
                }
            })
        }

        fn goal_start(&self, input: StartGoalInput) -> BoxFuture<Result<(), String>> {
            self.events
                .lock()
                .unwrap()
                .push(format!("goal:{}:{}", input.session_id, input.objective));
            let mut fail_once = self.fail_goal_once.lock().unwrap();
            let should_fail = *fail_once;
            *fail_once = false;
            Box::pin(async move {
                if should_fail {
                    Err("transient goal error".to_owned())
                } else {
                    Ok(())
                }
            })
        }

        fn handoff_for_session(&self, _session_id: &str) -> Option<ComposerSessionHandoff> {
            None
        }

        fn session_command(&self, _req: CommandRequest) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn session_shell(&self, _req: ShellRequest) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn session_switch_agent(&self, _req: SwitchAgentRequest) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn session_switch_model(&self, _req: SwitchModelRequest) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn session_revert_commit(&self, _req: RevertCommitRequest) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn file_list(&self, _req: FileListRequest) -> BoxFuture<Result<Vec<FileListEntry>, String>> {
            Box::pin(async { Ok(Vec::new()) })
        }

        fn session_set_status(&self, _session_id: &str, _status: SessionRunStatus) {}

        fn session_prompt(&self, _admission: PromptAdmission) -> BoxFuture<Result<(), String>> {
            self.events.lock().unwrap().push("prompt".to_owned());
            Box::pin(async { Ok(()) })
        }

        fn session_current(&self, _session_id: &str) -> Option<SessionCurrentState> {
            None
        }

        fn session_admitted(&self, _session_id: &str, _message_id: &str) -> bool {
            false
        }
    }

    fn make_user_message() -> session_message::User {
        session_message::User {
            id: session_message::ID::make("msg_1"),
            metadata: None,
            time: session_message::CreatedTime {
                created: DateTimeUtcFromMillis(1),
            },
            text: "initial prompt".to_owned(),
            files: None,
            agents: None,
            skills: None,
        }
    }

    async fn build_bundle(
        worktree_mode: &str,
        backend: Arc<MockBackend>,
    ) -> (
        NewSessionComposerBundle<MockMcpHost>,
        Arc<Mutex<TabsController>>,
        Arc<Mutex<Vec<AppToastOptions>>>,
    ) {
        let server_conn = ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_owned(),
            http: ServerHttpBase {
                url: "http://127.0.0.1:4096".to_owned(),
                password: None,
            },
            display_name: Some("Local".to_owned()),
            label: None,
        });
        let server_key = ServerConnection::key(&server_conn);
        let tabs = Arc::new(Mutex::new(TabsController::new()));
        let draft = tabs.lock().unwrap().new_draft(NewDraftInput {
            server: server_key.clone(),
            directory: "/repo".to_owned(),
            ..Default::default()
        });

        let model_info = Model {
            id: "claude-4".to_owned(),
            provider_id: "anthropic".to_owned(),
            name: "Claude 4".to_owned(),
            capabilities: ModelCapabilities {
                input: ModelModalities {
                    text: true,
                    image: true,
                    pdf: true,
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        };
        let provider = Provider {
            id: "anthropic".to_owned(),
            name: "Anthropic".to_owned(),
            models: BTreeMap::from([("claude-4".to_owned(), model_info)]),
            ..Default::default()
        };
        let providers = Arc::new(StubProviders { provider });
        let providers_for_models = Arc::clone(&providers);
        let models = ModelsProvider::new(ModelsProviderProps {
            directory: ModelsDirectory::Static(Some("/repo".to_owned())),
            connected_providers: Arc::new(move |_| providers_for_models.connected("/repo")),
            global_models: GlobalModels::new(ModelState::default()),
        })
        .controller()
        .clone();

        let intel = use_intelligence_settings(IntelligenceSettingsInput {
            scope: ServerScope::local(),
            connection_status: Arc::new(|| ServerConnectionStatus::Connected),
            fetch_status: Arc::new(|_| {
                Box::pin(async { Ok(json!({ "settings": { "enabled": false } })) })
            }),
        });
        intel.fetch().await;

        let configured_model = use_configured_model(UseConfiguredModelInput {
            directory: Arc::new(|| "/repo".to_owned()),
            connection_status: Arc::new(|| ServerConnectionStatus::Connected),
            intelligence: intel,
            data: Arc::new(StubConfigData),
        });

        let agent = Agent {
            name: "build".to_owned(),
            description: None,
            mode: AgentMode::Primary,
            native: Some(true),
            hidden: None,
            top_p: None,
            temperature: None,
            color: None,
            permission: Vec::new(),
            model: None,
            variant: None,
            prompt: None,
            options: BTreeMap::new(),
            steps: None,
        };
        let local_data = Arc::new(StubLocalData {
            agent,
            providers: Arc::clone(&providers),
        });
        let local = LocalProvider::new(LocalProviderProps {
            session_id: Arc::new(|| None),
            directory: Arc::new(|| "/repo".to_owned()),
            server_scope: ServerScope::local(),
            models: models.clone(),
            settings: SettingsModel::new(SettingsProviderProps::default()),
            configured_model: configured_model.clone(),
            data: local_data.clone(),
            event_source: None,
            persistence: None,
        })
        .controller()
        .clone();

        let prompt = ComposerPersistence::new(ComposerPersistenceProps {
            route: ComposerRouteContext {
                server_key_param: None,
                session_id: None,
                draft_id: Some(draft.draft_id.clone()),
                directory: "/repo".to_owned(),
            },
            server: server_key.clone(),
            scope: ServerScope::local(),
            tabs: Arc::clone(&tabs),
            host: None,
            on_cache_dispose: None,
        });

        let wt_owned = worktree_mode.to_owned();
        let wt_for_mcp = wt_owned.clone();
        let wt_for_proj = wt_owned.clone();
        let mcp = create_draft_mcp_controls(CreateDraftMcpControlsInput {
            draft_id: draft.draft_id.clone(),
            worktree: Arc::new(move || wt_for_mcp.clone()),
            server_key: server_key.clone(),
            location_directory: Arc::new(|| "/repo".to_owned()),
            tabs: Arc::clone(&tabs),
            host: Arc::new(MockMcpHost::default()),
            language: LanguageContext::default(),
            on_error_toast: Some(Arc::new(|_, _| {})),
        });

        let srv_for_list = server_conn.clone();
        let srv_for_curr = server_conn;
        let project_input = ComposerProjectControlsInput {
            draft_id: draft.draft_id.clone(),
            worktree: Arc::new(move || wt_for_proj.clone()),
            servers: Arc::new(move || vec![srv_for_list.clone()]),
            project_server: Arc::new(move || srv_for_curr.clone()),
            ensure_server_ctx: Arc::new(|_| Arc::new(StubProjectRegistry)),
            location: Arc::new(|| ComposerLocationSnapshot {
                directory: "/repo".to_owned(),
                project_id: Some("prj_1".to_owned()),
                location_ref: LocationRef {
                    directory: AbsolutePath::new("/repo"),
                    workspace_id: None,
                },
            }),
            update_draft: Arc::new(|_, _| {}),
            pick_directory: Arc::new(|_| {}),
        };

        let toasts = Arc::new(Mutex::new(Vec::<AppToastOptions>::new()));
        let toasts_cb = Arc::clone(&toasts);
        let draft_id_route = draft.draft_id.clone();

        let bundle = create_new_session_composer_adapter(CreateNewSessionComposerAdapterInput {
            draft_id: draft.draft_id,
            worktree: Arc::new(move || wt_owned.clone()),
            root: Arc::new(|| "/repo".to_owned()),
            branch: Arc::new(|| None),
            submitted: Arc::new(|| {}),
            mcp,
            prompt,
            state_target: create_memory_composer_state(Some("initial prompt")),
            local,
            models,
            configured_model,
            providers,
            agent_list: Arc::new(move |dir| local_data.agent_list(dir)),
            server_key,
            server_scope: ServerScope::local(),
            tabs: Arc::clone(&tabs),
            language: LanguageContext::default(),
            project_input,
            backend,
            current_route: Some(Arc::new(move || LayoutRoute::Draft {
                draft_id: draft_id_route.clone(),
            })),
            on_toast: Some(Arc::new(move |opts| {
                toasts_cb.lock().unwrap().push(opts);
            })),
            timeouts: Some(NewSessionPhaseTimeouts {
                worktree_ms: 500,
                mcp_ms: 500,
                create_ms: 500,
            }),
        });

        (bundle, tabs, toasts)
    }

    #[tokio::test]
    async fn starts_new_session_with_worktree_creation_applies_reasoning_and_promotes_tab() {
        let backend = Arc::new(MockBackend::default());
        let (bundle, tabs, toasts) = build_bundle("create", Arc::clone(&backend)).await;

        // Set a draft reasoning override so it must be applied before admitting the prompt.
        let snap = ComposerReasoningSnapshot::default();
        bundle
            .reasoning
            .lock()
            .unwrap()
            .set(&snap, ReasoningChoice::Dual);

        let target = bundle.adapter.state.clone();
        let submission = create_composer_submission(target.clone(), target.current(), Vec::new());
        let selection = ComposerSelection {
            agent: "build".to_owned(),
            model: ComposerModelKey {
                provider_id: "anthropic".to_owned(),
                model_id: "claude-4".to_owned(),
                connection: None,
            },
            variant: None,
        };

        let started = (bundle.adapter.start)(selection, submission.clone(), make_user_message())
            .await
            .expect("session should start");

        assert_eq!(started.session.directory, "/repo/.worktrees/wt-1");
        assert!(started.complete.is_some());
        assert!(toasts.lock().unwrap().is_empty());

        if let Some(complete) = started.complete {
            complete.await;
        }
        // Tab promoted from draft to session.
        assert!(matches!(tabs.lock().unwrap().store()[0], Tab::Session(_)));

        let events = backend.events.lock().unwrap().clone();
        assert_eq!(events[0], "worktree");
        assert!(events[1].starts_with("create:ses_"));
        assert!(events[2].contains("reasoning:") && events[2].contains("Dual"));
    }

    #[tokio::test]
    async fn rolls_back_pending_session_when_reasoning_override_fails() {
        let backend = Arc::new(MockBackend {
            fail_reasoning: Mutex::new(true),
            ..Default::default()
        });
        let (bundle, tabs, toasts) = build_bundle("create", Arc::clone(&backend)).await;
        let snap = ComposerReasoningSnapshot::default();
        bundle
            .reasoning
            .lock()
            .unwrap()
            .set(&snap, ReasoningChoice::Observe);

        let target = bundle.adapter.state.clone();
        let submission = create_composer_submission(target.clone(), target.current(), Vec::new());
        let selection = ComposerSelection {
            agent: "build".to_owned(),
            model: ComposerModelKey {
                provider_id: "anthropic".to_owned(),
                model_id: "claude-4".to_owned(),
                connection: None,
            },
            variant: None,
        };

        let started = (bundle.adapter.start)(selection, submission, make_user_message()).await;
        assert!(started.is_none());
        assert_eq!(toasts.lock().unwrap().len(), 1);
        // Draft tab restored with the newly created worktree path.
        assert!(matches!(
            &tabs.lock().unwrap().store()[0],
            Tab::Draft(d) if d.worktree.as_deref() == Some("/repo/.worktrees/wt-1")
        ));
    }

    #[tokio::test]
    async fn start_goal_reuses_created_session_across_retries_and_promotes_draft() {
        let backend = Arc::new(MockBackend {
            fail_goal_once: Mutex::new(true),
            ..Default::default()
        });
        let (bundle, tabs, _) = build_bundle("main", Arc::clone(&backend)).await;

        // First attempt creates session then fails in goal_start.
        let err = bundle.start_goal("Ship v2").await.unwrap_err();
        assert_eq!(err, "transient goal error");
        assert_eq!(backend.created_sessions.lock().unwrap().len(), 1);

        // Retry with the same workspace + selection reuses the created session without duplicating it.
        bundle.start_goal("Ship v2").await.unwrap();
        assert_eq!(backend.created_sessions.lock().unwrap().len(), 1);
        assert!(matches!(tabs.lock().unwrap().store()[0], Tab::Session(_)));
    }
}
