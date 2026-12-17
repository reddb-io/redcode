//! Interactive GPUI root view state, persistent workspace preferences, and async daemon bridge.

mod deep_link;
mod followups;
pub(crate) mod rich_context;
mod session_tabs;
mod thread_history;
mod session_selection;
#[cfg(all(test, target_os = "windows"))]
mod multi_session_bench;

use crate::composer::{
    ComposerCommentChip, ComposerMode, PromptHistory, ReasoningMode, cycle_primary_mode,
    strip_queue_prefix,
};
use crate::daemon::start_and_wait_local_daemon;
use crate::forms::FormDraft;
use crate::new_session::DraftWorkspaceTarget;
use crate::persistence::{DesktopPrefs, SavedServer, SshTarget, save_prefs_async};
use crate::workbench_deep::{DeliverySubtab, ReviewDiffMode};
use crate::state::{
    ActiveSessionData, AgentsView, ConnectionState, InspectorTab, Page, ProjectGroup,
    SettingsSection, SidebarMode, SseDebugEntry, TerminalEntry, apply_sse_event,
    group_sessions_by_project, session_display_title,
};
use crate::timeline_projection::{CanonicalTimeline, project_canonical_timeline};
use redcode_app::shell::commands::palette::{COMMON_COMMAND_IDS, COMMON_VIEW_COMMAND_IDS};
use redcode_app::util::connection_failure::{
    ConnectionFailureKind, FailureError, FailureInput, connection_failure,
};
use redcode_client::{
    AgentInfo, AutomationInfo, BranchInfo, CommandInfo, CredentialInfo, Endpoint, FormInfo,
    FsEntry, HarnessSnapshot, McpServerInfo, McpToolInfo, ModelInfo, ModelRef,
    PermissionReply, PermissionRequest, ProjectInfo, PromptAttachment, PromptDelivery,
    ProviderInfo, RedcodeClient, ReferenceInfo, SavedPermissionInfo, SessionInfo, SessionMessage,
    SkillInfo, WorkerInvitation, WorkerSnapshot, WorktreeInfo,
};
use serde_json::Value;
use reddb_design_system_gpui::app::{ApplicationWorkspace, SidebarRail};
use reddb_design_system_gpui::base::MenuAction;
use reddb_design_system_gpui::gpui::{
    component::{
        diff::{DiffFile, DiffLineRange, DiffState},
        input::{InputEvent, InputState, TextareaState},
    },
    *,
};
use reddb_design_system_gpui::{Appearance, Density, MotionLevel, Scheme};
use serde_json::json;
use std::cell::{Cell, RefCell};
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;

actions!(
    redcode_desktop,
    [
        SendPrompt,
        SendPromptAlternate,
        RefreshAll,
        InterruptSession,
        ReopenClosedTab,
        CloseActiveTab,
        NextTab,
        PrevTab,
        NavigateBack,
        NavigateForward,
        OpenProjectFolder,
        JumpTab1,
        JumpTab2,
        JumpTab3,
        JumpTab4,
        JumpTab5,
        JumpTab6,
        JumpTab7,
        JumpTab8,
        JumpTab9,
        PromptHistoryPrev,
        PromptHistoryNext,
        ToggleThreadSearch,
        EnterShellMode,
        ExitShellMode,
        CycleAgent,
        CycleAgentReverse,
        NewDraftSession,
        ToggleAutoApprove,
        ToggleSidebar,
        ToggleWorkbench,
        OpenSettings,
        AttachFiles,
        ZoomIn,
        ZoomOut,
        ZoomReset
    ]
);

#[derive(Clone, Debug)]
pub struct ToastNotice {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub tone: reddb_design_system_gpui::base::Tone,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContextMenuTarget {
    Tab(String),
    Session(String),
    Project(String),
}

pub struct AbortOnDrop(pub tokio::task::AbortHandle);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[derive(Clone, Debug, Default)]
pub struct SessionComposerDraft {
    pub text: String,
    pub selection: Option<std::ops::Range<usize>>,
    pub mode: ComposerMode,
    pub metadata: BTreeMap<String, (bool, Option<u64>)>,
    pub uploads: Vec<crate::composer_media::AttachmentUploadStatus>,
    pub attachments: Vec<PromptAttachment>,
    pub comments: Vec<ComposerCommentChip>,
    pub undo_stack: Vec<String>,
    pub redo_stack: Vec<String>,
    pub(crate) context: rich_context::ContextData,
    pub queue_edit: Option<(String, Box<SessionComposerDraft>)>,
    pub reasoning: Option<ReasoningMode>,
}

#[derive(Clone, Debug)]
pub struct ResourceSample {
    pub ts_ms: i64,
    pub host_mem_gib: Option<f64>,
    pub server_mem_gib: Option<f64>,
    pub cpu_pct: Option<f64>,
    pub desktop_mem_mib: f64,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct TimelineCacheKey {
    session_id: String,
    messages_len: usize,
    messages_fingerprint: u64,
    compaction_count: usize,
    timeline_detail: String,
    show_system_notices: bool,
    is_running: bool,
    now_bucket_sec: u64,
}

pub(crate) struct TimelineProjectionCache {
    key: TimelineCacheKey,
    projected: Arc<CanonicalTimeline>,
}

pub(crate) struct SidebarGroupsCache {
    sessions_fingerprint: u64,
    filter: String,
    groups: Arc<Vec<ProjectGroup>>,
}

fn compact_session_messages(messages: &mut [SessionMessage]) {
    const MAX_TOOL_STR_BYTES: usize = 12 * 1024;
    fn cap_str_in_value(val: &mut Value) {
        match val {
            Value::String(s) if s.len() > MAX_TOOL_STR_BYTES => {
                let mut end = MAX_TOOL_STR_BYTES;
                while end > 0 && !s.is_char_boundary(end) {
                    end -= 1;
                }
                s.truncate(end);
                s.push_str("\n… (truncated)");
                s.shrink_to_fit();
            }
            Value::Object(map) => {
                for v in map.values_mut() {
                    cap_str_in_value(v);
                }
            }
            Value::Array(arr) => {
                for v in arr.iter_mut() {
                    cap_str_in_value(v);
                }
            }
            _ => {}
        }
    }
    for msg in messages.iter_mut() {
        match msg {
            SessionMessage::Assistant { content, .. } => {
                for part in content.iter_mut() {
                    if let redcode_client::AssistantContent::Tool { state, .. } = part {
                        cap_str_in_value(state);
                    }
                }
            }
            SessionMessage::Shell {
                output: Some(out), ..
            } => cap_str_in_value(out),
            _ => {}
        }
    }
}

fn fingerprint_messages(messages: &[SessionMessage]) -> u64 {
    let mut h = DefaultHasher::new();
    messages.len().hash(&mut h);
    let tail_start = messages.len().saturating_sub(4);
    for msg in &messages[tail_start..] {
        match msg {
            SessionMessage::User { id, text, .. } => {
                0u8.hash(&mut h);
                id.hash(&mut h);
                text.len().hash(&mut h);
            }
            SessionMessage::Assistant {
                id,
                content,
                error,
                retry,
                time,
                ..
            } => {
                1u8.hash(&mut h);
                id.hash(&mut h);
                content.len().hash(&mut h);
                for part in content.iter().rev().take(3) {
                    match part {
                        redcode_client::AssistantContent::Text { text } => {
                            10u8.hash(&mut h);
                            text.len().hash(&mut h);
                        }
                        redcode_client::AssistantContent::Reasoning { text } => {
                            11u8.hash(&mut h);
                            text.len().hash(&mut h);
                        }
                        redcode_client::AssistantContent::Tool { id, state, .. } => {
                            12u8.hash(&mut h);
                            id.hash(&mut h);
                            state.get("status").and_then(Value::as_str).hash(&mut h);
                            state
                                .get("output")
                                .and_then(Value::as_str)
                                .map(str::len)
                                .hash(&mut h);
                        }
                        redcode_client::AssistantContent::Other => 13u8.hash(&mut h),
                    }
                }
                error.is_some().hash(&mut h);
                retry
                    .as_ref()
                    .and_then(|v| v.get("attempt").and_then(Value::as_u64))
                    .hash(&mut h);
                time.as_ref().and_then(|t| t.completed).hash(&mut h);
            }
            SessionMessage::System { id, text, .. } => {
                2u8.hash(&mut h);
                id.hash(&mut h);
                text.len().hash(&mut h);
            }
            SessionMessage::Synthetic { id, text, .. } => {
                3u8.hash(&mut h);
                id.hash(&mut h);
                text.len().hash(&mut h);
            }
            SessionMessage::Shell {
                id,
                status,
                output,
                ..
            } => {
                4u8.hash(&mut h);
                id.hash(&mut h);
                status.hash(&mut h);
                output
                    .as_ref()
                    .and_then(|v| v.get("output").and_then(Value::as_str))
                    .map(str::len)
                    .hash(&mut h);
            }
            SessionMessage::Compaction {
                id,
                status,
                summary,
                ..
            } => {
                5u8.hash(&mut h);
                id.hash(&mut h);
                status.hash(&mut h);
                summary.as_ref().map(String::len).hash(&mut h);
            }
            SessionMessage::AgentSwitched { id, agent, .. } => {
                6u8.hash(&mut h);
                id.hash(&mut h);
                agent.hash(&mut h);
            }
            SessionMessage::ModelSwitched { id, .. } => {
                7u8.hash(&mut h);
                id.hash(&mut h);
            }
            SessionMessage::LocationSwitched { id, .. } => {
                8u8.hash(&mut h);
                id.hash(&mut h);
            }
            SessionMessage::Skill { id, text, .. } => {
                9u8.hash(&mut h);
                id.hash(&mut h);
                text.len().hash(&mut h);
            }
            SessionMessage::Idle { id, outcome, .. } => {
                10u8.hash(&mut h);
                id.hash(&mut h);
                outcome.hash(&mut h);
            }
            SessionMessage::Other => 11u8.hash(&mut h),
        }
    }
    h.finish()
}

fn fingerprint_sessions(sessions: &[SessionInfo]) -> u64 {
    let mut h = DefaultHasher::new();
    sessions.len().hash(&mut h);
    for s in sessions {
        s.id.hash(&mut h);
        s.title.hash(&mut h);
        s.thread_group().hash(&mut h);
        s.location.directory.hash(&mut h);
        s.time.as_ref().and_then(|t| t.updated).hash(&mut h);
        s.time.as_ref().and_then(|t| t.archived).hash(&mut h);
    }
    h.finish()
}

pub struct RedcodeDesktop {
    pub skin: Appearance,
    pub runtime: Arc<Runtime>,
    pub client: RedcodeClient,
    pub workspace: ApplicationWorkspace,
    pub primary_rail: SidebarRail,
    pub rail_width: Pixels,
    pub inspector_divider: FocusHandle,
    pub terminal_focus: FocusHandle,
    pub shortcut_recorder_focus: FocusHandle,
    pub page: Page,
    pub sidebar_open: bool,
    pub sidebar_width: Pixels,
    pub sidebar_mode: SidebarMode,
    pub inspector_open: bool,
    pub inspector_width: Pixels,
    pub inspector_tab: InspectorTab,
    pub open_inspector_tabs: Vec<InspectorTab>,
    pub workbench_launcher_open: bool,
    pub workbench_expanded: bool,
    pub workbench_split_open: bool,
    pub workbench_bottom_tab: InspectorTab,
    pub creator_subtab: usize,
    pub agents_view: AgentsView,
    pub settings_section: SettingsSection,
    pub open_tabs: Vec<String>,
    pub closed_tabs: Vec<String>,
    pub nav_history: Vec<String>,
    pub nav_cursor: Option<usize>,
    pub collapsed_projects: BTreeSet<String>,
    pub expanded_projects: BTreeSet<String>,
    pub expanded_work: BTreeSet<String>,
    pub active_sessions: BTreeSet<String>,
    pub attention_sessions: BTreeSet<String>,
    pub auto_approve: bool,
    pub show_system_notices: bool,
    pub send_on_enter: bool,
    pub notifications_enabled: bool,
    pub sound_enabled: bool,
    pub notify_agent: bool,
    pub notify_permissions: bool,
    pub notify_errors: bool,
    pub conversation_width: String,
    pub ssh_targets: Vec<SshTarget>,
    pub toast_queue: VecDeque<ToastNotice>,
    pub next_toast_id: u64,
    pub context_menu: Option<(ContextMenuTarget, Point<Pixels>)>,
    pub model_focus_pending: bool,
    pub model_picker_open: bool,
    pub model_picker_input: Entity<InputState>,
    pub catalog_search: Entity<InputState>,
    pub model_page_index: usize,
    pub model_cursor: usize,
    pub model_scroll: ScrollHandle,
    pub cli_setup: Option<crate::cli_agents::CliSetup>,
    pub cli_login: Option<(String, Value)>,
    pub cli_poll: Option<AbortOnDrop>,
    pub fork_dialog_open: bool,
    pub last_voice_wav_b64: Option<String>,
    pub voice_enabled: bool,
    pub timeline_detail: String,
    pub disabled_extensions: BTreeSet<String>,
    pub saved_servers: Vec<SavedServer>,
    pub custom_shortcuts: BTreeMap<String, String>,
    pub recording_shortcut_id: Option<String>,
    pub todos_expanded: bool,
    pub goal_dialog_open: bool,
    pub thread_search_open: bool,
    pub thread_search_match_index: usize,
    pub delivery_mode: PromptDelivery,
    pub composer_mode: ComposerMode,
    pub composer_attachments: Vec<PromptAttachment>,
    pub attachment_meta: BTreeMap<String, (bool, Option<u64>)>,
    pub(crate) attachment_previews: std::cell::RefCell<BTreeMap<u64, Option<std::sync::Arc<reddb_design_system_gpui::gpui::Image>>>>,
    pub composer_comments: Vec<ComposerCommentChip>,
    pub(crate) composer_context: rich_context::ContextData,
    pub queue_edit: Option<(String, Box<SessionComposerDraft>)>,
    pub queue_pending: std::collections::BTreeSet<String>,
    pub prompt_history: PromptHistory,
    pub shell_history: PromptHistory,
    pub agent_models: BTreeMap<String, ModelRef>,
    pub favorite_models: BTreeSet<String>,
    pub recent_models: Vec<String>,
    pub recent_files: Vec<String>,
    pub references: Vec<ReferenceInfo>,
    pub reasoning_mode: ReasoningMode,
    pub intelligence_status: Option<Value>,
    pub intelligence_history: Option<Value>,
    pub intelligence_dialog_open: bool,
    pub draft_directory: Option<String>,
    pub draft_workspace: DraftWorkspaceTarget,
    pub draft_branch: Option<String>,
    pub draft_branches: Vec<BranchInfo>,
    pub draft_agent: String,
    pub draft_model: Option<ModelRef>,
    pub preparing_worktree: bool,
    pub timeline_list_state: ListState,
    pub timeline_scrolled_up: Arc<AtomicBool>,
    pub sidebar_scroll_handle: UniformListScrollHandle,
    pub terminal_scroll_handle: UniformListScrollHandle,
    pub review_diff_state: Entity<DiffState>,
    pub review_diff_fingerprint: Cell<u64>,
    pub review_diff_had_secret: Cell<bool>,
    pub review_pending_range: Option<DiffLineRange>,
    pub review_source: Option<crate::review_source::Source>,
    pub review_drafts: crate::review_source::Drafts,
    pub editor_workspace: crate::review_source::workspace::Workspace,
    pub review_epoch: u64,
    pub review_soft_wrap: bool,
    pub titlebar_view: Entity<crate::views_sub::TitleBarView>,
    pub sidebar_view: Entity<crate::views_sub::SidebarView>,
    pub thread_view: Entity<crate::views_sub::ThreadTimelineView>,
    pub thread_list_view: Entity<crate::views_sub::ThreadListView>,
    pub jump_to_latest_view: Entity<crate::views_sub::JumpToLatestView>,
    pub composer_view: Entity<crate::views_sub::ComposerView>,
    pub workbench_view: Entity<crate::views_sub::WorkbenchView>,
    pub(crate) timeline_list_key: RefCell<Option<(String, usize, String)>>,
    pub(crate) timeline_cache: RefCell<Option<TimelineProjectionCache>>,
    pub(crate) sidebar_groups_cache: RefCell<Option<SidebarGroupsCache>>,
    pub timeline_pinned_bottom: bool,
    pub palette_open: bool,
    pub settings_modal_open: bool,
    pub popup_selected_index: usize,
    pub popup_dismissed_text: Option<String>,
    pub starting_daemon: bool,
    pub auto_spawn_attempted: bool,
    pub(crate) pending_link: Option<redcode_desktop_link::Link>,
    pub auto_spawn_daemon: bool,
    pub quit_daemon_on_exit: bool,
    pub pinned_sessions: BTreeSet<String>,
    pub pending_delete_session_id: Option<String>,
    pub window_width: Option<f32>,
    pub window_height: Option<f32>,
    pub connection: ConnectionState,
    pub sse_connected: bool,
    pub sse_seq: u64,
    pub sse_debug_log: VecDeque<SseDebugEntry>,
    pub status_banner: Option<String>,
    pub sessions: Vec<SessionInfo>,
    pub agents: Vec<AgentInfo>,
    pub models: Vec<ModelInfo>,
    pub commands: Vec<CommandInfo>,
    pub skills: Vec<SkillInfo>,
    pub project_files: Vec<FsEntry>,
    pub catalog_directory: Option<String>,
    pub selected_session_id: Option<String>,
    pub renaming_session_id: Option<String>,
    pub editing_group: bool,
    pub goal_epoch: u64,
    title_refresh_pending: bool,
    pub detached: bool,
    pub active_session: ActiveSessionData,
    pub form_drafts: BTreeMap<String, FormDraft>,
    pub workers: Option<WorkerSnapshot>,
    pub harnesses: Option<HarnessSnapshot>,
    pub latest_invite: Option<WorkerInvitation>,
    // M6 & M7 daemon data caches
    pub automations: Vec<AutomationInfo>,
    pub global_forms: Vec<FormInfo>,
    pub global_permissions: Vec<PermissionRequest>,
    pub session_stats: Option<Value>,
    pub project_envs: Option<Value>,
    pub worker_envs: Option<Value>,
    pub worktrees: Vec<WorktreeInfo>,
    pub host_resources: Option<Value>,
    pub memory_snapshot: Option<Value>,
    pub memory_captures: Option<Vec<Value>>,
    pub(crate) workspace_ui: crate::agents_hub::workspaces::State,
    pub task_graph: Option<Value>,
    pub providers: Vec<ProviderInfo>,
    pub integrations: Option<Value>,
    pub mcp_servers: Vec<McpServerInfo>,
    pub mcp_tools: Vec<McpToolInfo>,
    pub projects: Vec<ProjectInfo>,
    pub lsp_status: Option<Value>,
    pub saved_permissions: Vec<SavedPermissionInfo>,
    pub host_tools: crate::host_tools::Tools,
    pub credentials: Vec<CredentialInfo>,
    pub usage_reporter: Option<crate::usage_reporting::Snapshot>,
    pub(crate) reporting_busy: bool,
    pub(crate) reporting_request: u64,
    pub(crate) reporting_message: Option<&'static str>,
    pub server_config: Option<Value>,
    pub system_info: Option<Value>,
    pub websearch_result: Option<Value>,
    // Inputs
    pub composer_input: Entity<TextareaState>,
    pub _input_subs: Vec<Subscription>,
    pub rename_input: Entity<InputState>,
    pub session_filter_input: Entity<InputState>,
    pub thread_search_input: Entity<InputState>,
    pub settings_search_input: Entity<InputState>,
    pub goal_input: Entity<InputState>,
    pub review_comment_input: Entity<InputState>,
    pub pty_input: Entity<InputState>,
    pub btw_input: Entity<InputState>,
    pub websearch_input: Entity<InputState>,
    pub terminal_cmd_input: Entity<InputState>,
    pub new_session_dir_input: Entity<InputState>,
    pub server_url_input: Entity<InputState>,
    pub server_label_input: Entity<InputState>,
    pub server_password_input: Entity<InputState>,
    pub invite_id_input: Entity<InputState>,
    pub invite_tags_input: Entity<InputState>,
    pub automation_name_input: Entity<InputState>,
    pub automation_schedule_input: Entity<InputState>,
    pub automation_prompt_input: Entity<InputState>,
    pub(crate) agent_ops: crate::agents_hub::fleet::State,
    pub(crate) batch_ui: crate::agents_hub::batches::State,
    pub(crate) plan_ui: crate::agents_hub::plans::State,
    pub(crate) batch_text: Entity<InputState>,
    pub(crate) schedule_extra: [Entity<InputState>;3],
    pub worktree_name_input: Entity<InputState>,
    pub outputs_card_expanded: bool,
    pub minimized_forms: BTreeSet<String>,
    pub websearch_providers: Vec<redcode_client::WebSearchProviderInfo>,
    // Wave 3 Home & Deep Workbench state
    pub home_project_scope: Option<String>,
    pub home_drilldown: Option<String>,
    pub home_period: &'static str,
    pub home_activity_expanded: bool,
    pub home_show_archived: bool,
    pub home_search_results: Vec<SessionInfo>,
    pub home_search_failed: bool,
    pub home_search_request: Option<AbortOnDrop>,
    home_search_epoch: u64,
    pub archived_sessions: Vec<SessionInfo>,
    pub home_visible_per_bucket: usize,
    pub home_worktree_filter: Option<String>,
    pub server_performance: Option<Value>,
    pub resource_history: VecDeque<ResourceSample>,
    pub desktop_rss_bytes: u64,
    pub home_telemetry_task: Option<Task<()>>,
    pub session_drafts: BTreeMap<String, SessionComposerDraft>,
    pub(crate) tab_memory: session_tabs::TabMemory,
    pub(crate) selection: session_selection::SessionSelection,
    pub composer_undo_stack: Vec<String>,
    pub composer_redo_stack: Vec<String>,
    pub composer_last_snapshot: String,
    pub keep_awake: crate::keep_awake::KeepAwakeGuard,
    pub selectable_message_id: Option<String>,
    pub selectable_message_input: Entity<TextareaState>,
    pub mention_search_task: Option<Task<()>>,
    pub last_mention_query: String,
    pub delivery_subtab: DeliverySubtab,
    pub review_diff_mode: ReviewDiffMode,
    pub review_split_mode: bool,
    pub workspace_hooks: Option<Value>,
    pub session_automations: Vec<AutomationInfo>,
    pub server_plugins: Vec<redcode_client::PluginInfo>,
    pub debug_bar_open: bool,
    pub file_tree_changes_only: bool,
    // Wave 10 — Deep Workbench, Extensions & Agents Hub state
    pub review_tree_open: bool,
    pub review_filter_input: Entity<InputState>,
    pub editing_review_comment_id: Option<String>,
    pub pty_cols: u16,
    pub pty_rows: u16,
    pub pty_rename_input: Entity<InputState>,
    pub renaming_pty_id: Option<String>,
    pub file_search_input: Entity<InputState>,
    pub file_search_results: Vec<FsEntry>,
    pub open_file_tabs: Vec<String>,
    pub vcs_file_statuses: BTreeMap<String, String>,
    pub file_preview_source_mode: bool,
    pub exec_graph_raw_open: bool,
    pub browser_url_input: Entity<InputState>,
    pub browser_tabs: redcode_client::browser_tabs::Tabs,
    pub browser_origin: Page,
    pub browser_last: usize,
    pub browser_history: Vec<String>,
    pub browser_history_cursor: Option<usize>,
    pub browser_note_input: Entity<InputState>,
    pub design_viewport: &'static str,
    pub design_zoom: &'static str,
    pub office_selected_file: Option<String>,
    pub office_preview_content: Option<String>,
    pub ssh_label_input: Entity<InputState>,
    pub ssh_host_input: Entity<InputState>,
    pub ssh_user_input: Entity<InputState>,
    pub ssh_port_input: Entity<InputState>,
    pub updater_notes_open: bool,
    pub updater_check_status: Option<String>,
    pub fleet_search_input: Entity<InputState>,
    pub fleet_attention_only: bool,
    pub fleet_steer_input: Entity<InputState>,
    pub fleet_steer_session_id: Option<String>,
    pub harness_inspected_run: Option<(String, Value)>,
    pub harness_control: crate::harness_control::Control,
    pub harness_server_search: Entity<InputState>,
    pub harness_run_search: Entity<InputState>,
    pub harness_shared_input: Entity<InputState>,
    pub terminal_search_input: Entity<InputState>,
    pub file_quote_range: Entity<InputState>,
    pub harness_followup_input: Entity<InputState>,
    pub harness_model_input: Entity<InputState>,
    pub harness_perm_mode: &'static str,
    pub worktree_inspect_result: Option<(String, Value)>,
    pub worktree_checkpoint_msg: Entity<InputState>,
    pub workers_attention_items: Option<Value>,
    pub(crate) inbox_drafts: BTreeMap<String, crate::agents_hub::inbox::AnswerDraft>,
    pub(crate) inbox_request: u64,
    pub(crate) usage_request: u64,
    pub(crate) usage_days: u32,
    pub(crate) usage_page: usize,
    pub(crate) usage_history: Option<Value>,
    pub(crate) history_squares: bool,
    // Wave 11 — Deep Settings forms & provider controls
    pub usage_url_input: Entity<InputState>,
    pub usage_queue_input: Entity<InputState>,
    pub usage_secret_input: Entity<InputState>,
    pub usage_transport: &'static str,
    pub usage_enabled_draft: bool,
    pub mcp_name_input: Entity<InputState>,
    pub mcp_cmd_or_url_input: Entity<InputState>,
    pub mcp_transport: &'static str,
    pub provider_search: Entity<InputState>,
    pub provider_setup: crate::provider_setup::ProviderSetup,
    pub cred_rename_input: Entity<InputState>,
    pub renaming_cred_id: Option<String>,
    pub project_rename_input: Entity<InputState>,
    pub renaming_project_id: Option<String>,
    pub relay_url_input: Entity<InputState>,
    pub shortcuts_filter_input: Entity<InputState>,
    pub(crate) evaluator_setup: crate::evaluator_setup::State,
    pub evaluator_search: Entity<InputState>,
    // Waves 4 & 5 state
    pub active_auth_attempt: Option<Value>,
    pub auth_attempt_meta: Option<(String, String, bool)>,
    pub auth_poll_task: Option<AbortOnDrop>,
    pub oauth_code_input: Entity<InputState>,
    pub voice_state: crate::voice::VoiceCaptureState,
    pub voice_recorder: Option<crate::voice::VoiceRecorderHandle>,
    pub voice_tick_task: Option<AbortOnDrop>,
    pub composer_drag_over: bool,
    pub uploading_attachments: Vec<crate::composer_media::AttachmentUploadStatus>,
    pub upload_abort_handles: BTreeMap<String, tokio::task::AbortHandle>,
    pub wsl_distros: Vec<String>,
    pub vault_secret_input: Entity<InputState>,
    pub generation: u64,
    pub sse_task: Option<Task<()>>,
    elapsed_tick_task: Option<AbortOnDrop>,
    persist_prefs_task: Option<AbortOnDrop>,
}

impl RedcodeDesktop {
    pub fn new(
        skin: Appearance,
        runtime: Arc<Runtime>,
        endpoint: Endpoint,
        mut prefs: DesktopPrefs,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        prefs.select_tab_scope(&endpoint.url);
        cx.observe_window_activation(window, |app, window, cx| {
            if !window.is_window_active() && app.tab_memory.recent.cancel() {
                cx.notify();
            }
        })
        .detach();
        let initial_url = endpoint.url.clone();
        let initial_password = endpoint.password.clone().unwrap_or_default();
        let default_dir = std::env::current_dir()
            .ok()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| ".".into());

        let send_on_enter = prefs.send_on_enter;
        let composer_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 8)
                .soft_wrap(true)
                .submit_on_enter(send_on_enter)
                .placeholder("Ask anything, @ to mention, / for actions")
        });
        let rename_input = cx.new(|cx| InputState::new(window, cx).placeholder("Session title"));
        let session_filter_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Filter sessions")
        });
        let thread_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search in conversation…"));
        let settings_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search settings…"));
        let goal_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Describe the autonomous /goal objective…")
        });
        let review_comment_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Add a review note for the selected file…")
        });
        let pty_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Send input to interactive PTY (Enter)…")
        });
        let btw_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Ask a quick side question without derailing…")
        });
        let websearch_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search the web via daemon…"));
        let harness_server_search = cx.new(|cx| InputState::new(window, cx).placeholder("Search connected MCP servers"));
        let harness_run_search = cx.new(|cx| InputState::new(window, cx).placeholder("Search by project, agent, model or ID"));
        let harness_shared_input = cx.new(|cx| InputState::new(window, cx).placeholder("Shared instruction"));
        let terminal_search_input = cx.new(|cx| InputState::new(window, cx).placeholder("Find in terminal output"));
        let file_quote_range = cx.new(|cx| InputState::new(window, cx).placeholder("Line or range, e.g. 4-12"));
        let terminal_cmd_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Run shell command (e.g. git status, cargo test)")
        });
        let new_session_dir_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(default_dir)
                .placeholder("Project directory path")
        });
        let server_url_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(initial_url.clone())
                .placeholder("http://127.0.0.1:35555")
        });
        let server_label_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("Home Server")
                .placeholder("Server label (e.g. Home K8s)")
        });
        let server_password_input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .default_value(initial_password)
                .placeholder("Optional server password")
        });
        let invite_id_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("rpi-worker-1")
                .placeholder("Worker ID (e.g. rpi-01)")
        });
        let invite_tags_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("k8s,arm64")
                .placeholder("Comma-separated tags (e.g. k8s,arm64)")
        });
        let automation_name_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Automation name (e.g. PR Reviewer)")
        });
        let automation_schedule_input = cx.new(|cx| InputState::new(window, cx).default_value("15"));
        let schedule_extra=["","", "Optional process name"].map(|hint|cx.new(|cx|InputState::new(window,cx).placeholder(hint)));
        let automation_prompt_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Prompt to execute on schedule…")
        });
        let worktree_name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("New worktree branch/name"));
        let vault_secret_input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("Enter secret value (cleared immediately after send)…")
        });
        let oauth_code_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Paste authorization code or callback token…")
        });
        let selectable_message_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 18)
                .placeholder("Select text to copy…")
        });
        let model_picker_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Filter models by name or provider…")
        });
        let catalog_search = cx.new(|cx| InputState::new(window, cx).placeholder("Search by model or provider…"));
        let review_filter_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Filter changed files…"));
        let pty_rename_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Rename PTY tab…"));
        let file_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Fuzzy search files (Enter)…"));
        let browser_url_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(initial_url.clone())
                .placeholder("https://localhost:3000")
        });
        let browser_note_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Add page note or bug report to composer…")
        });
        let ssh_label_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Label (e.g. Prod Box)"));
        let ssh_host_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Host / IP (e.g. 10.0.0.5)"));
        let ssh_user_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("root")
                .placeholder("SSH user")
        });
        let ssh_port_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("22")
                .placeholder("22")
        });
        let fleet_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search sessions by title, project, or agent…")
        });
        let fleet_steer_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Send steer / queue prompt to session…")
        });
        let harness_followup_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Follow-up prompt for inspected harness run…")
        });
        let harness_model_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Optional model override (e.g. claude-sonnet-4)")
        });
        let worktree_checkpoint_msg = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("checkpoint")
                .placeholder("Checkpoint commit message…")
        });
        let usage_url_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("https://telemetry.example.com/usage")
        });
        let usage_queue_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(crate::usage_reporting::DEFAULT_QUEUE)
                .placeholder("Queue / table name")
        });
        let usage_secret_input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("Bearer secret / signing key")
        });
        let mcp_name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Server name (e.g. github)"));
        let mcp_cmd_or_url_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Command (`npx -y ...`) or SSE/HTTP URL")
        });
        let provider_search =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search providers and accounts…"));
        let evaluator_search =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search evaluator models…"));
        let cred_rename_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("New credential label…"));
        let project_rename_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("New project name…"));
        let relay_url_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("https://relay.redcode.dev")
                .placeholder("HTTPS relay URL")
        });
        let shortcuts_filter_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search keyboard shortcuts…")
        });

        let _input_subs = vec![
            cx.subscribe_in(&composer_input, window, |app, _, event: &InputEvent, window, cx| {
                match event {
                    InputEvent::Change => {
                        let val = app.composer_input.read(cx).value().to_string();
                        app.record_composer_snapshot(&val);
                        if matches!(app.page, Page::Threads | Page::NewSession) && !app.detached {
                            app.persist_prefs();
                        }
                        // Typing `!` alone in normal mode enters Shell mode and clears `!`.
                        if app.queue_edit.is_none() && app.composer_mode == ComposerMode::Normal && val == "!" {
                            app.composer_mode = ComposerMode::Shell;
                            app.set_composer_text_and_focus(String::new(), window, cx);
                            app.popup_selected_index = 0;
                            app.popup_dismissed_text = None;
                        } else {
                            app.popup_selected_index = 0;
                            if app.popup_dismissed_text.as_deref() != Some(val.as_str()) {
                                app.popup_dismissed_text = None;
                            }
                            if let Some(crate::composer::ComposerPopup::Mentions { query, .. }) =
                                crate::composer::detect_composer_popup_at_cursor(
                                    &val,
                                    val.len(),
                                    app.composer_mode,
                                )
                                && !query.is_empty()
                                && app.last_mention_query != query
                            {
                                app.query_mentions_from_server(query, window, cx);
                            }
                        }
                        if app.page == Page::NewSession {
                            cx.notify();
                        } else {
                            app.notify_composer(cx);
                        }
                    }
                    InputEvent::PressEnter { secondary, shift } if !*shift => {
                        if app.accept_active_composer_popup(window, cx) {
                            return;
                        }
                        if *secondary || app.send_on_enter {
                            if app.page == Page::NewSession {
                                app.submit_new_session_draft(window, cx);
                            } else {
                                let is_running = app
                                    .selected_session_id
                                    .as_deref()
                                    .is_some_and(|id| app.active_sessions.contains(id));
                                let alternate = *secondary && app.send_on_enter && (is_running || app.queue_edit.is_some());
                                app.send_prompt_with_alternate(alternate, window, cx);
                            }
                        }
                    }
                    InputEvent::Focus | InputEvent::Blur => {
                        if app.page == Page::NewSession {
                            cx.notify();
                        } else {
                            app.notify_composer(cx);
                        }
                    }
                    _ => {}
                }
            }),
            cx.subscribe_in(&session_filter_input, window, |app, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    app.selection.filter_changed();
                    app.notify_sidebar(cx);
                    if app.selection.delegates { return }
                    app.search_home_history(window, cx);
                    if app.page == Page::Home {
                        cx.notify();
                    }
                }
            }),
            cx.subscribe_in(&thread_search_input, window, |app, _, event: &InputEvent, _, cx| {
                match event {
                    InputEvent::Change => {
                        app.thread_search_match_index = 0;
                        app.notify_thread(cx);
                    }
                    InputEvent::PressEnter { .. } => {
                        let total = app.count_thread_search_matches(cx);
                        app.step_thread_search(1, total, cx);
                    }
                    _ => {}
                }
            }),
            cx.subscribe_in(&settings_search_input, window, |_, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&evaluator_search, window, |app, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    app.evaluator_setup.page = 0;
                    cx.notify();
                }
            }),
            cx.subscribe_in(&provider_search, window, |app, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    app.provider_setup.page = 0;
                    cx.notify();
                }
            }),
            cx.subscribe_in(&catalog_search, window, |app,_,event:&InputEvent,_,cx|{
                if matches!(event,InputEvent::Change){app.model_page_index=0;cx.notify();}
            }),
            cx.subscribe_in(&model_picker_input, window, |app, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) && app.model_picker_open {
                    app.model_cursor = 0;
                    app.model_scroll.scroll_to_item(0);
                    cx.notify();
                }
            }),
            cx.subscribe_in(&review_filter_input, window, |app, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    app.notify_workbench(cx);
                }
            }),
            cx.subscribe_in(&file_search_input, window, |app, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    app.search_workspace_files_action(window, cx);
                }
            }),
            cx.subscribe_in(&fleet_search_input, window, |app, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) && app.page == Page::Harnesses {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&shortcuts_filter_input, window, |_, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&rename_input, window, |app, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    app.commit_rename_session(window, cx);
                }
            }),
            cx.subscribe_in(&pty_input, window, |app, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    app.send_active_pty_line(window, cx);
                }
            }),
            cx.subscribe_in(&terminal_search_input, window, |_, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) { cx.notify(); }
            }),
            cx.subscribe_in(&harness_shared_input, window, |_, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) { cx.notify(); }
            }),
            cx.subscribe_in(&harness_run_search, window, |app, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    app.harness_control.page_size = 0;
                    cx.notify();
                }
            }),
            cx.subscribe_in(&harness_server_search, window, |_, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) { cx.notify(); }
            }),
            cx.subscribe_in(&terminal_cmd_input, window, |app, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    app.run_terminal_command(window, cx);
                }
            }),
            cx.subscribe_in(&btw_input, window, |app, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    app.send_btw_prompt(window, cx);
                }
            }),
            cx.subscribe_in(&websearch_input, window, |app, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    app.run_websearch_action(window, cx);
                }
            }),
            cx.subscribe_in(&goal_input, window, |app, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    app.start_session_goal(window, cx);
                }
            }),
            cx.subscribe_in(&review_comment_input, window, |app, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. })
                    && let Some(file) = app
                        .review_pending_range
                        .as_ref()
                        .map(|r| r.path().to_string())
                        .or_else(|| app.active_session.selected_diff_file.clone())
                        .or_else(|| app.active_session.diffs.first().map(|d| d.file.clone()))
                {
                    app.add_review_comment(file, window, cx);
                }
            }),
        ];

        let open_inspector_tabs: Vec<InspectorTab> = {
            let parsed: Vec<InspectorTab> = prefs
                .open_inspector_tabs
                .iter()
                .filter_map(|id| InspectorTab::from_id(id))
                .collect();
            let legacy_default = [
                InspectorTab::Review,
                InspectorTab::Terminal,
                InspectorTab::File,
                InspectorTab::Context,
                InspectorTab::Execution,
            ];
            if parsed.is_empty() || parsed.as_slice() == legacy_default {
                vec![InspectorTab::Review]
            } else {
                parsed
            }
        };

        let diff_palette = crate::syntax::SyntaxPalette::from_appearance(&skin);
        let timeline_list_state = ListState::new(0, ListAlignment::Top, px(400.));
        timeline_list_state.set_follow_mode(FollowMode::Tail);
        let timeline_scrolled_up = Arc::new(AtomicBool::new(false));
        let review_diff_state = cx.new(|cx| {
            DiffState::new(Vec::<DiffFile>::new(), cx)
                .with_context_lines(Some(3))
                .with_expansion_lines(20)
                .with_syntax_highlighter(move |lang, text| {
                    crate::syntax::highlight_source(lang, text, diff_palette)
                })
        });
        let workspace = ApplicationWorkspace::new("redcode-workspace", "Redcode", "Sessions", cx);
        let desktop_handle = cx.entity();
        let titlebar_view =
            cx.new(|cx| crate::views_sub::TitleBarView::new(desktop_handle.clone(), cx));
        let sidebar_view =
            cx.new(|cx| crate::views_sub::SidebarView::new(desktop_handle.clone(), cx));
        let thread_view =
            cx.new(|cx| crate::views_sub::ThreadTimelineView::new(desktop_handle.clone(), cx));
        let thread_list_view =
            cx.new(|cx| crate::views_sub::ThreadListView::new(desktop_handle.clone(), cx));
        let jump_to_latest_view = cx.new(|_| {
            crate::views_sub::JumpToLatestView::new(desktop_handle.downgrade())
        });
        {
            let scrolled_flag = Arc::clone(&timeline_scrolled_up);
            let weak_jump = jump_to_latest_view.downgrade();
            let desktop = desktop_handle.downgrade();
            timeline_list_state.set_scroll_handler(move |ev, window, cx| {
                // Never borrow `timeline_list_state` inside its own scroll handler (list holds
                // `borrow_mut()` while invoking the callback).
                let now_scrolled_up =
                    ev.count > 0 && !ev.is_following_tail && ev.visible_range.end < ev.count;
                if !ev.is_following_tail && ev.visible_range.start <= 1 {
                    let desktop = desktop.clone();
                    window.defer(cx, move |window, cx| {
                        let _ = desktop.update(cx, |app, cx| app.load_older_messages(window, cx));
                    });
                }
                if scrolled_flag.swap(now_scrolled_up, Ordering::Relaxed) != now_scrolled_up {
                    let weak_jump = weak_jump.clone();
                    cx.defer(move |cx| {
                        let _ = weak_jump.update(cx, |v, cx| v.set_scrolled_up(now_scrolled_up, cx));
                    });
                }
            });
        }
        let composer_view =
            cx.new(|cx| crate::views_sub::ComposerView::new(desktop_handle.clone(), cx));
        let workbench_view = cx.new(|cx| crate::views_sub::WorkbenchView::new(desktop_handle, cx));

        let mut app = Self {
            skin,
            runtime,
            client: RedcodeClient::new(endpoint.clone()),
            workspace,
            // Request the kit's intrinsic minimum. Keep roving focus and scroll across frames.
            primary_rail: SidebarRail::new("redcode-primary-rail", "Navigation", px(0.)),
            rail_width: px(0.),
            inspector_divider: cx.focus_handle(),
            terminal_focus: cx.focus_handle(),
            shortcut_recorder_focus: cx.focus_handle(),
            page: if prefs.selected_session_id.is_some() {
                Page::Threads
            } else {
                Page::Home
            },
            sidebar_open: prefs.sidebar_open,
            sidebar_width: px(prefs.sidebar_width.clamp(
                crate::persistence::SIDEBAR_MIN_WIDTH,
                crate::persistence::SIDEBAR_MAX_WIDTH,
            )),
            sidebar_mode: SidebarMode::ByProject,
            inspector_open: prefs.inspector_open,
            inspector_width: px(prefs.inspector_width.clamp(300.0, 760.0)),
            inspector_tab: prefs.parsed_inspector_tab(),
            open_inspector_tabs,
            workbench_launcher_open: false,
            workbench_expanded: prefs.inspector_width >= 640.0,
            workbench_split_open: false,
            workbench_bottom_tab: InspectorTab::Terminal,
            creator_subtab: 0,
            agents_view: AgentsView::Sessions,
            settings_section: SettingsSection::General,
            open_tabs: prefs.open_tabs,
            closed_tabs: Vec::new(),
            nav_history: Vec::new(),
            nav_cursor: None,
            collapsed_projects: BTreeSet::new(),
            expanded_projects: BTreeSet::new(),
            expanded_work: BTreeSet::new(),
            active_sessions: BTreeSet::new(),
            attention_sessions: BTreeSet::new(),
            auto_approve: prefs.auto_approve,
            show_system_notices: prefs.show_system_notices,
            send_on_enter: prefs.send_on_enter,
            notifications_enabled: prefs.notifications_enabled,
            sound_enabled: prefs.sound_enabled,
            notify_agent: prefs.notify_agent,
            notify_permissions: prefs.notify_permissions,
            notify_errors: prefs.notify_errors,
            conversation_width: prefs.conversation_width,
            ssh_targets: prefs.ssh_targets,
            toast_queue: VecDeque::new(),
            next_toast_id: 1,
            context_menu: None,
            model_focus_pending: false,
            model_picker_open: false,
            model_picker_input,
            catalog_search,
            model_page_index: 0,
            model_cursor: 0,
            model_scroll: ScrollHandle::new(),
            cli_setup: None,
            cli_login: None,
            cli_poll: None,
            fork_dialog_open: false,
            last_voice_wav_b64: None,
            voice_enabled: prefs.voice_enabled,
            timeline_detail: prefs.timeline_detail,
            disabled_extensions: prefs.disabled_extensions.into_iter().collect(),
            saved_servers: prefs.saved_servers,
            custom_shortcuts: prefs.custom_shortcuts,
            recording_shortcut_id: None,
            todos_expanded: false,
            goal_dialog_open: false,
            thread_search_open: false,
            thread_search_match_index: 0,
            delivery_mode: if prefs.follow_up_queue {PromptDelivery::Queue} else {PromptDelivery::Steer},
            composer_mode: ComposerMode::Normal,
            composer_attachments: Vec::new(),
            attachment_meta: BTreeMap::new(),
            attachment_previews: Default::default(),
            composer_comments: Vec::new(),
            composer_context: Default::default(),
            queue_edit: None,
            queue_pending: Default::default(),
            prompt_history: PromptHistory::default(),
            shell_history: PromptHistory::default(),
            agent_models: prefs.agent_models,
            favorite_models: prefs.favorite_models.into_iter().collect(),
            recent_models: prefs.recent_models,
            recent_files: Vec::new(),
            references: Vec::new(),
            reasoning_mode: ReasoningMode::Default,
            intelligence_status: None,
            intelligence_history: None,
            intelligence_dialog_open: false,
            draft_directory: prefs.new_draft.as_ref().and_then(|(dir,_)|dir.clone()),
            draft_workspace: DraftWorkspaceTarget::Local,
            draft_branch: None,
            draft_branches: Vec::new(),
            draft_agent: "build".into(),
            draft_model: None,
            preparing_worktree: false,
            timeline_list_state,
            timeline_scrolled_up,
            sidebar_scroll_handle: UniformListScrollHandle::new(),
            terminal_scroll_handle: UniformListScrollHandle::new(),
            review_diff_state,
            review_diff_fingerprint: Cell::new(0),
            review_diff_had_secret: Cell::new(false),
            review_pending_range: None,
            review_source: None,
            review_drafts: Default::default(),
            editor_workspace: Default::default(),
            review_epoch: 0,
            review_soft_wrap: false,
            titlebar_view,
            sidebar_view,
            thread_view,
            thread_list_view,
            jump_to_latest_view,
            composer_view,
            workbench_view,
            timeline_list_key: RefCell::new(None),
            timeline_cache: RefCell::new(None),
            sidebar_groups_cache: RefCell::new(None),
            timeline_pinned_bottom: true,
            palette_open: false,
            settings_modal_open: false,
            popup_selected_index: 0,
            popup_dismissed_text: None,
            starting_daemon: false,
            auto_spawn_attempted: false,
            pending_link: None,
            auto_spawn_daemon: prefs.auto_spawn_daemon,
            quit_daemon_on_exit: prefs.quit_daemon_on_exit,
            pinned_sessions: prefs.pinned_sessions.into_iter().collect(),
            pending_delete_session_id: None,
            window_width: prefs.window_width,
            window_height: prefs.window_height,
            connection: ConnectionState::Connecting,
            sse_connected: false,
            sse_seq: 0,
            sse_debug_log: VecDeque::new(),
            status_banner: None,
            sessions: Vec::new(),
            agents: Vec::new(),
            models: Vec::new(),
            commands: Vec::new(),
            skills: Vec::new(),
            project_files: Vec::new(),
            catalog_directory: None,
            selected_session_id: prefs.selected_session_id,
            renaming_session_id: None,
            editing_group: false,
            goal_epoch: 0,
            title_refresh_pending: false,
            detached: false,
            active_session: ActiveSessionData::default(),
            form_drafts: BTreeMap::new(),
            workers: None,
            harnesses: None,
            latest_invite: None,
            automations: Vec::new(),
            global_forms: Vec::new(),
            global_permissions: Vec::new(),
            session_stats: None,
            project_envs: None,
            worker_envs: None,
            worktrees: Vec::new(),
            host_resources: None,
            memory_snapshot: None,
            memory_captures: None,
            workspace_ui: Default::default(),
            task_graph: None,
            providers: Vec::new(),
            integrations: None,
            mcp_servers: Vec::new(),
            mcp_tools: Vec::new(),
            projects: Vec::new(),
            lsp_status: None,
            saved_permissions: Vec::new(),
            host_tools: Default::default(),
            credentials: Vec::new(),
            usage_reporter: None,
            reporting_busy:false,
            reporting_request:0,
            reporting_message:None,
            server_config: None,
            system_info: None,
            websearch_result: None,
            composer_input,
            _input_subs,
            rename_input,
            session_filter_input,
            thread_search_input,
            settings_search_input,
            goal_input,
            review_comment_input,
            pty_input,
            btw_input,
            websearch_input,
            terminal_cmd_input,
            new_session_dir_input,
            server_url_input,
            server_label_input,
            server_password_input,
            invite_id_input,
            invite_tags_input,
            automation_name_input,
            automation_schedule_input,
            automation_prompt_input,
            agent_ops: Default::default(),
            batch_ui:Default::default(),
            plan_ui:Default::default(),
            batch_text:cx.new(|cx|InputState::new(window,cx).placeholder("Instruction for the selected workers")),
            schedule_extra,
            worktree_name_input,
            outputs_card_expanded: false,
            minimized_forms: BTreeSet::new(),
            websearch_providers: Vec::new(),
            home_project_scope: None,
            home_drilldown: None,
            home_period: "last_7d",
            home_activity_expanded: true,
            home_show_archived: false,
            home_search_results: Vec::new(),
            home_search_failed: false,
            home_search_request: None,
            home_search_epoch: 0,
            archived_sessions: Vec::new(),
            home_visible_per_bucket: 15,
            home_worktree_filter: None,
            server_performance: None,
            resource_history: VecDeque::with_capacity(48),
            desktop_rss_bytes: crate::app_actions::sample_desktop_rss_bytes(),
            home_telemetry_task: None,
            tab_memory: session_tabs::TabMemory::from_prefs(prefs.parked_tabs),
            selection: Default::default(),
            session_drafts: prefs
                .session_drafts
                .into_iter()
                .map(|(sid, text)| {
                    (
                        sid,
                        SessionComposerDraft {
                            text,
                            selection: None,
                            mode: ComposerMode::Normal,
                            metadata: Default::default(),
                            uploads: Vec::new(),
                            attachments: Vec::new(),
                            comments: Vec::new(),
                            undo_stack: Vec::new(),
                            redo_stack: Vec::new(),
                            ..Default::default()
                        },
                    )
                })
                .collect(),
            composer_undo_stack: Vec::new(),
            composer_redo_stack: Vec::new(),
            composer_last_snapshot: String::new(),
            keep_awake: crate::keep_awake::KeepAwakeGuard::new(),
            selectable_message_id: None,
            selectable_message_input,
            mention_search_task: None,
            last_mention_query: String::new(),
            delivery_subtab: DeliverySubtab::Overview,
            review_diff_mode: ReviewDiffMode::LastTurn,
            review_split_mode: false,
            workspace_hooks: None,
            session_automations: Vec::new(),
            server_plugins: Vec::new(),
            debug_bar_open: false,
            file_tree_changes_only: false,
            review_tree_open: false,
            review_filter_input,
            editing_review_comment_id: None,
            pty_cols: 120,
            pty_rows: 32,
            pty_rename_input,
            renaming_pty_id: None,
            file_search_input,
            file_search_results: Vec::new(),
            open_file_tabs: Vec::new(),
            vcs_file_statuses: BTreeMap::new(),
            file_preview_source_mode: false,
            exec_graph_raw_open: false,
            browser_url_input,
            browser_tabs: Default::default(),
            browser_origin: Page::Home,
            browser_last: 0,
            browser_history: vec![endpoint.url.clone()],
            browser_history_cursor: Some(0),
            browser_note_input,
            design_viewport: "desktop",
            design_zoom: "fit",
            office_selected_file: None,
            office_preview_content: None,
            ssh_label_input,
            ssh_host_input,
            ssh_user_input,
            ssh_port_input,
            updater_notes_open: false,
            updater_check_status: None,
            fleet_search_input,
            fleet_attention_only: false,
            fleet_steer_input,
            fleet_steer_session_id: None,
            harness_inspected_run: None,
            harness_control: Default::default(),
            harness_server_search,
            harness_run_search,
            harness_shared_input,
            terminal_search_input,
            file_quote_range,
            harness_followup_input,
            harness_model_input,
            harness_perm_mode: "default",
            worktree_inspect_result: None,
            worktree_checkpoint_msg,
            workers_attention_items: None,
            inbox_drafts: BTreeMap::new(),
            inbox_request: 0,
            usage_request: 0,
            usage_days: 0,
            usage_page: 0,
            usage_history: None,
            history_squares: false,
            usage_url_input,
            usage_queue_input,
            usage_secret_input,
            usage_transport: "webhook",
            usage_enabled_draft: false,
            mcp_name_input,
            mcp_cmd_or_url_input,
            mcp_transport: "local",
            provider_search,
            provider_setup: Default::default(),
            cred_rename_input,
            renaming_cred_id: None,
            project_rename_input,
            renaming_project_id: None,
            relay_url_input,
            shortcuts_filter_input,
            evaluator_setup: Default::default(),
            evaluator_search,
            active_auth_attempt: None,
            auth_attempt_meta: None,
            auth_poll_task: None,
            oauth_code_input,
            voice_state: crate::voice::VoiceCaptureState::Idle,
            voice_recorder: None,
            voice_tick_task: None,
            composer_drag_over: false,
            uploading_attachments: Vec::new(),
            upload_abort_handles: BTreeMap::new(),
            wsl_distros: Vec::new(),
            vault_secret_input,
            generation: 0,
            sse_task: None,
            elapsed_tick_task: None,
            persist_prefs_task: None,
        };
        if let Some((_, text)) = prefs.new_draft {
            app.tab_memory.untitled.text = text;
        }
        app.load_contexts(prefs.contexts);
        if let Some(id) = app.selected_session_id.clone() {
            app.restore_composer(Some(&id), window, cx);
        }
        app.refresh_all(window, cx);
        app.start_sse_loop(window, cx);
        app
    }

    pub fn notify_titlebar(&self, cx: &mut Context<Self>) {
        self.titlebar_view.update(cx, |_, cx| cx.notify());
    }

    pub fn notify_sidebar(&self, cx: &mut Context<Self>) {
        self.sidebar_view.update(cx, |_, cx| cx.notify());
    }

    pub fn notify_thread(&self, cx: &mut Context<Self>) {
        self.thread_view.update(cx, |_, cx| cx.notify());
        self.thread_list_view.update(cx, |_, cx| cx.notify());
    }

    pub fn notify_composer(&self, cx: &mut Context<Self>) {
        self.composer_view.update(cx, |_, cx| cx.notify());
    }

    pub fn notify_workbench(&self, cx: &mut Context<Self>) {
        self.workbench_view.update(cx, |_, cx| cx.notify());
    }

    pub fn clear_composer_attachments(&mut self) -> Vec<PromptAttachment> {
        self.attachment_meta.clear();
        std::mem::take(&mut self.composer_attachments)
    }

    pub fn window_preferences(&self) -> DesktopPrefs {
        let mut prefs = DesktopPrefs {
            sidebar_open: self.sidebar_open,
            sidebar_width: self.sidebar_width.as_f32(),
            inspector_open: self.inspector_open,
            inspector_width: self.inspector_width.as_f32(),
            open_inspector_tabs: self
                .open_inspector_tabs
                .iter()
                .map(|t| t.id().to_owned())
                .collect(),
            open_tabs: self.open_tabs.clone(),
            // Preserve the open tabs while remembering that Home was in front.
            selected_session_id: if self.page == Page::Home {
                None
            } else {
                self.selected_session_id.clone()
            },
            tab_scope: Some(session_tabs::tab_scope(&self.client.endpoint().url)),
            parked_tabs: self.tab_memory.parked_tabs.clone(),
            auto_approve: self.auto_approve,
            show_system_notices: self.show_system_notices,
            send_on_enter: self.send_on_enter,
            follow_up_queue: self.delivery_mode == PromptDelivery::Queue,
            notifications_enabled: self.notifications_enabled,
            sound_enabled: self.sound_enabled,
            notify_agent: self.notify_agent,
            notify_permissions: self.notify_permissions,
            notify_errors: self.notify_errors,
            conversation_width: self.conversation_width.clone(),
            ssh_targets: self.ssh_targets.clone(),
            contexts: self.context_snapshots(),
            new_draft: {
                let text =
                    if self.page == Page::NewSession && !self.composer_last_snapshot.is_empty() {
                        self.composer_last_snapshot.clone()
                    } else {
                        self.tab_memory.untitled.persistent_text()
                    };
                (!text.is_empty()).then(|| (self.draft_directory.clone(), text))
            },
            session_drafts: self
                .session_drafts
                .iter()
                .map(|(k, d)| (k.clone(), d.persistent_text()))
                .chain(
                    self.selected_session_id
                        .iter()
                        .filter(|_| self.page == Page::Threads)
                        .map(|id| {
                            (
                                id.clone(),
                                self.queue_edit.as_ref().map_or_else(
                                    || self.composer_last_snapshot.clone(),
                                    |(_, d)| d.text.clone(),
                                ),
                            )
                        }),
                )
                .filter(|(_, text)| !text.is_empty())
                .collect(),
            voice_enabled: self.voice_enabled,
            timeline_detail: self.timeline_detail.clone(),
            disabled_extensions: self.disabled_extensions.iter().cloned().collect(),
            saved_servers: self.saved_servers.clone(),
            custom_shortcuts: self.custom_shortcuts.clone(),
            favorite_models: self.favorite_models.iter().cloned().collect(),
            recent_models: self.recent_models.clone(),
            agent_models: self.agent_models.clone(),
            auto_spawn_daemon: self.auto_spawn_daemon,
            quit_daemon_on_exit: self.quit_daemon_on_exit,
            pinned_sessions: self.pinned_sessions.iter().cloned().collect(),
            window_width: self.window_width,
            window_height: self.window_height,
            ..Default::default()
        };
        prefs.set_scheme(self.skin.scheme());
        prefs.set_density(self.skin.density());
        prefs.set_motion(self.skin.motion());
        prefs.set_inspector_tab(self.inspector_tab);
        prefs
    }

    pub fn persist_prefs(&mut self) {
        if self.detached { return; }
        let prefs = self.window_preferences();
        // Debounced background disk write so UI drags/resizes never block the GPUI main thread.
        let handle = self.runtime.spawn(async move {
            tokio::time::sleep(Duration::from_millis(350)).await;
            save_prefs_async(&prefs).await;
        });
        self.persist_prefs_task = Some(AbortOnDrop(handle.abort_handle()));
    }

    pub fn list_is_scrolled_up(state: &ListState) -> bool {
        state.max_offset_for_scrollbar().y > px(0.)
            && !state.is_following_tail()
            && !state.is_scrolled_to_end().unwrap_or(false)
    }

    pub fn is_timeline_scrolled_up(&self, _cx: &App) -> bool {
        Self::list_is_scrolled_up(&self.timeline_list_state)
    }

    pub fn scroll_timeline_to_end(&self, cx: &mut App) {
        self.timeline_list_state.set_follow_mode(FollowMode::Tail);
        self.timeline_list_state.scroll_to_end();
        if self.timeline_scrolled_up.swap(false, Ordering::Relaxed) {
            self.jump_to_latest_view
                .update(cx, |v, cx| v.set_scrolled_up(false, cx));
        }
    }

    pub fn cached_canonical_timeline(
        &self,
        session_id: &str,
        is_running: bool,
        queued_compaction_ids: &[String],
        now_ms: u64,
    ) -> Arc<CanonicalTimeline> {
        let key = TimelineCacheKey {
            session_id: session_id.to_owned(),
            messages_len: self.active_session.messages.len(),
            messages_fingerprint: fingerprint_messages(&self.active_session.messages),
            compaction_count: queued_compaction_ids.len(),
            timeline_detail: self.timeline_detail.clone(),
            show_system_notices: self.show_system_notices,
            is_running,
            now_bucket_sec: if is_running { now_ms / 1000 } else { 0 },
        };
        if let Some(ref cached) = *self.timeline_cache.borrow()
            && cached.key == key
        {
            return Arc::clone(&cached.projected);
        }
        let projected = Arc::new(project_canonical_timeline(
            &self.active_session.messages,
            &self.timeline_detail,
            self.show_system_notices,
            is_running,
            queued_compaction_ids,
            now_ms,
        ));
        *self.timeline_cache.borrow_mut() = Some(TimelineProjectionCache {
            key,
            projected: Arc::clone(&projected),
        });
        projected
    }

    pub(crate) fn search_home_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.home_search_request = None;
        self.home_search_epoch += 1;
        self.home_search_results.clear();
        self.home_search_failed = false;
        let query = self.session_filter_input.read(cx).value().trim().to_owned();
        if query.is_empty() || self.page != Page::Home {
            return;
        }
        let archived = self.home_show_archived;
        let directory = self.home_worktree_filter.clone().or_else(|| self.home_project_scope.clone());
        let epoch = self.home_search_epoch;
        let client = self.client.clone();
        let task = self.runtime.spawn(async move {
            tokio::time::sleep(Duration::from_millis(180)).await;
            client.search_sessions(&query, archived, directory.as_deref()).await
        });
        self.home_search_request = Some(AbortOnDrop(task.abort_handle()));
        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, _, cx| {
                if epoch != app.home_search_epoch {
                    return;
                }
                app.home_search_request = None;
                match result {
                    Ok(Ok(rows)) => app.home_search_results = rows,
                    _ => app.home_search_failed = true,
                }
                if app.page == Page::Home {
                    cx.notify();
                }
            });
        }).detach();
    }

    pub fn cached_sidebar_groups(&self, filter: &str) -> Arc<Vec<ProjectGroup>> {
        let mut key = DefaultHasher::new();
        fingerprint_sessions(&self.sessions).hash(&mut key);
        self.pinned_sessions.hash(&mut key);
        let fp = key.finish();
        if let Some(ref cached) = *self.sidebar_groups_cache.borrow()
            && cached.sessions_fingerprint == fp
            && cached.filter == filter
        {
            return Arc::clone(&cached.groups);
        }
        let mut grouped = group_sessions_by_project(&self.sessions, filter);
        grouped.retain_mut(|group| {
            group.sessions.retain(|session| !self.pinned_sessions.contains(&session.id));
            !group.sessions.is_empty()
        });
        let groups = Arc::new(grouped);
        *self.sidebar_groups_cache.borrow_mut() = Some(SidebarGroupsCache {
            sessions_fingerprint: fp,
            filter: filter.to_owned(),
            groups: Arc::clone(&groups),
        });
        groups
    }

    pub fn toggle_system_notices(&mut self, cx: &mut Context<Self>) {
        self.show_system_notices = !self.show_system_notices;
        self.persist_prefs();
        cx.notify();
    }

    pub fn toggle_todos_expanded(&mut self, cx: &mut Context<Self>) {
        self.todos_expanded = !self.todos_expanded;
        cx.notify();
    }

    pub fn toggle_auto_approve(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.auto_approve = !self.auto_approve;
        self.persist_prefs();
        if self.auto_approve {
            self.sweep_pending_permissions(window, cx);
        }
        cx.notify();
    }

    fn sweep_pending_permissions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.auto_approve {
            return;
        }
        let pending: Vec<(String, String)> = self
            .active_session
            .permissions
            .iter()
            .filter(|p| !crate::state::is_protected_permission(p))
            .map(|p| (p.session_id.clone(), p.id.clone()))
            .collect();
        for (sid, rid) in pending {
            self.auto_approve_permission(sid, rid, window, cx);
        }
    }

    pub fn toggle_selectable_message(
        &mut self,
        id: String,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selectable_message_id.as_deref() == Some(id.as_str()) {
            self.selectable_message_id = None;
        } else {
            self.selectable_message_id = Some(id);
            self.selectable_message_input.update(cx, |ta, cx| {
                ta.set_value(text, window, cx);
                ta.focus(window, cx);
            });
        }
        self.notify_thread(cx);
    }

    pub fn query_mentions_from_server(
        &mut self,
        query: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = self.active_directory(cx);
        if dir.is_empty() {
            return;
        }
        self.last_mention_query = query.clone();
        let client = self.client.clone();
        let generation = self.generation;
        self.mention_search_task = Some(cx.spawn_in(window, async move |owner, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(120))
                .await;
            let q = query.clone();
            let d = dir.clone();
            let res = owner.update_in(cx, |app, _, _| {
                if app.generation != generation {
                    return None;
                }
                Some(app.runtime.spawn(async move { client.fs_find(&d, &q, 60).await }))
            });
            let Ok(Some(handle)) = res else {
                return;
            };
            if let Ok(Ok(found)) = handle.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if app.generation != generation {
                        return;
                    }
                    let mut existing: BTreeSet<String> =
                        app.project_files.iter().map(|f| f.path.clone()).collect();
                    let mut added = false;
                    for entry in found {
                        if existing.insert(entry.path.clone()) {
                            app.project_files.push(entry);
                            added = true;
                        }
                    }
                    if added {
                        app.notify_composer(cx);
                    }
                });
            }
        }));
    }

    fn auto_approve_permission(
        &mut self,
        session_id: String,
        request_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let rid = request_id.clone();
        let task = self.runtime.spawn(async move {
            client
                .reply_permission(&sid, &rid, PermissionReply::Once)
                .await
        });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(())) = task.await {
                let _ = owner.update_in(cx, |app, window, cx| {
                    if app.generation != generation {
                        return;
                    }
                    if app.selected_session_id.as_deref() == Some(session_id.as_str()) {
                        app.reload_session_permissions(session_id, window, cx);
                    }
                });
            }
        })
        .detach();
    }

    pub fn toggle_scheme(&mut self, cx: &mut Context<Self>) {
        let next = match self.skin.scheme() {
            Scheme::Dark => Scheme::Light,
            Scheme::Light => Scheme::Dark,
        };
        self.skin.set_scheme(next, cx);
        self.refresh_editor_palette(cx);
        crate::syntax::install_markdown_highlighter(&self.skin, cx);
        let diff_palette = crate::syntax::SyntaxPalette::from_appearance(&self.skin);
        self.review_diff_state.update(cx, |state, cx| {
            state.set_syntax_highlighter(
                move |lang, text| crate::syntax::highlight_source(lang, text, diff_palette),
                cx,
            );
        });
        self.persist_prefs();
        cx.notify();
    }

    pub fn set_density(&mut self, density: Density, cx: &mut Context<Self>) {
        self.skin = self.skin.region(Some(density));
        self.persist_prefs();
        cx.notify();
    }

    pub fn zoom_in(&mut self, cx: &mut Context<Self>) {
        let next = match self.skin.density() {
            Density::Tiny => Density::Compact,
            Density::Compact => Density::Comfortable,
            Density::Comfortable | Density::Spacious => Density::Spacious,
        };
        self.set_density(next, cx);
    }

    pub fn zoom_out(&mut self, cx: &mut Context<Self>) {
        let next = match self.skin.density() {
            Density::Spacious => Density::Comfortable,
            Density::Comfortable => Density::Compact,
            Density::Compact | Density::Tiny => Density::Tiny,
        };
        self.set_density(next, cx);
    }

    pub fn zoom_reset(&mut self, cx: &mut Context<Self>) {
        self.set_density(Density::Compact, cx);
    }

    pub fn push_toast(
        &mut self,
        title: impl Into<String>,
        body: impl Into<String>,
        tone: reddb_design_system_gpui::base::Tone,
        play_chime: bool,
        cx: &mut Context<Self>,
    ) {
        if !self.notifications_enabled {
            return;
        }
        let id = self.next_toast_id;
        self.next_toast_id = self.next_toast_id.wrapping_add(1);
        self.toast_queue.push_back(ToastNotice {
            id,
            title: title.into(),
            body: body.into(),
            tone,
        });
        while self.toast_queue.len() > 4 {
            self.toast_queue.pop_front();
        }
        if play_chime && self.sound_enabled {
            play_notification_sound();
        }
        cx.notify();
    }

    pub fn dismiss_toast(&mut self, id: u64, cx: &mut Context<Self>) {
        self.toast_queue.retain(|t| t.id != id);
        cx.notify();
    }

    pub fn open_context_menu(
        &mut self,
        target: ContextMenuTarget,
        pos: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.context_menu = Some((target, pos));
        cx.notify();
    }

    pub fn close_context_menu(&mut self, cx: &mut Context<Self>) {
        if self.context_menu.take().is_some() {
            cx.notify();
        }
    }

    pub fn close_other_tabs(
        &mut self,
        keep_session_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let removed: Vec<String> = self
            .open_tabs
            .iter()
            .filter(|id| id.as_str() != keep_session_id)
            .cloned()
            .collect();
        self.open_tabs.retain(|id| id == keep_session_id);
        self.tab_memory.history.retain(&self.open_tabs);
        for id in removed {
            self.closed_tabs.push(id);
        }
        if self.closed_tabs.len() > 20 {
            let excess = self.closed_tabs.len() - 20;
            self.closed_tabs.drain(0..excess);
        }
        if self.selected_session_id.as_deref() != Some(keep_session_id) {
            self.select_session(keep_session_id.to_owned(), window, cx);
        } else {
            self.persist_prefs();
            self.notify_titlebar(cx);
            cx.notify();
        }
    }

    pub fn open_directory_in_os(&mut self, dir: String, cx: &mut Context<Self>) {
        #[cfg(target_os = "windows")]
        let spawn = std::process::Command::new("explorer").arg(&dir).spawn();
        #[cfg(target_os = "macos")]
        let spawn = std::process::Command::new("open").arg(&dir).spawn();
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        let spawn = std::process::Command::new("xdg-open").arg(&dir).spawn();
        match spawn {
            Ok(_) => self.status_banner = Some(format!("Opened {dir}")),
            Err(err) => self.status_banner = Some(format!("Could not open folder: {err}")),
        }
        cx.notify();
    }

    pub fn pick_active_form_option_by_digit(
        &mut self,
        digit: usize,
        cx: &mut Context<Self>,
    ) -> bool {
        if digit == 0 || digit > 9 {
            return false;
        }
        let idx = digit - 1;
        let form = self
            .active_session
            .forms
            .iter()
            .find(|f| !self.minimized_forms.contains(&f.id))
            .cloned();
        let Some(form) = form else {
            return false;
        };
        for field in &form.fields {
            if let redcode_client::FormField::String {
                key,
                options: Some(opts),
                ..
            } = field
                && let Some(opt) = opts.get(idx)
            {
                self.set_form_string(&form.id, key.clone(), opt.value.clone(), cx);
                return true;
            }
        }
        false
    }

    pub fn track_window_bounds(&mut self, window: &Window) {
        let size = window.bounds().size;
        let w = size.width.as_f32().round();
        let h = size.height.as_f32().round();
        if w < 320.0 || h < 240.0 {
            return;
        }
        let changed = self.window_width.is_none_or(|pw| (pw - w).abs() >= 4.0)
            || self.window_height.is_none_or(|ph| (ph - h).abs() >= 4.0);
        if changed {
            self.window_width = Some(w);
            self.window_height = Some(h);
            self.persist_prefs();
        }
    }

    pub fn set_motion(&mut self, motion: MotionLevel, cx: &mut Context<Self>) {
        self.skin = self.skin.with_motion(motion);
        self.persist_prefs();
        cx.notify();
    }

    pub fn set_sidebar_width(&mut self, width: Pixels, cx: &mut Context<Self>) {
        self.sidebar_width = width;
        self.persist_prefs();
        cx.notify();
    }

    pub fn set_inspector_width(&mut self, width: Pixels, cx: &mut Context<Self>) {
        self.inspector_width = width;
        self.persist_prefs();
        cx.notify();
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_open = !self.sidebar_open;
        if !self.sidebar_open {
            self.selection.dismiss_picker();
        }
        self.persist_prefs();
        cx.notify();
    }

    pub fn toggle_inspector(&mut self, cx: &mut Context<Self>) {
        self.inspector_open = !self.inspector_open;
        if !self.inspector_open {
            self.workbench_launcher_open = false;
        }
        self.persist_prefs();
        cx.notify();
    }

    pub fn toggle_workbench_expanded(&mut self, cx: &mut Context<Self>) {
        self.workbench_expanded = !self.workbench_expanded;
        self.inspector_width = if self.workbench_expanded {
            px(680.)
        } else {
            px(460.)
        };
        self.persist_prefs();
        cx.notify();
    }

    pub fn toggle_workbench_split(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.workbench_split_open = !self.workbench_split_open;
        if self.workbench_split_open {
            let bottom = self.workbench_bottom_tab;
            self.load_inspector_tab_data(bottom, window, cx);
        }
        cx.notify();
    }

    pub fn move_active_workbench_tab_down(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.inspector_tab;
        self.workbench_bottom_tab = current;
        self.workbench_split_open = true;
        if let Some(&other) = self.open_inspector_tabs.iter().find(|&&t| t != current) {
            self.inspector_tab = other;
            self.load_inspector_tab_data(other, window, cx);
        }
        self.load_inspector_tab_data(current, window, cx);
        cx.notify();
    }

    pub fn open_active_directory_in_os(&mut self, cx: &mut Context<Self>) {
        let dir = self.active_directory(cx);
        #[cfg(target_os = "windows")]
        let spawn = std::process::Command::new("explorer").arg(&dir).spawn();
        #[cfg(target_os = "macos")]
        let spawn = std::process::Command::new("open").arg(&dir).spawn();
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        let spawn = std::process::Command::new("xdg-open").arg(&dir).spawn();
        match spawn {
            Ok(_) => self.status_banner = Some(format!("Opened {dir}")),
            Err(err) => self.status_banner = Some(format!("Could not open folder: {err}")),
        }
        cx.notify();
    }

    pub fn toggle_project_collapsed(&mut self, dir: String, cx: &mut Context<Self>) {
        if !self.collapsed_projects.remove(&dir) {
            self.collapsed_projects.insert(dir);
        }
        self.notify_sidebar(cx);
    }

    pub fn toggle_project_show_all(&mut self, dir: String, cx: &mut Context<Self>) {
        if !self.expanded_projects.remove(&dir) {
            self.expanded_projects.insert(dir);
        }
        self.notify_sidebar(cx);
    }

    pub fn toggle_work_expanded(&mut self, work_id: String, cx: &mut Context<Self>) {
        if !self.expanded_work.remove(&work_id) {
            self.expanded_work.insert(work_id);
        }
        self.notify_thread(cx);
    }

    pub fn can_go_back(&self) -> bool {
        self.nav_cursor.is_some_and(|idx| idx > 0)
    }

    pub fn can_go_forward(&self) -> bool {
        self.nav_cursor
            .is_some_and(|idx| idx + 1 < self.nav_history.len())
    }

    pub fn navigate_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(idx) = self.nav_cursor
            && idx > 0
        {
            let target_idx = idx - 1;
            if let Some(sid) = self.nav_history.get(target_idx).cloned() {
                self.nav_cursor = Some(target_idx);
                self.select_session_inner(sid, false, window, cx);
            }
        }
    }

    pub fn navigate_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(idx) = self.nav_cursor
            && idx + 1 < self.nav_history.len()
        {
            let target_idx = idx + 1;
            if let Some(sid) = self.nav_history.get(target_idx).cloned() {
                self.nav_cursor = Some(target_idx);
                self.select_session_inner(sid, false, window, cx);
            }
        }
    }

    pub fn toggle_pin_session(&mut self, session_id: String, cx: &mut Context<Self>) {
        if !self.pinned_sessions.remove(&session_id) {
            self.pinned_sessions.insert(session_id);
        }
        self.persist_prefs();
        self.notify_sidebar(cx);
        self.notify_titlebar(cx);
        cx.notify();
    }

    pub fn is_session_pinned(&self, session_id: &str) -> bool {
        self.pinned_sessions.contains(session_id)
    }

    pub fn request_delete_session(&mut self, session_id: String, cx: &mut Context<Self>) {
        self.pending_delete_session_id = Some(session_id);
        cx.notify();
    }

    pub fn cycle_tab(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_tabs.is_empty() {
            return;
        }
        let len = self.open_tabs.len() as isize;
        let cur = self
            .selected_session_id
            .as_deref()
            .and_then(|sid| self.open_tabs.iter().position(|id| id == sid))
            .unwrap_or(0) as isize;
        let next = ((cur + delta).rem_euclid(len)) as usize;
        if let Some(id) = self.open_tabs.get(next).cloned() {
            self.select_session(id, window, cx);
        }
    }

    pub fn jump_to_tab(&mut self, one_based_index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let idx = one_based_index.saturating_sub(1);
        if let Some(id) = self.open_tabs.get(idx).cloned() {
            self.select_session(id, window, cx);
        }
    }

    pub fn reopen_closed_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(sid) = self.closed_tabs.pop() {
            self.select_session(sid, window, cx);
        }
    }

    pub fn close_tab(&mut self, session_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pos) = self.open_tabs.iter().position(|id| id == session_id) {
            let removed = self.open_tabs.remove(pos);
            self.tab_memory.history.forget(&removed);
            if self.sessions.iter().any(|s| s.id == removed) {
                self.closed_tabs.push(removed);
            }
            if self.closed_tabs.len() > 20 {
                self.closed_tabs.remove(0);
            }
            if self.selected_session_id.as_deref() == Some(session_id) {
                let next = self
                    .open_tabs
                    .get(pos)
                    .or_else(|| pos.checked_sub(1).and_then(|i| self.open_tabs.get(i)))
                    .cloned();
                if self.page == Page::Threads && self.browser_tabs.current().is_none()
                    && let Some(next_id) = next
                {
                    self.select_session(next_id, window, cx);
                    return;
                }
                self.leave_thread(window, cx);
                self.selected_session_id = None;
                self.active_session = ActiveSessionData::default();
                self.reset_review();
            }
            self.persist_prefs();
            cx.notify();
        }
    }

    pub fn reconnect_from_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.server_url_input.read(cx).value().trim().to_owned();
        if url.is_empty() {
            self.status_banner = Some("Enter a Redcode server URL first.".into());
            cx.notify();
            return;
        }
        let password = self.server_password_input.read(cx).value().to_string();
        let endpoint = Endpoint::new(
            url,
            if password.trim().is_empty() {
                None
            } else {
                Some(password)
            },
        );
        self.switch_endpoint(endpoint, window, cx);
    }

    pub fn discover_local(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let endpoint = crate::state::resolve_initial_endpoint(None);
        let url = endpoint.url.clone();
        let pw = endpoint.password.clone().unwrap_or_default();
        self.server_url_input
            .update(cx, |field, cx| field.set_value(url, window, cx));
        self.server_password_input
            .update(cx, |field, cx| field.set_value(pw, window, cx));
        self.switch_endpoint(endpoint, window, cx);
    }

    pub fn start_local_daemon(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.starting_daemon {
            return;
        }
        self.starting_daemon = true;
        self.status_banner = Some("Connecting to the local Redcode service…".into());
        let generation = self.generation;
        cx.notify();

        let task = self
            .runtime
            .spawn(async move { start_and_wait_local_daemon(Duration::from_secs(45)).await });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                app.starting_daemon = false;
                if generation != app.generation {
                    return;
                }
                match result {
                    Ok(Ok(endpoint)) => {
                        let url = endpoint.url.clone();
                        let pw = endpoint.password.clone().unwrap_or_default();
                        app.server_url_input
                            .update(cx, |field, cx| field.set_value(url, window, cx));
                        app.server_password_input
                            .update(cx, |field, cx| field.set_value(pw, window, cx));
                        app.switch_endpoint(endpoint, window, cx);
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(err);
                    }
                    Err(err) => {
                        app.status_banner = Some(format!("Daemon launcher interrupted: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn switch_endpoint(
        &mut self,
        endpoint: Endpoint,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave_thread(window, cx);
        self.selection = Default::default();
        for (_, upload) in std::mem::take(&mut self.upload_abort_handles) {
            upload.abort();
        }
        let mut prefs = self.window_preferences();
        prefs.select_tab_scope(&endpoint.url);
        self.tab_memory.parked_tabs = prefs.parked_tabs;
        self.tab_memory.switch_host(
            self.client.endpoint().url.trim_end_matches('/'),
            endpoint.url.trim_end_matches('/'),
            &mut self.session_drafts,
        );
        self.draft_directory = None;
        self.draft_workspace = DraftWorkspaceTarget::Local;
        self.draft_branch = None;
        self.draft_model = None;
        if let Some((directory, text)) = prefs.new_draft {
            self.draft_directory = directory;
            if self.tab_memory.untitled.text.is_empty() {
                self.tab_memory.untitled.text = text;
            }
        }
        for (id, text) in prefs.session_drafts {
            self.session_drafts.entry(id).or_insert_with(|| SessionComposerDraft {
                text,
                ..Default::default()
            });
        }
        self.load_contexts(prefs.contexts);
        self.closed_tabs.clear();
        self.nav_history.clear();
        self.nav_cursor = None;
        self.generation += 1;
        self.host_tools.clear();
        self.reset_reporting(window, cx);
        self.queue_pending.clear();
        self.preparing_worktree = false;
        self.evaluator_setup = Default::default();
        self.intelligence_status = None;
        self.usage_history = None;
        self.usage_page = 0;
        self.agent_ops=Default::default();
        self.batch_ui=Default::default();
        self.plan_ui=Default::default();
        self.workspace_ui = Default::default();
        self.project_envs = None;
        self.memory_captures = None;
        self.memory_snapshot = None;
        self.worktree_inspect_result = None;
        self.worktrees.clear();
        self.batch_text.update(cx,|input,cx|input.set_value("",window,cx));
        self.automations.clear();
        self.worker_envs=None;
        self.automation_name_input.update(cx,|field,cx|field.set_value("",window,cx));
        self.automation_prompt_input.update(cx,|field,cx|field.set_value("",window,cx));
        self.automation_schedule_input.update(cx,|field,cx|field.set_value("15",window,cx));
        for field in &self.schedule_extra{field.update(cx,|input,cx|input.set_value("",window,cx));}
        self.inbox_drafts.clear();
        self.workers_attention_items = None;
        self.global_permissions.clear();
        self.global_forms.clear();
        self.resource_history.clear();
        self.home_telemetry_task = None;
        self.client = RedcodeClient::new(endpoint);
        self.connection = ConnectionState::Connecting;
        self.sse_connected = false;
        self.sessions.clear();
        self.home_search_epoch += 1;
        self.home_search_request = None;
        self.home_search_failed = false;
        self.home_search_results.clear();
        self.archived_sessions.clear();
        self.agents.clear();
        self.models.clear();
        self.catalog_directory = None;
        self.active_sessions.clear();
        self.attention_sessions.clear();
        self.open_tabs = prefs.open_tabs;
        self.pinned_sessions = prefs.pinned_sessions.into_iter().collect();
        self.selected_session_id = if self.page == Page::NewSession {
            None
        } else {
            prefs.selected_session_id
        };
        self.renaming_session_id = None;
        self.recording_shortcut_id = None;
        self.thread_search_match_index = 0;
        self.active_session = ActiveSessionData::default();
        self.reset_review();
        self.form_drafts.clear();
        self.expanded_work.clear();
        self.workers = None;
        self.harnesses = None;
        self.cli_setup = None;
        self.cli_login = None;
        self.cli_poll = None;
        self.auth_poll_task = None;
        self.auth_attempt_meta = None;
        self.active_auth_attempt = None;
        self.integrations = None;
        self.credentials.clear();
        self.provider_setup = Default::default();
        self.renaming_cred_id = None;
        self.catalog_search.update(cx,|field,cx|field.set_value("",window,cx));
        self.oauth_code_input.update(cx,|field,cx|field.set_value("",window,cx));
        self.evaluator_search.update(cx, |field, cx| field.set_value("", window, cx));
        self.provider_search
            .update(cx, |field, cx| field.set_value("", window, cx));
        self.harness_model_input
            .update(cx, |field, cx| field.set_value("", window, cx));
        self.harness_inspected_run = None;
        self.harness_control = Default::default();
        self.browser_tabs = Default::default();
        self.harness_run_search.update(cx, |field, cx| field.set_value("", window, cx));
        self.harness_shared_input.update(cx, |field, cx| field.set_value("", window, cx));
        self.harness_followup_input.update(cx, |field, cx| field.set_value("", window, cx));
        self.sync_keep_awake();
        self.latest_invite = None;
        self.status_banner = None;
        self.popup_selected_index = 0;
        self.popup_dismissed_text = None;
        self.elapsed_tick_task = None;
        if let Some(id) = self.selected_session_id.clone() {
            self.restore_composer(Some(&id), window, cx);
        } else if self.page == Page::NewSession {
            self.restore_composer(None, window, cx);
        }
        cx.notify();
        self.refresh_all(window, cx);
        self.start_sse_loop(window, cx);
    }

    pub fn refresh_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let generation = self.generation;
        let poll = self.harness_control.poll;
        let load_epoch = self.tab_memory.load_epoch;
        let list_epoch = self.tab_memory.list_epoch;

        let task = self.runtime.spawn(async move {
            let info = client.server_info().await?;
            let (sessions, active, workers, harnesses) = tokio::join!(
                client.list_sessions(),
                client.list_active_sessions(),
                client.list_workers(),
                client.list_harnesses(),
            );
            let sessions = sessions.ok();
            let active = active.unwrap_or_default();
            let workers = workers.ok();
            let harnesses = harnesses.ok();
            Ok::<_, redcode_client::ClientError>((info, sessions, active, workers, harnesses))
        });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match result {
                    Ok(Ok((info, sessions, active, workers, harnesses))) => {
                        app.connection = ConnectionState::Connected(info);
                        app.auto_spawn_attempted = false;
                        let listed = sessions.is_some();
                        if app.tab_memory.list_epoch == list_epoch {
                            if let Some(sessions) = sessions {
                                app.sessions = sessions;
                            }
                            app.active_sessions = active.into_keys().collect();
                        } else {
                            app.refresh_sessions_list(window, cx);
                        }
                        app.workers = workers;
                        if app.harness_control.poll == poll {
                            app.harness_control.stale = harnesses.is_none();
                            app.harnesses = harnesses;
                            app.schedule_harness_refresh(window, cx);
                        }
                        app.sync_keep_awake();
                        app.status_banner = None;
                        app.sync_elapsed_tick(window, cx);
                        if let Some(link) = app.pending_link.take()
                            && app.tab_memory.load_epoch == load_epoch
                            && !matches!(link, redcode_desktop_link::Link::NewWindow)
                        {
                            app.apply_link(link, window, cx);
                            cx.notify();
                            return;
                        }

                        // A refresh requested before navigation must not reopen a tab
                        // or replace a new, unsent conversation.
                        if app.tab_memory.load_epoch != load_epoch
                            || app.page == Page::NewSession
                            || app.unavailable_thread().is_some()
                            || app.tab_memory.list_epoch != list_epoch
                        {
                            cx.notify();
                            return;
                        }

                        if listed && let Some(id) = app.reconcile_session_tabs() {
                            app.select_session(id, window, cx);
                        } else if app.page == Page::Home {
                            let dir = app.active_directory(cx);
                            if !dir.is_empty() {
                                app.load_catalog_for_directory(dir, window, cx);
                            }
                            app.load_home_data(window, cx);
                            app.ensure_home_telemetry_poll(window, cx);
                        }
                    }
                    Ok(Err(err)) => {
                        app.elapsed_tick_task = None;
                        if let Some(ref sid) = app.selected_session_id
                            && !app.sessions.iter().any(|s| &s.id == sid)
                        {
                            app.selected_session_id = None;
                        }
                        let endpoint_url = app.client.endpoint().url.clone();
                        let reason = format_connection_error(&err, &endpoint_url);
                        app.connection = ConnectionState::Disconnected(reason.clone());
                        if app.auto_spawn_daemon
                            && !app.auto_spawn_attempted
                            && !cfg!(test)
                            && crate::app_actions::is_local_endpoint_url(&endpoint_url)
                        {
                            app.auto_spawn_attempted = true;
                            app.start_local_daemon(window, cx);
                        } else {
                            app.status_banner = Some(format!(
                                "{reason} Click Start Daemon or open Settings."
                            ));
                        }
                    }
                    Err(err) => {
                        app.elapsed_tick_task = None;
                        if let Some(ref sid) = app.selected_session_id
                            && !app.sessions.iter().any(|s| &s.id == sid)
                        {
                            app.selected_session_id = None;
                        }
                        let classified = connection_failure(&err.to_string().into());
                        let detail = if classified.detail.is_empty() {
                            "Refresh task failed.".to_owned()
                        } else {
                            classified.detail
                        };
                        app.connection = ConnectionState::Disconnected(detail);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn select_session(
        &mut self,
        session_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_session_inner(session_id, true, window, cx);
    }

    fn select_session_inner(
        &mut self,
        session_id: String,
        record_history: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.browser_tabs.leave();
        if self.selected_session_id.as_deref() != Some(session_id.as_str()) {
            self.leave_thread(window, cx);
            self.restore_composer(Some(&session_id), window, cx);
            if record_history {
                if let Some(idx) = self.nav_cursor {
                    self.nav_history.truncate(idx + 1);
                }
                if self.nav_history.last().map(String::as_str) != Some(session_id.as_str()) {
                    self.nav_history.push(session_id.clone());
                    self.nav_cursor = Some(self.nav_history.len() - 1);
                }
            }
        }
        if !self.open_tabs.iter().any(|id| id == &session_id) {
            self.open_tabs.push(session_id.clone());
            if self.open_tabs.len() > 24 {
                let removed = self.open_tabs.remove(0);
                self.tab_memory.history.forget(&removed);
            }
        }
        if self.selected_session_id.as_deref() != Some(&session_id) {
            self.active_session.messages = self.tab_memory.history.resume(&session_id);
        }
        self.tab_memory.recent.visit(&session_id, &self.open_tabs);
        self.selected_session_id = Some(session_id.clone());
        self.active_session.loading = true;
        self.page = Page::Threads;
        self.persist_prefs();
        cx.notify();
        self.reload_active_session(session_id, window, cx);
    }

    pub fn reload_active_session(
        &mut self,
        session_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected_session_id.as_deref() != Some(&session_id) {
            return;
        }
        self.tab_memory.load_epoch += 1;
        let load_epoch = self.tab_memory.load_epoch;
        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let detail = self.timeline_detail.clone();
        let show_system_notices = self.show_system_notices;
        let is_running =
            self.active_sessions.contains(&session_id) || self.active_session.sending;

        self.goal_epoch += 1;
        let goal_epoch = self.goal_epoch;
        let limit = self.tab_memory.history.refresh_limit(&detail, self.active_session.messages.len());
        let task = self.runtime.spawn(async move {
            let (mut messages, older) = client
                .message_page(&sid, limit, None)
                .await
                .map_err(|e| e.to_string())?;
            let (forms, permissions, diffs, todos, inbox, goal) = tokio::join!(
                client.list_forms(&sid),
                client.list_permissions(&sid),
                client.list_session_diffs(&sid),
                client.list_todos(&sid),
                client.list_inbox(&sid),
                client.get_goal(&sid),
            );
            let forms = forms.unwrap_or_default();
            let permissions = permissions.unwrap_or_default();
            let diffs = diffs.unwrap_or_default();
            let todos = todos.unwrap_or_default();
            let inbox = inbox.unwrap_or_default();

            let sid_for_proj = sid.clone();
            let inbox_for_proj = inbox.clone();
            let diffs_for_parse = diffs.clone();
            let (messages, timeline_cache, diff_fp, parsed_diffs, had_secret) =
                tokio::task::spawn_blocking(move || {
                    compact_session_messages(&mut messages);
                    let now_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis() as u64)
                        .unwrap_or(0);
                    let queued_compaction_ids: Vec<String> = inbox_for_proj
                        .iter()
                        .filter(|item| {
                            item.kind
                                .as_deref()
                                .is_some_and(|k| k.eq_ignore_ascii_case("compaction"))
                        })
                        .map(|item| item.id.clone())
                        .collect();
                    let key = TimelineCacheKey {
                        session_id: sid_for_proj,
                        messages_len: messages.len(),
                        messages_fingerprint: fingerprint_messages(&messages),
                        compaction_count: queued_compaction_ids.len(),
                        timeline_detail: detail.clone(),
                        show_system_notices,
                        is_running,
                        now_bucket_sec: if is_running { now_ms / 1000 } else { 0 },
                    };
                    let projected = project_canonical_timeline(
                        &messages,
                        &detail,
                        show_system_notices,
                        is_running,
                        &queued_compaction_ids,
                        now_ms,
                    );
                    for entry in projected.entries.iter().rev().take(30) {
                        match entry {
                            crate::timeline_projection::CanonicalTimelineEntry::AssistantReply {
                                text,
                                ..
                            }
                            | crate::timeline_projection::CanonicalTimelineEntry::User {
                                text,
                                ..
                            } => {
                                crate::markdown::prewarm_markdown_cache(text);
                            }
                            _ => {}
                        }
                    }
                    let diff_fp = crate::workbench_deep::fingerprint_diffs(&diffs_for_parse);
                    let (parsed_diffs, had_secret) =
                        crate::diff::build_diff_files(&diffs_for_parse);
                    (
                        messages,
                        TimelineProjectionCache {
                            key,
                            projected: Arc::new(projected),
                        },
                        diff_fp,
                        parsed_diffs,
                        had_secret,
                    )
                })
                .await
                .map_err(|e| e.to_string())?;

            Ok::<_, String>((
                messages,
                older,
                forms,
                permissions,
                diffs,
                todos,
                inbox,
                goal,
                timeline_cache,
                diff_fp,
                parsed_diffs,
                had_secret,
            ))
        });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation || app.tab_memory.load_epoch != load_epoch
                    || app.selected_session_id.as_deref() != Some(session_id.as_str())
                {
                    return;
                }
                app.active_session.loading = false;
                match result {
                    Ok(Ok((
                        messages,
                        older,
                        forms,
                        permissions,
                        diffs,
                        todos,
                        inbox,
                        goal,
                        timeline_cache,
                        diff_fp,
                        parsed_diffs,
                        had_secret,
                    ))) => {
                        app.sync_form_drafts(&forms, window, cx);
                        if forms.is_empty() && permissions.is_empty() {
                            app.attention_sessions.remove(&session_id);
                        } else {
                            app.attention_sessions.insert(session_id.clone());
                        }
                        app.tab_memory.history.refresh_complete(older);
                        app.active_session.messages = messages;
                        app.active_session.forms = forms;
                        app.active_session.permissions = permissions;
                        app.active_session.todos = todos;
                        app.active_session.inbox = inbox;
                        if app.goal_epoch == goal_epoch && let Ok(goal) = goal {
                            app.active_session.goal = goal;
                        }
                        *app.timeline_cache.borrow_mut() = Some(timeline_cache);
                        if app.review_diff_mode == ReviewDiffMode::LastTurn {
                            app.active_session.diffs = diffs;
                            app.review_diff_fingerprint.set(diff_fp);
                            app.review_diff_had_secret.set(had_secret);
                            app.review_diff_state.update(cx, |state, cx| {
                                state.set_files(parsed_diffs, cx);
                            });
                        }
                        if app.auto_approve {
                            app.sweep_pending_permissions(window, cx);
                        }
                        let dir = app.active_directory(cx);
                        if !dir.is_empty() && app.catalog_directory.as_deref() != Some(dir.as_str())
                        {
                            app.load_catalog_for_directory(dir, window, cx);
                        }
                        // An in-place refresh must respect a reader who scrolled up.
                        if app.timeline_pinned_bottom && !app.is_timeline_scrolled_up(cx) {
                            app.scroll_timeline_to_end(cx);
                        }
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Failed to load session: {err}"));
                    }
                    Err(err) => {
                        app.status_banner = Some(format!("Session task stopped: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn load_catalog_for_directory(
        &mut self,
        directory: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.catalog_directory = Some(directory.clone());
        let client = self.client.clone();
        let generation = self.generation;
        let revision = self.provider_setup.revision;
        if self.provider_setup.auth_directory != directory { self.provider_setup.catalog_notice=None; }
        let dir = directory.clone();
        let task = self.runtime.spawn(async move {
            let agents = client.list_agents(&dir).await.unwrap_or_default();
            let models = client.list_models(&dir).await;
            let commands = client.list_commands(&dir).await.unwrap_or_default();
            let skills = client.list_skills(&dir).await.unwrap_or_default();
            let files = client.fs_find(&dir, "", 80).await.unwrap_or_default();
            let references = client.list_references(&dir).await.unwrap_or_default();
            let providers = client.list_providers(&dir).await;
            (agents, models, commands, skills, files, references, providers)
        });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok((agents, models, commands, skills, files, references, providers)) = task.await
            {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if app.generation != generation || app.catalog_directory.as_ref() != Some(&directory) {
                        return;
                    }
                    app.agents = agents;
                    if app.provider_setup.revision == revision {
                        if let Ok(models)=models {app.models=models; app.adopt_model_preferences();}
                        if let Ok(providers)=providers {app.providers=providers;}
                    }
                    app.commands = commands;
                    app.skills = skills;
                    app.project_files = files;
                    app.references = references;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn switch_agent(&mut self, agent_id: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.page == Page::NewSession {
            self.draft_agent = agent_id;
            cx.notify();
            return;
        }
        let Some(session_id) = self.selected_session_id.clone() else {
            return;
        };
        // Save current agent's model before switching, and restore remembered model for target agent.
        if let Some(s) = self.sessions.iter().find(|s| s.id == session_id)
            && let Some(prev_agent) = s.agent.clone()
            && let Some(prev_model) = s.model.clone()
        {
            self.agent_models.insert(prev_agent, prev_model);
            self.persist_prefs();
        }
        let remembered = self.agent_models.get(&agent_id).cloned();
        if let Some(s) = self.sessions.iter_mut().find(|s| s.id == session_id) {
            s.agent = Some(agent_id.clone());
        }
        cx.notify();
        let client = self.client.clone();
        let generation = self.generation;
        let sid_clone = session_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.switch_agent(&sid_clone, &agent_id).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Err(err)) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if app.generation == generation {
                        app.status_banner = Some(format!("Could not switch agent: {err}"));
                        cx.notify();
                    }
                });
            }
        })
        .detach();
        if let Some(model) = remembered {
            self.switch_model(model, window, cx);
        }
    }

    pub fn cycle_active_agent(&mut self, reverse: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.page == Page::NewSession {
            self.draft_agent = cycle_primary_mode(&self.draft_agent, &self.agents, reverse);
            cx.notify();
            return;
        }
        let current = self
            .selected_session_id
            .as_deref()
            .and_then(|id| self.sessions.iter().find(|s| s.id == id))
            .and_then(|s| s.agent.clone())
            .unwrap_or_else(|| "build".into());
        let next = cycle_primary_mode(&current, &self.agents, reverse);
        self.switch_agent(next, window, cx);
    }

    pub fn switch_model(&mut self, model: ModelRef, window: &mut Window, cx: &mut Context<Self>) {
        if let (Some(provider),Some(id)) = (&model.provider_id,&model.model_id) {
            let mid=crate::model_catalog_ui::model_key(provider,id);
            self.recent_models.retain(|m| m != &mid);
            self.recent_models.insert(0, mid);
            self.recent_models.truncate(12);
        }
        if self.page == Page::NewSession {
            self.draft_model = Some(model);
            self.persist_prefs();
            cx.notify();
            return;
        }
        let Some(session_id) = self.selected_session_id.clone() else {
            self.persist_prefs();
            return;
        };
        let Some(session) = self.sessions.iter_mut().find(|s| s.id == session_id) else {return};
        let previous = session.model.replace(model.clone());
        let agent = session.agent.clone();
        let previous_agent = agent.as_ref().and_then(|ag| self.agent_models.insert(ag.clone(),model.clone()));
        self.persist_prefs();
        cx.notify();
        let client = self.client.clone();
        let generation = self.generation;
        let (target,requested)=(session_id.clone(),model.clone());
        let task = self.runtime.spawn(async move { client.switch_model(&target, &requested).await });
        cx.spawn_in(window, async move |owner, cx| {
            let error = match task.await {
                Ok(Ok(_)) => return,
                Ok(Err(err)) => err.to_string(),
                Err(_) => "Request interrupted".to_string(),
            };
            let _ = owner.update_in(cx, |app, _, cx| {
                if app.generation != generation {return}
                let Some(session)=app.sessions.iter_mut().find(|s|s.id==session_id) else {return};
                if session.model.as_ref()!=Some(&model){return}
                session.model=previous;
                if let Some(ag)=agent && app.agent_models.get(&ag)==Some(&model) {
                    if let Some(old)=previous_agent {app.agent_models.insert(ag,old);}
                    else {app.agent_models.remove(&ag);}
                }
                app.persist_prefs();
                app.status_banner=Some(format!("Could not switch model: {error}"));
                cx.notify();
            });
        }).detach();
    }

    pub fn begin_group_session(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.select_session(id.clone(), window, cx);
        self.begin_rename_session(id.clone(), window, cx);
        self.editing_group = true;
        let group = self.sessions.iter().find(|s| s.id == id).and_then(SessionInfo::thread_group).unwrap_or_default().to_owned();
        self.rename_input.update(cx, |field, cx| field.set_value(group, window, cx));
        cx.notify();
    }

    pub fn begin_rename_session(
        &mut self,
        session_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self
            .sessions
            .iter()
            .find(|s| s.id == session_id)
            .and_then(|s| s.title.clone())
            .unwrap_or_default();
        self.editing_group = false;
        self.renaming_session_id = Some(session_id);
        self.rename_input.update(cx, |field, cx| {
            field.set_value(current, window, cx);
            field.focus(window, cx);
        });
        cx.notify();
    }

    pub fn cancel_rename_session(&mut self, cx: &mut Context<Self>) {
        self.renaming_session_id = None;
        cx.notify();
    }

    pub fn commit_rename_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session_id) = self.renaming_session_id.take() else {
            return;
        };
        let title = self.rename_input.read(cx).value().trim().to_owned();
        if self.editing_group {
            if title.encode_utf16().count() > 80 {
                self.status_banner = Some("Group names can contain up to 80 characters.".into());
                self.renaming_session_id = Some(session_id);
                cx.notify();
                return;
            }
            let client = self.client.clone();
            let generation = self.generation;
            let sid = session_id.clone();
            let name = title.clone();
            let job = self.runtime.spawn(async move { client.update_session_group(&sid, &name).await });
            cx.spawn_in(window, async move |owner, cx| {
                let result = job.await;
                let _ = owner.update_in(cx, |app, _, cx| {
                    if app.generation != generation { return; }
                    match result {
                        Ok(Ok(())) => {
                            if let Some(session) = app.sessions.iter_mut().find(|s| s.id == session_id) {
                                session.metadata.get_or_insert_with(Default::default).group =
                                    (!title.is_empty()).then_some(Value::String(title));
                            }
                            app.sidebar_mode = SidebarMode::ByProject;
                        }
                        Ok(Err(e)) => app.status_banner = Some(format!("Could not change group: {e}")),
                        Err(e) => app.status_banner = Some(e.to_string()),
                    }
                    cx.notify();
                });
            }).detach();
            cx.notify();
            return;
        }
        if title.is_empty() {
            cx.notify();
            return;
        }
        if let Some(s) = self.sessions.iter_mut().find(|s| s.id == session_id) {
            s.title = Some(title.clone());
        }
        cx.notify();
        let client = self.client.clone();
        let generation = self.generation;
        let task = self
            .runtime
            .spawn(async move { client.update_session_title(&session_id, &title).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Err(err)) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if app.generation == generation {
                        app.status_banner = Some(format!("Could not rename session: {err}"));
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub fn archive_session(
        &mut self,
        session_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.archive_session(&sid, true).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(())) => {
                        app.sessions.retain(|s| s.id != session_id);
                        app.active_sessions.remove(&session_id);
                        app.attention_sessions.remove(&session_id);
                        app.sync_elapsed_tick(window, cx);
                        app.session_removed(&session_id, cx);
                        app.close_tab(&session_id, window, cx);
                        app.status_banner = Some("Session archived.".into());
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Could not archive session: {err}"));
                    }
                    Err(err) => {
                        app.status_banner = Some(format!("Archive task stopped: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn delete_session(
        &mut self,
        session_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.delete_session(&sid).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(())) => {
                        app.sessions.retain(|s| s.id != session_id);
                        app.active_sessions.remove(&session_id);
                        app.attention_sessions.remove(&session_id);
                        app.sync_elapsed_tick(window, cx);
                        app.session_removed(&session_id, cx);
                        app.close_tab(&session_id, window, cx);
                        app.status_banner = Some("Session deleted.".into());
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Could not delete session: {err}"));
                    }
                    Err(err) => {
                        app.status_banner = Some(format!("Delete task stopped: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn fork_active_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fork_active_session_before(None, window, cx);
    }

    pub fn fork_active_session_before(
        &mut self,
        before: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session_id) = self.selected_session_id.clone() else {
            return;
        };
        let client = self.client.clone();
        let generation = self.generation;
        let task = self
            .runtime
            .spawn(async move { client.fork_session(&session_id, before.as_deref()).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(forked)) => {
                        let id = forked.id.clone();
                        app.sessions.insert(0, forked);
                        app.status_banner = Some("Forked session opened.".into());
                        app.select_session(id, window, cx);
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Could not fork session: {err}"));
                    }
                    Err(err) => {
                        app.status_banner = Some(format!("Fork task stopped: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn copy_active_session_id(&mut self, cx: &mut Context<Self>) {
        if let Some(sid) = self.selected_session_id.clone() {
            cx.write_to_clipboard(ClipboardItem::new_string(sid.clone()));
            self.status_banner = Some(format!("Copied session ID {sid}"));
            cx.notify();
        }
    }

    pub(crate) fn sync_form_drafts(
        &mut self,
        forms: &[redcode_client::FormInfo],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut active_ids: BTreeSet<String> = forms.iter().map(|f| f.id.clone()).collect();
        for f in &self.active_session.forms {
            active_ids.insert(f.id.clone());
        }
        for f in &self.global_forms {
            active_ids.insert(f.id.clone());
        }
        self.form_drafts.retain(|id, _| active_ids.contains(id));
        for form in forms {
            if !self.form_drafts.contains_key(&form.id) {
                let draft = FormDraft::new(form, window, cx);
                self.form_drafts.insert(form.id.clone(), draft);
            }
        }
    }

    pub fn active_directory(&self, cx: &App) -> String {
        if self.page == Page::NewSession {
            let directory=self.new_session_dir_input.read(cx).value();
            if !directory.trim().is_empty() { return directory.trim().to_owned(); }
        }
        self.selected_session_id
            .as_deref()
            .and_then(|id| self.sessions.iter().find(|s| s.id == id))
            .map(|s| s.location.directory.clone())
            .or_else(|| self.sessions.first().map(|s| s.location.directory.clone()))
            .unwrap_or_else(|| self.new_session_dir_input.read(cx).value().trim().to_owned())
    }

    pub fn choose_project_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chooser = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open project folder in Redcode".into()),
        });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(Some(paths))) = chooser.await
                && let Some(path) = paths.into_iter().next()
            {
                let dir = path.display().to_string();
                let _ = owner.update_in(cx, |app, window, cx| {
                    if app.page == Page::NewSession {
                        app.select_draft_directory(dir, window, cx);
                    } else {
                        app.new_session_dir_input
                            .update(cx, |field, cx| field.set_value(dir.clone(), window, cx));
                        app.create_session_in(Some(dir), None, window, cx);
                    }
                });
            }
        })
        .detach();
    }

    pub fn create_session_in(
        &mut self,
        directory: Option<String>,
        agent: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = directory
            .filter(|d| !d.trim().is_empty())
            .unwrap_or_else(|| self.active_directory(cx));
        if dir.is_empty() {
            self.status_banner = Some("Choose a project folder to create a session.".into());
            cx.notify();
            return;
        }
        let client = self.client.clone();
        let generation = self.generation;
        let title = if agent == Some("review") {
            Some("Autonomous PR Review".to_owned())
        } else {
            None
        };
        let task = self
            .runtime
            .spawn(async move { client.create_session(&dir, title.as_deref(), agent).await });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match result {
                    Ok(Ok(created)) => {
                        let id = created.id.clone();
                        app.sessions.insert(0, created);
                        app.status_banner = None;
                        app.select_session(id, window, cx);
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Could not create session: {err}"));
                    }
                    Err(err) => {
                        app.status_banner = Some(format!("Create session interrupted: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn send_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.send_prompt_with_alternate(false, window, cx);
    }

    pub fn send_prompt_with_alternate(
        &mut self,
        alternate: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .uploading_attachments
            .iter()
            .any(|item| item.error.is_none())
        {
            self.status_banner =
                Some("Wait for the attachment upload or cancel it before sending.".into());
            cx.notify();
            return;
        }
        if self.page == Page::NewSession {
            self.submit_new_session_draft(window, cx);
            return;
        }
        let Some(session_id) = self.selected_session_id.clone() else {
            self.status_banner = Some("Select or create a session first.".into());
            cx.notify();
            return;
        };
        if self.unavailable_thread().is_some() {
            self.status_banner = Some("This session cannot be found.".into());
            cx.notify();
            return;
        }
        let raw_text = self.composer_input.read(cx).value().trim().to_owned();
        if self.active_session.sending || self.queue_pending.contains(&session_id) {
            return;
        }
        if raw_text.is_empty()
            && self.composer_comments.is_empty()
            && self.composer_attachments.is_empty()
        {
            if alternate
                && self.composer_mode == ComposerMode::Normal
                && self.uploading_attachments.is_empty()
                && self.queue_edit.is_none()
                && self.active_sessions.contains(&session_id)
                && let Some(id) = self.first_queued_prompt()
            {
                self.promote_inbox_to_steer(id, window, cx);
            }
            return;
        }
        if let Some((id, _)) = &self.queue_edit {
            self.submit_queue_edit(id.clone(), raw_text, alternate, window, cx);
            return;
        }

        // Shell mode (`!`): execute directly via POST /api/session/:id/shell (cannot be queued).
        if self.composer_mode == ComposerMode::Shell {
            let cmd = raw_text.trim_start_matches('!').trim().to_owned();
            if cmd.is_empty() {
                return;
            }
            self.shell_history.push(cmd.clone());
            self.set_composer_text_and_focus(String::new(), window, cx);
            let client = self.client.clone();
            let generation = self.generation;
            let sid = session_id.clone();
            let task = self
                .runtime
                .spawn(async move { client.session_shell(&sid, &cmd).await });
            cx.spawn_in(window, async move |owner, cx| {
                let res = task.await;
                let _ = owner.update_in(cx, |app, w, cx| {
                    if app.generation != generation {
                        return;
                    }
                    match res {
                        Ok(Ok(_)) => {
                            app.status_banner = Some("Shell command executed.".into());
                            if !app.sse_connected {
                                app.reload_active_session(session_id, w, cx);
                            }
                        }
                        Ok(Err(e)) => {
                            app.status_banner = Some(format!("Shell command failed: {e}"));
                        }
                        Err(e) => {
                            app.status_banner = Some(format!("Shell task stopped: {e}"));
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
            cx.notify();
            return;
        }

        self.prompt_history.push(raw_text.clone());

        // Special `/queue <text>` prefix forces queue delivery while running.
        let mut forced_queue = false;
        let text = if let Some(rest) = strip_queue_prefix(&raw_text, &self.commands) {
            if rest.is_empty() {
                self.set_composer_text_and_focus(String::new(), window, cx);
                cx.notify();
                return;
            }
            forced_queue = true;
            rest
        } else {
            raw_text
        };

        // Handle all 16 client-side built-in slash commands + server custom commands.
        if !forced_queue
            && let Some((cmd_name, cmd_args)) = crate::composer::parse_slash_submission(&text)
        {
            self.set_composer_text_and_focus(String::new(), window, cx);
            match cmd_name.as_str() {
                "goal" => {
                    self.goal_dialog_open = true;
                    if !cmd_args.is_empty() {
                        self.goal_input
                            .update(cx, |f, cx| f.set_value(cmd_args, window, cx));
                    }
                    self.reload_session_goal(session_id, window, cx);
                    cx.notify();
                    return;
                }
                "new" => {
                    self.open_new_session_draft(window, cx);
                    return;
                }
                "undo" => {
                    self.undo_last_turn(window, cx);
                    return;
                }
                "redo" => {
                    self.redo_staged_revert(window, cx);
                    return;
                }
                "compact" => {
                    self.compact_active_session(window, cx);
                    return;
                }
                "fork" => {
                    self.fork_active_session(window, cx);
                    return;
                }
                "export" => {
                    self.export_active_session(window, cx);
                    return;
                }
                "open" => {
                    self.open_inspector_ext(InspectorTab::File, window, cx);
                    return;
                }
                "mcp" => {
                    self.page = Page::Connection;
                    self.select_settings_section(SettingsSection::Extensions, window, cx);
                    cx.notify();
                    return;
                }
                "model" => {
                    self.page = Page::Connection;
                    self.select_settings_section(SettingsSection::Models, window, cx);
                    cx.notify();
                    return;
                }
                "connect" => {
                    self.page = Page::Connection;
                    self.select_settings_section(SettingsSection::Providers, window, cx);
                    cx.notify();
                    return;
                }
                "reload" => {
                    self.refresh_all(window, cx);
                    return;
                }
                "agent" => {
                    if cmd_args.is_empty() {
                        self.cycle_active_agent(false, window, cx);
                    } else {
                        self.switch_agent(cmd_args, window, cx);
                    }
                    return;
                }
                "reasoning" => {
                    let next = if cmd_args.is_empty() {
                        match self.reasoning_mode {
                            ReasoningMode::Default | ReasoningMode::Single => ReasoningMode::Dual,
                            ReasoningMode::Dual => ReasoningMode::Observe,
                            ReasoningMode::Observe => ReasoningMode::Single,
                        }
                    } else {
                        ReasoningMode::from_api(&cmd_args)
                    };
                    self.set_reasoning_mode(next, window, cx);
                    return;
                }
                "intelligence" => {
                    self.open_intelligence_dialog(window, cx);
                    return;
                }
                "btw" => {
                    if !cmd_args.is_empty() {
                        self.btw_input
                            .update(cx, |f, cx| f.set_value(cmd_args, window, cx));
                    }
                    self.open_inspector_ext(InspectorTab::Btw, window, cx);
                    return;
                }
                "review" if cmd_args.is_empty() => {
                    self.create_session_in(None, Some("review"), window, cx);
                    return;
                }
                _ => {
                    let client = self.client.clone();
                    let generation = self.generation;
                    let sid = session_id.clone();
                    let task = self.runtime.spawn(async move {
                        client
                            .run_command_in_session(&sid, &cmd_name, &cmd_args)
                            .await
                    });
                    cx.spawn_in(window, async move |owner, cx| {
                        let res = task.await;
                        let _ = owner.update_in(cx, |app, w, cx| {
                            if app.generation != generation {
                                return;
                            }
                            match res {
                                Ok(Ok(())) => {
                                    app.status_banner = Some("Slash command executed.".into());
                                    if !app.sse_connected {
                                        app.reload_active_session(session_id, w, cx);
                                    }
                                }
                                Ok(Err(e)) => {
                                    app.status_banner = Some(format!("Command failed: {e}"));
                                }
                                Err(e) => {
                                    app.status_banner = Some(format!("Command interrupted: {e}"));
                                }
                            }
                            cx.notify();
                        });
                    })
                    .detach();
                    cx.notify();
                    return;
                }
            }
        }

        let submitted = self.composer_input.read(cx).value().to_string();
        let comments = self.composer_comments.clone();
        let is_running = self.active_sessions.contains(&session_id);
        let delivery = if forced_queue {
            Some(PromptDelivery::Queue)
        } else if is_running {
            let base = self.delivery_mode;
            let chosen = if alternate {
                match base {
                    PromptDelivery::Steer => PromptDelivery::Queue,
                    PromptDelivery::Queue => PromptDelivery::Steer,
                }
            } else {
                base
            };
            Some(chosen)
        } else {
            None
        };
        let submitted_files = self.composer_attachments.clone();
        let mut body = self.composer_context.build(&text, &submitted_files, &comments, &self.active_directory(cx));
        if let Some(delivery) = delivery {
            body["delivery"] = serde_json::json!(delivery);
        }

        self.active_session.sending = true;
        self.queue_pending.insert(session_id.clone());
        cx.notify();

        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let task = self.runtime.spawn(async move {
            client.admit_inbox(&sid, &body).await
        });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                app.queue_pending.remove(&session_id);
                if app.selected_session_id.as_deref() != Some(&session_id) {
                    if matches!(result, Ok(Ok(()))) {
                        if let Some(draft) = app.session_drafts.get_mut(&session_id)
                            && draft.text == submitted
                            && draft.attachments == submitted_files
                            && draft.comments == comments
                            && draft.queue_edit.is_none()
                        {
                            draft.text.clear();
                            draft.selection = None;
                            draft.comments.clear();
                            draft.attachments.clear();
                            draft.context = Default::default();
                            draft.metadata.clear();
                        }
                        app.persist_prefs();
                        cx.notify();
                    }
                    if !matches!(result, Ok(Ok(()))) {
                        app.status_banner =
                            Some(format!("Could not send the prompt in {session_id}."));
                        cx.notify();
                    }
                    return;
                }
                app.active_session.sending = false;
                match result {
                    Ok(Ok(())) => {
                        if app.composer_input.read(cx).value().as_str() == submitted
                            && app.composer_comments == comments
                            && app.composer_attachments == submitted_files
                            && app.queue_edit.is_none()
                        {
                            app.clear_composer_attachments();
                            app.composer_context = Default::default();
                            app.composer_comments.clear();
                            app.composer_last_snapshot.clear();
                            app.composer_input
                                .update(cx, |field, cx| field.set_value("", window, cx));
                            app.notify_composer(cx);
                        }
                        if !is_running && !forced_queue {
                            app.timeline_pinned_bottom = true;
                            app.scroll_timeline_to_end(cx);
                        }
                        app.status_banner = None;
                        if is_running || forced_queue {
                            app.reload_session_inbox(session_id.clone(), window, cx);
                        } else if !app.sse_connected {
                            app.reload_active_session(session_id, window, cx);
                        }
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Failed to send prompt: {err}"));
                    }
                    Err(err) => {
                        app.status_banner = Some(format!("Prompt task stopped: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn interrupt_active_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session_id) = self.selected_session_id.clone() else {
            return;
        };
        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.interrupt_session(&sid).await });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation || app.selected_session_id.as_deref() != Some(&session_id) {
                    return;
                }
                match result {
                    Ok(Ok(interrupted)) => {
                        app.status_banner = Some(if interrupted {
                            "Interrupted active execution.".into()
                        } else {
                            "Session is idle.".into()
                        });
                        app.reload_active_session(session_id, window, cx);
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Interrupt failed: {err}"));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn set_form_string(
        &mut self,
        form_id: &str,
        key: String,
        value: String,
        cx: &mut Context<Self>,
    ) {
        if let Some(draft) = self.form_drafts.get_mut(form_id) {
            draft.values.strings.insert(key, value);
            cx.notify();
        }
    }

    pub fn toggle_form_bool(&mut self, form_id: &str, key: String, cx: &mut Context<Self>) {
        if let Some(draft) = self.form_drafts.get_mut(form_id) {
            let next = !draft.values.bools.get(&key).copied().unwrap_or(false);
            draft.values.bools.insert(key, next);
            cx.notify();
        }
    }

    pub fn toggle_form_multiselect(
        &mut self,
        form_id: &str,
        key: String,
        value: String,
        cx: &mut Context<Self>,
    ) {
        if let Some(draft) = self.form_drafts.get_mut(form_id) {
            let entry = draft.values.multiselects.entry(key).or_default();
            if !entry.remove(&value) {
                entry.insert(value);
            }
            cx.notify();
        }
    }

    pub fn submit_form(&mut self, form_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self
            .active_session
            .forms
            .iter()
            .chain(self.global_forms.iter())
            .find(|f| f.id == form_id)
            .cloned()
        else {
            return;
        };
        let target_session_id = if !form.session_id.trim().is_empty() {
            form.session_id.clone()
        } else if let Some(sid) = self.selected_session_id.clone() {
            sid
        } else {
            return;
        };
        let Some(draft) = self.form_drafts.get(&form_id) else {
            return;
        };
        let answer = match draft.build_answer(&form, cx) {
            Ok(ans) => ans,
            Err(msg) => {
                self.status_banner = Some(msg);
                cx.notify();
                return;
            }
        };

        let client = self.client.clone();
        let generation = self.generation;
        let sid = target_session_id.clone();
        let fid = form_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.reply_form(&sid, &fid, &answer).await });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match result {
                    Ok(Ok(())) => {
                        app.status_banner = None;
                        app.form_drafts.remove(&form_id);
                        app.global_forms.retain(|f| f.id != form_id);
                        if app.selected_session_id.as_deref() == Some(target_session_id.as_str()) {
                            app.reload_active_session(target_session_id, window, cx);
                        } else {
                            app.reload_global_attention(window, cx);
                        }
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Form submission failed: {err}"));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn cancel_form(&mut self, form_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let target_session_id = self
            .active_session
            .forms
            .iter()
            .chain(self.global_forms.iter())
            .find(|f| f.id == form_id)
            .map(|f| f.session_id.clone())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| self.selected_session_id.clone());
        let Some(session_id) = target_session_id else {
            return;
        };
        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let fid = form_id.clone();
        let task = self.runtime.spawn(async move {
            client
                .cancel_form(&sid, &fid, Some("Dismissed from GPUI desktop"))
                .await
        });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match result {
                    Ok(Ok(())) => {
                        app.form_drafts.remove(&form_id);
                        app.global_forms.retain(|f| f.id != form_id);
                        if app.selected_session_id.as_deref() == Some(session_id.as_str()) {
                            app.reload_active_session(session_id, window, cx);
                        } else {
                            app.reload_global_attention(window, cx);
                        }
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Could not cancel form: {err}"));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn reply_checkpoint(
        &mut self,
        form_id: String,
        decision: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target_session_id = self
            .active_session
            .forms
            .iter()
            .chain(self.global_forms.iter())
            .find(|f| f.id == form_id)
            .map(|f| f.session_id.clone())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| self.selected_session_id.clone());
        let Some(session_id) = target_session_id else {
            return;
        };
        let mut answer = BTreeMap::new();
        answer.insert("decision".to_owned(), json!(decision));
        if let Some(note) = self
            .form_drafts
            .get(&form_id)
            .and_then(|d| d.checkpoint_note_text(cx))
        {
            answer.insert("note".to_owned(), json!(note));
        }

        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let fid = form_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.reply_form(&sid, &fid, &answer).await });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match result {
                    Ok(Ok(())) => {
                        app.status_banner = None;
                        app.form_drafts.remove(&form_id);
                        app.global_forms.retain(|f| f.id != form_id);
                        if app.selected_session_id.as_deref() == Some(session_id.as_str()) {
                            app.reload_active_session(session_id, window, cx);
                        } else {
                            app.reload_global_attention(window, cx);
                        }
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Checkpoint reply failed: {err}"));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn reload_global_attention(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let dir = self.active_directory(cx);
        let generation = self.generation;
        let task = self.runtime.spawn(async move { client.pending_requests(&dir).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok((forms, perms, partial)) = task.await {
                let _ = owner.update_in(cx, |app, window, cx| {
                    if app.generation != generation {
                        return;
                    }
                    if partial {
                        app.status_banner = Some("Some Inbox locations are unavailable.".into());
                    }
                    app.sync_form_drafts(&forms, window, cx);
                    app.global_forms = forms;
                    app.global_permissions = perms;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn run_terminal_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let directory = self.active_directory(cx);
        if directory.is_empty() {
            self.status_banner = Some("Select a session to run terminal commands.".into());
            cx.notify();
            return;
        }
        let command = self.terminal_cmd_input.read(cx).value().trim().to_owned();
        if command.is_empty() {
            return;
        }
        self.terminal_cmd_input
            .update(cx, |field, cx| field.set_value("", window, cx));

        let client = self.client.clone();
        let generation = self.generation;
        let dir = directory.clone();
        let cmd_for_api = command.clone();
        let spawn_task = self
            .runtime
            .spawn(async move { client.run_shell(&dir, &cmd_for_api).await });

        cx.spawn_in(window, async move |owner, cx| {
            let result = spawn_task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match result {
                    Ok(Ok(info)) => {
                        let shell_id = info.id.clone();
                        app.active_session.terminals.insert(
                            0,
                            TerminalEntry {
                                id: info.id,
                                command: info.command,
                                status: info.status,
                                exit_code: info.exit,
                                output: String::new(),
                                cursor: 0,
                            },
                        );
                        app.poll_terminal_output(directory, shell_id, window, cx);
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Failed to start shell command: {err}"));
                    }
                    Err(err) => {
                        app.status_banner = Some(format!("Shell task stopped: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn poll_terminal_output(
        &mut self,
        directory: String,
        shell_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let generation = self.generation;
        let (tx, mut rx) = mpsc::unbounded_channel();
        let sid = shell_id.clone();
        let dir = directory.clone();

        let poller = self.runtime.spawn(async move {
            let mut cursor: u64 = 0;
            for _ in 0..240 {
                let info = client.get_shell(&dir, &sid).await.ok();
                let out = client.shell_output(&dir, &sid, cursor, 65536).await.ok();
                if let Some(ref o) = out {
                    cursor = o.cursor;
                }
                let done = info.as_ref().is_some_and(|i| i.status != "running")
                    && out.as_ref().is_none_or(|o| o.cursor >= o.size);
                if tx.send((info, out)).is_err() || done {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        });
        let abort = AbortOnDrop(poller.abort_handle());

        cx.spawn_in(window, async move |owner, cx| {
            let _abort = abort;
            while let Some((info, out)) = rx.recv().await {
                let alive = owner.update_in(cx, |app, _, cx| {
                    if app.generation != generation {
                        return false;
                    }
                    if let Some(entry) = app
                        .active_session
                        .terminals
                        .iter_mut()
                        .find(|t| t.id == shell_id)
                    {
                        if let Some(i) = info {
                            entry.status = i.status;
                            entry.exit_code = i.exit;
                        }
                        if let Some(o) = out {
                            if !o.output.is_empty() {
                                entry.output.push_str(&o.output);
                            }
                            entry.cursor = o.cursor;
                        }
                        cx.notify();
                        true
                    } else {
                        false
                    }
                });
                if !matches!(alive, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn kill_terminal(&mut self, shell_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let directory = self.active_directory(cx);
        if directory.is_empty() {
            return;
        }
        let client = self.client.clone();
        let sid = shell_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.kill_shell(&directory, &sid).await });

        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(())) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if let Some(entry) = app
                        .active_session
                        .terminals
                        .iter_mut()
                        .find(|t| t.id == shell_id)
                    {
                        entry.status = "killed".into();
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn generate_worker_invite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.invite_id_input.read(cx).value().trim().to_owned();
        if id.is_empty() {
            self.status_banner = Some("Enter a worker ID (e.g. rpi-01).".into());
            cx.notify();
            return;
        }
        let tags: Vec<String> = self
            .invite_tags_input
            .read(cx)
            .value()
            .split(',')
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty())
            .collect();
        let client = self.client.clone();
        let generation = self.generation;
        let task = self
            .runtime
            .spawn(async move { client.invite_worker(&id, &tags).await });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, _, cx| {
                if app.generation != generation {
                    return;
                }
                match result {
                    Ok(Ok(invite)) => {
                        app.latest_invite = Some(invite);
                        app.status_banner = Some(
                            "Reverse-tunnel invitation ready. Copy the command below for your K8s / NAT host."
                                .into(),
                        );
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Failed to create worker invite: {err}"));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn copy_text(&mut self, text: String, label: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.status_banner = Some(format!("Copied {label} to clipboard."));
        cx.notify();
    }

    pub fn build_palette_actions(&self, cx: &mut Context<Self>) -> Vec<MenuAction> {
        let entity = cx.entity().downgrade();
        fn make(
            entity: &WeakEntity<RedcodeDesktop>,
            id: &'static str,
            label: &str,
            keywords: &[&str],
            f: impl Fn(&mut RedcodeDesktop, &mut Window, &mut Context<RedcodeDesktop>) + 'static,
        ) -> (&'static str, MenuAction) {
            let weak = entity.clone();
            let action = MenuAction::new(label.to_owned(), move |window, cx| {
                let _ = weak.update(cx, |app, cx| f(app, window, cx));
            })
            .keywords(keywords.iter().copied());
            (id, action)
        }

        let mut tagged: Vec<(&'static str, MenuAction)> = vec![
            make(
                &entity,
                "session.new",
                "New Draft Session",
                &["new", "draft", "thread", "create", "chat"],
                |app, w, cx| {
                    app.open_new_session_draft(w, cx);
                },
            ),
            make(
                &entity,
                "workspace.new",
                "Open Project Folder…",
                &["folder", "directory", "project", "open", "workspace"],
                |app, w, cx| {
                    app.choose_project_folder(w, cx);
                },
            ),
            make(
                &entity,
                "session.previous",
                "Previous Session",
                &["back", "history", "previous", "session"],
                |app, w, cx| {
                    app.navigate_back(w, cx);
                },
            ),
            make(
                &entity,
                "session.next",
                "Next Session",
                &["forward", "history", "next", "session"],
                |app, w, cx| {
                    app.navigate_forward(w, cx);
                },
            ),
            make(
                &entity,
                "home.open",
                "Home Dashboard",
                &["home", "dashboard", "overview", "usage"],
                |app, w, cx| {
                    app.open_home_page(w, cx);
                },
            ),
            make(
                &entity,
                "settings.open",
                "Settings",
                &["settings", "preferences", "modal", "shortcuts", "theme"],
                |app, _, cx| {
                    app.toggle_settings_modal(cx);
                },
            ),
            make(
                &entity,
                "composer.attach",
                "Attach Files",
                &["attach", "upload", "file", "image", "composer"],
                |app, w, cx| {
                    app.pick_composer_attachments(w, cx);
                },
            ),
            make(
                &entity,
                "session.quick_new",
                "New Session",
                &["thread", "create", "chat"],
                |app, w, cx| {
                    app.create_session_in(None, None, w, cx);
                },
            ),
            make(
                &entity,
                "review.start",
                "New Autonomous PR Review",
                &["review", "pr", "audit", "read-only"],
                |app, w, cx| {
                    app.create_session_in(None, Some("review"), w, cx);
                },
            ),
            make(
                &entity,
                "tab.reopen",
                "Reopen Closed Tab (Ctrl+Shift+T)",
                &["tab", "reopen", "undo"],
                |app, w, cx| {
                    app.reopen_closed_tab(w, cx);
                },
            ),
            make(
                &entity,
                "sidebar.toggle",
                "Toggle Sidebar",
                &["left", "panel", "sessions"],
                |app, _, cx| {
                    app.toggle_sidebar(cx);
                },
            ),
            make(
                &entity,
                "review.toggle",
                "Toggle Inspector Panel",
                &["right", "review", "diff", "workbench"],
                |app, _, cx| {
                    app.toggle_inspector(cx);
                },
            ),
            make(
                &entity,
                "inspector.review",
                "Inspector: Review (Diff)",
                &["diff", "git", "review"],
                |app, w, cx| {
                    app.page = Page::Threads;
                    app.open_inspector_ext(InspectorTab::Review, w, cx);
                },
            ),
            make(
                &entity,
                "inspector.terminal",
                "Inspector: Terminal (PTY)",
                &["shell", "bash", "cmd", "pty"],
                |app, w, cx| {
                    app.page = Page::Threads;
                    app.open_inspector_ext(InspectorTab::Terminal, w, cx);
                },
            ),
            make(
                &entity,
                "inspector.files",
                "Inspector: File Explorer",
                &["files", "tree", "fs"],
                |app, w, cx| {
                    app.page = Page::Threads;
                    app.open_inspector_ext(InspectorTab::File, w, cx);
                },
            ),
            make(
                &entity,
                "goal.toggle",
                "Open /goal Autonomous Dialog",
                &["goal", "autonomous", "loop"],
                |app, _, cx| {
                    app.goal_dialog_open = !app.goal_dialog_open;
                    cx.notify();
                },
            ),
            make(
                &entity,
                "thread.search",
                "Search in Conversation (Ctrl+F)",
                &["find", "search", "thread"],
                |app, _, cx| {
                    app.thread_search_open = !app.thread_search_open;
                    cx.notify();
                },
            ),
            make(
                &entity,
                "page.workers",
                "Go to Server & Workers",
                &["workers", "k8s", "tunnel"],
                |app, _, cx| {
                    app.page = Page::Workers;
                    cx.notify();
                },
            ),
            make(
                &entity,
                "page.agents",
                "Go to Agents & Harnesses",
                &["acp", "antigravity", "claude", "codex"],
                |app, _, cx| {
                    app.page = Page::Harnesses;
                    cx.notify();
                },
            ),
            make(
                &entity,
                "page.settings",
                "Go to Settings",
                &["settings", "density", "motion", "theme"],
                |app, _, cx| {
                    app.page = Page::Connection;
                    cx.notify();
                },
            ),
            make(
                &entity,
                "theme.toggle",
                "Toggle Light / Dark Theme",
                &["scheme", "dark", "light"],
                |app, _, cx| {
                    app.toggle_scheme(cx);
                },
            ),
            make(
                &entity,
                "app.refresh",
                "Refresh All",
                &["reload", "sync"],
                |app, w, cx| {
                    app.refresh_all(w, cx);
                },
            ),
            make(
                &entity,
                "daemon.start",
                "Start Local Daemon (:35555)",
                &["daemon", "start", "serve"],
                |app, w, cx| {
                    app.start_local_daemon(w, cx);
                },
            ),
            make(
                &entity,
                "permissions.auto_approve",
                "Toggle Auto-approve Permissions",
                &["auto", "approve", "permissions", "yolo"],
                |app, w, cx| {
                    app.toggle_auto_approve(w, cx);
                },
            ),
            make(
                &entity,
                "session.fork",
                "Fork Active Session",
                &["fork", "branch", "duplicate"],
                |app, w, cx| {
                    app.fork_active_session(w, cx);
                },
            ),
            make(
                &entity,
                "timeline.system_notices",
                "Toggle Internal System Notices",
                &["system", "synthetic", "agents.md", "noise"],
                |app, _, cx| {
                    app.toggle_system_notices(cx);
                },
            ),
            make(
                &entity,
                "session.interrupt",
                "Interrupt Active Session",
                &["stop", "cancel"],
                |app, w, cx| {
                    app.interrupt_active_session(w, cx);
                },
            ),
            make(
                &entity,
                "daemon.stop",
                "Stop Local Daemon",
                &["server", "daemon", "stop", "service"],
                |app, w, cx| {
                    app.stop_local_daemon_action(w, cx);
                },
            ),
            make(
                &entity,
                "daemon.restart",
                "Restart Local Daemon",
                &["server", "daemon", "restart", "service"],
                |app, w, cx| {
                    app.restart_local_daemon_action(w, cx);
                },
            ),
        ];

        // Order host commands according to `redcode_app::shell::commands::palette`:
        // COMMON_COMMAND_IDS first, then featured commands, then COMMON_VIEW_COMMAND_IDS,
        // then remaining commands.
        let priority_of = |id: &str| -> (u8, usize) {
            if let Some(idx) = COMMON_COMMAND_IDS.iter().position(|c| *c == id) {
                (0, idx)
            } else if matches!(id, "home.open" | "settings.open" | "composer.attach") {
                let idx = match id {
                    "home.open" => 0,
                    "settings.open" => 1,
                    _ => 2,
                };
                (1, idx)
            } else if let Some(idx) = COMMON_VIEW_COMMAND_IDS.iter().position(|c| *c == id) {
                (2, idx)
            } else {
                (3, 0)
            }
        };
        tagged.sort_by_key(|(id, _)| priority_of(id));

        let mut actions: Vec<MenuAction> = tagged.into_iter().map(|(_, action)| action).collect();

        for session in self.sessions.iter().take(100) {
            let sid = session.id.clone();
            let title = session_display_title(session);
            let weak = entity.clone();
            actions.push(
                MenuAction::new(format!("Session: {title}"), move |window, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.select_session(sid.clone(), window, cx);
                    });
                })
                .keywords([session.location.directory.as_str(), session.id.as_str()]),
            );
        }

        for file in self.project_files.iter().filter(|f| !f.is_dir()).take(120) {
            let path = file.path.clone();
            let weak = entity.clone();
            actions.push(
                MenuAction::new(format!("File: {path}"), move |window, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.open_inspector_ext(InspectorTab::File, window, cx);
                        app.open_fs_file(path.clone(), window, cx);
                    });
                })
                .keywords([file.name.as_str(), file.path.as_str()]),
            );
        }

        actions
    }

    /// Keeps the host awake while any Redcode session or external harness run is active.
    pub fn sync_keep_awake(&mut self) {
        let busy_harness = self.has_harness_work();
        self.keep_awake
            .set_active(!self.active_sessions.is_empty() || busy_harness);
    }

    pub(crate) fn has_harness_work(&self) -> bool {
        !self.harness_control.stale && self.harnesses.as_ref().is_some_and(|snap| {
            snap.activity.iter().any(|row| row.working) ||
                snap.runs.iter().any(|run| matches!(run.state.as_str(), "starting" | "running"))
        })
    }

    /// Records a bounded undo snapshot of composer text so undo/redo survives session switches.
    pub fn record_composer_snapshot(&mut self, current: &str) {
        if current == self.composer_last_snapshot {
            return;
        }
        let prev = std::mem::replace(&mut self.composer_last_snapshot, current.to_owned());
        if self.composer_undo_stack.last().map(String::as_str) != Some(prev.as_str()) {
            self.composer_undo_stack.push(prev);
            if self.composer_undo_stack.len() > 64 {
                self.composer_undo_stack.remove(0);
            }
        }
        self.composer_redo_stack.clear();
    }

    pub fn composer_undo(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(prev) = self.composer_undo_stack.pop() else {
            return false;
        };
        let current = self.composer_input.read(cx).value().to_string();
        self.composer_redo_stack.push(current);
        if self.composer_redo_stack.len() > 64 {
            self.composer_redo_stack.remove(0);
        }
        self.composer_last_snapshot = prev.clone();
        self.composer_input
            .update(cx, |f, cx| f.set_value(prev, window, cx));
        self.notify_composer(cx);
        true
    }

    pub fn composer_redo(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(next) = self.composer_redo_stack.pop() else {
            return false;
        };
        let current = self.composer_input.read(cx).value().to_string();
        self.composer_undo_stack.push(current);
        if self.composer_undo_stack.len() > 64 {
            self.composer_undo_stack.remove(0);
        }
        self.composer_last_snapshot = next.clone();
        self.composer_input
            .update(cx, |f, cx| f.set_value(next, window, cx));
        self.notify_composer(cx);
        true
    }

    pub(crate) fn sync_elapsed_tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_keep_awake();
        if self.active_sessions.is_empty() {
            self.elapsed_tick_task = None;
            return;
        }
        if self.elapsed_tick_task.is_some() {
            return;
        }
        // One pending repaint is enough if the window is busy rendering a stream.
        let (tx, mut rx) = mpsc::channel::<()>(1);
        let handle = self.runtime.spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(1));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            interval.tick().await;
            loop {
                interval.tick().await;
                if tx.send(()).await.is_err() {
                    break;
                }
            }
        });
        self.elapsed_tick_task = Some(AbortOnDrop(handle.abort_handle()));
        let generation = self.generation;
        cx.spawn_in(window, async move |owner, cx| {
            while rx.recv().await.is_some() {
                let keep = owner
                    .update_in(cx, |app, _, cx| {
                        if app.generation != generation {
                            return false;
                        }
                        if app.active_sessions.is_empty() {
                            app.elapsed_tick_task = None;
                            return false;
                        }
                        // The elapsed label lives in the header. Leave the virtual
                        // message list alone, especially when a background tab runs.
                        if app.page == Page::Threads && app.selected_session_id
                            .as_ref().is_some_and(|id| app.active_sessions.contains(id))
                        {
                            app.thread_view.update(cx, |_, cx| cx.notify());
                        }
                        true
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }

    fn start_sse_loop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        enum SseLifecycle {
            Connected,
            Event(String),
            Disconnected,
        }

        let client = self.client.clone();
        let generation = self.generation;
        let (tx, mut rx) = mpsc::unbounded_channel::<SseLifecycle>();
        // Keep a full-window control in the Windows test binary for paired runs.
        #[cfg(all(test, target_os = "windows"))]
        let whole_window = multi_session_bench::whole_window();

        let stream_handle = self.runtime.spawn(async move {
            loop {
                let (raw_tx, mut raw_rx) =
                    mpsc::unbounded_channel::<redcode_client::SseEvent>();
                let tx_fwd = tx.clone();
                let forwarder = tokio::spawn(async move {
                    let mut announced_connected = false;
                    while let Some(ev) = raw_rx.recv().await {
                        if !announced_connected {
                            announced_connected = true;
                            if tx_fwd.send(SseLifecycle::Connected).is_err() {
                                return;
                            }
                        }
                        if tx_fwd.send(SseLifecycle::Event(ev.data)).is_err() {
                            return;
                        }
                    }
                });
                let _fwd_abort = AbortOnDrop(forwarder.abort_handle());
                let _ = client.stream_events(raw_tx).await;
                let _ = forwarder.await;
                if tx.send(SseLifecycle::Disconnected).is_err() {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            }
        });
        let abort = AbortOnDrop(stream_handle.abort_handle());

        self.sse_task = Some(cx.spawn_in(window, async move |owner, cx| {
            let _abort_on_drop = abort;
            let mut had_disconnect = false;
            while let Some(msg) = rx.recv().await {
                let alive = owner.update_in(cx, |app, window, cx| {
                    if app.generation != generation {
                        return false;
                    }
                    match msg {
                        SseLifecycle::Connected => {
                            let reconnected = had_disconnect;
                            had_disconnect = false;
                            app.sse_connected = true;
                            if reconnected {
                                app.refresh_all(window, cx);
                            }
                            cx.notify();
                        }
                        SseLifecycle::Disconnected => {
                            had_disconnect = true;
                            if app.sse_connected {
                                app.sse_connected = false;
                                cx.notify();
                            }
                        }
                        SseLifecycle::Event(data) => {
                            if !app.sse_connected {
                                app.sse_connected = true;
                                cx.notify();
                            }
                            app.record_sse_debug(&data);
                            let before = app.notifications_enabled.then(|| {
                                (app.active_sessions.clone(), app.attention_sessions.clone())
                            });
                            let selected_id = app.selected_session_id.clone();
                            let fx = apply_sse_event(
                                &data,
                                selected_id.as_deref(),
                                app.auto_approve,
                                &mut app.sessions,
                                &mut app.active_session.messages,
                                &mut app.active_sessions,
                                &mut app.attention_sessions,
                            );
                            if let Some(id) = fx.unavailable_session.as_deref() {
                                app.session_removed(id, cx);
                            }
                            if let Some((was_active, was_attention)) = before {
                                let newly_idles: Vec<String> = was_active
                                    .difference(&app.active_sessions)
                                    .cloned()
                                    .collect();
                                for newly_idle in newly_idles {
                                    if app.notify_agent {
                                        let label = app
                                            .sessions
                                            .iter()
                                            .find(|s| s.id == newly_idle)
                                            .map(session_display_title)
                                            .unwrap_or(newly_idle);
                                        app.push_toast(
                                            "Session completed",
                                            label,
                                            reddb_design_system_gpui::base::Tone::Success,
                                            true,
                                            cx,
                                        );
                                    }
                                }
                                let newly_atts: Vec<String> = app
                                    .attention_sessions
                                    .difference(&was_attention)
                                    .cloned()
                                    .collect();
                                for newly_att in newly_atts {
                                    if app.notify_permissions {
                                        let label = app
                                            .sessions
                                            .iter()
                                            .find(|s| s.id == newly_att)
                                            .map(session_display_title)
                                            .unwrap_or(newly_att);
                                        app.push_toast(
                                            "Attention required",
                                            format!("{label} needs your input or approval"),
                                            reddb_design_system_gpui::base::Tone::Warning,
                                            true,
                                            cx,
                                        );
                                    }
                                }
                            }
                            app.sync_elapsed_tick(window, cx);
                            if fx.scroll_to_bottom && !app.is_timeline_scrolled_up(cx) {
                                app.scroll_timeline_to_end(cx);
                            }
                            if let Some((sid, rid)) = fx.auto_approve_permission {
                                app.auto_approve_permission(sid, rid, window, cx);
                            }
                            if let Some(goal) = fx.goal_update {
                                app.goal_epoch += 1;
                                app.active_session.goal = goal;
                            }
                            if fx.reload_sessions {
                                app.refresh_sessions_list(window, cx);
                            }
                            if let Some(sid) = selected_id {
                                if fx.reload_messages {
                                    app.reload_session_messages(sid.clone(), window, cx);
                                }
                                if fx.reload_diffs {
                                    app.reload_session_diffs(sid.clone(), window, cx);
                                }
                                if fx.reload_todos {
                                    app.reload_session_todos(sid.clone(), window, cx);
                                }
                                if fx.reload_forms {
                                    app.reload_session_forms(sid.clone(), window, cx);
                                }
                                if fx.reload_permissions {
                                    app.reload_session_permissions(sid.clone(), window, cx);
                                }
                                if fx.reload_inbox {
                                    app.reload_session_inbox(sid, window, cx);
                                }
                            }
                            if fx.reload_global_attention {
                                app.reload_global_attention(window, cx);
                            }
                            if fx.reload_workers || fx.reload_harnesses {
                                app.refresh_fleet(window, cx);
                            }
                            if fx.background_title {
                                // Keep the latest text immediately, but paint a burst only once
                                // per interval. Continuous traffic cannot postpone the timer.
                                if !app.title_refresh_pending {
                                    app.title_refresh_pending = true;
                                    cx.spawn_in(window, async move |owner, cx| {
                                        cx.background_executor().timer(Duration::from_millis(120)).await;
                                        let _ = owner.update_in(cx, |app, _, cx| {
                                            app.title_refresh_pending = false;
                                            cx.notify();
                                        });
                                    }).detach();
                                }
                            } else if fx.changed {
                                if live_perf::is_enabled() {
                                    live_perf::emit(format!(
                                        "APP_SSE_NOTIFY changed=true msgs={} diffs={} sess={}",
                                        fx.reload_messages, fx.reload_diffs, fx.reload_sessions
                                    ));
                                }
                                // Root observers include the tab bar, sidebar and composer.
                                // Debug reads the event log and Context can read live messages.
                                let live_panel = app.debug_bar_open
                                    || (app.inspector_open
                                        && matches!(app.inspector_tab, InspectorTab::Debug | InspectorTab::Context));
                                #[cfg(all(test, target_os = "windows"))]
                                let live_panel = live_panel || whole_window;
                                if fx.transcript_only && !live_panel {
                                    app.notify_thread(cx);
                                } else {
                                    cx.notify();
                                }
                            }
                        }
                    }
                    true
                });
                if !matches!(alive, Ok(true)) {
                    break;
                }
            }
        }));
    }

    fn refresh_sessions_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let generation = self.generation;
        self.tab_memory.list_epoch += 1;
        let list_epoch = self.tab_memory.list_epoch;
        let task = self.runtime.spawn(async move {
            let sessions = client.list_sessions().await.ok();
            let active = client.list_active_sessions().await.ok();
            (sessions, active)
        });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok((sessions, active)) = task.await {
                let _ = owner.update_in(cx, |app, window, cx| {
                    if app.generation != generation || app.tab_memory.list_epoch != list_epoch {
                        return;
                    }
                    if let Some(list) = sessions {
                        app.sessions = list;
                    }
                    if let Some(act) = active {
                        app.active_sessions = act.into_keys().collect();
                        app.sync_elapsed_tick(window, cx);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn reload_session_messages(
        &mut self,
        session_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let generation = self.generation;
        let load_epoch = self.tab_memory.load_epoch;
        let sid = session_id.clone();
        let detail = self.timeline_detail.clone();
        let show_system_notices = self.show_system_notices;
        let is_running =
            self.active_sessions.contains(&session_id) || self.active_session.sending;
        let queued_compaction_ids: Vec<String> = self
            .active_session
            .inbox
            .iter()
            .filter(|item| {
                item.kind
                    .as_deref()
                    .is_some_and(|k| k.eq_ignore_ascii_case("compaction"))
            })
            .map(|item| item.id.clone())
            .collect();
        let limit = self.tab_memory.history.refresh_limit(&detail, self.active_session.messages.len());
        let task = self.runtime.spawn(async move {
            let (mut messages, older) = client
                .message_page(&sid, limit, None)
                .await
                .map_err(|e| e.to_string())?;
            let sid_for_proj = sid.clone();
            let (messages, timeline_cache) = tokio::task::spawn_blocking(move || {
                compact_session_messages(&mut messages);
                let now_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                let key = TimelineCacheKey {
                    session_id: sid_for_proj,
                    messages_len: messages.len(),
                    messages_fingerprint: fingerprint_messages(&messages),
                    compaction_count: queued_compaction_ids.len(),
                    timeline_detail: detail.clone(),
                    show_system_notices,
                    is_running,
                    now_bucket_sec: if is_running { now_ms / 1000 } else { 0 },
                };
                let projected = project_canonical_timeline(
                    &messages,
                    &detail,
                    show_system_notices,
                    is_running,
                    &queued_compaction_ids,
                    now_ms,
                );
                for entry in projected.entries.iter().rev().take(30) {
                    match entry {
                        crate::timeline_projection::CanonicalTimelineEntry::AssistantReply {
                            text,
                            ..
                        }
                        | crate::timeline_projection::CanonicalTimelineEntry::User {
                            text,
                            ..
                        } => {
                            crate::markdown::prewarm_markdown_cache(text);
                        }
                        _ => {}
                    }
                }
                (
                    messages,
                    TimelineProjectionCache {
                        key,
                        projected: Arc::new(projected),
                    },
                )
            })
            .await
            .map_err(|e| e.to_string())?;
            Ok::<_, String>((messages, timeline_cache, older))
        });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok((messages, timeline_cache, older))) = task.await {
                let _ = owner.update_in(cx, |app, _window, cx| {
                    if app.generation == generation && app.tab_memory.load_epoch == load_epoch
                        && app.selected_session_id.as_deref() == Some(session_id.as_str())
                    {
                        app.tab_memory.history.refresh_complete(older);
                        app.active_session.messages = messages;
                        *app.timeline_cache.borrow_mut() = Some(timeline_cache);
                        if !app.is_timeline_scrolled_up(cx) {
                            app.scroll_timeline_to_end(cx);
                        }
                        app.notify_thread(cx);
                    }
                });
            }
        })
        .detach();
    }

    fn reload_session_diffs(
        &mut self,
        session_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let task = self.runtime.spawn(async move {
            let diffs = client
                .list_session_diffs(&sid)
                .await
                .map_err(|e| e.to_string())?;
            let diffs_for_parse = diffs.clone();
            let (diff_fp, parsed_diffs, had_secret) = tokio::task::spawn_blocking(move || {
                let diff_fp = crate::workbench_deep::fingerprint_diffs(&diffs_for_parse);
                let (parsed_diffs, had_secret) = crate::diff::build_diff_files(&diffs_for_parse);
                (diff_fp, parsed_diffs, had_secret)
            })
            .await
            .map_err(|e| e.to_string())?;
            Ok::<_, String>((diffs, diff_fp, parsed_diffs, had_secret))
        });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok((diffs, diff_fp, parsed_diffs, had_secret))) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if app.generation == generation
                        && app.selected_session_id.as_deref() == Some(session_id.as_str())
                    {
                        if app.review_diff_mode != ReviewDiffMode::LastTurn {
                            return;
                        }
                        app.active_session.diffs = diffs;
                        app.review_diff_fingerprint.set(diff_fp);
                        app.review_diff_had_secret.set(had_secret);
                        app.review_diff_state.update(cx, |state, cx| {
                            state.set_files(parsed_diffs, cx);
                        });
                        app.notify_workbench(cx);
                        app.notify_thread(cx);
                    }
                });
            }
        })
        .detach();
    }

    fn reload_session_todos(
        &mut self,
        session_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.list_todos(&sid).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(todos)) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if app.generation == generation
                        && app.selected_session_id.as_deref() == Some(session_id.as_str())
                    {
                        app.active_session.todos = todos;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn reload_session_forms(
        &mut self,
        session_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.list_forms(&sid).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(forms)) = task.await {
                let _ = owner.update_in(cx, |app, window, cx| {
                    if app.generation == generation
                        && app.selected_session_id.as_deref() == Some(session_id.as_str())
                    {
                        app.sync_form_drafts(&forms, window, cx);
                        app.active_session.forms = forms;
                        if app.active_session.forms.is_empty()
                            && app.active_session.permissions.is_empty()
                        {
                            app.attention_sessions.remove(&session_id);
                        }
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn reload_session_permissions(
        &mut self,
        session_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.list_permissions(&sid).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(permissions)) = task.await {
                let _ = owner.update_in(cx, |app, window, cx| {
                    if app.generation == generation
                        && app.selected_session_id.as_deref() == Some(session_id.as_str())
                    {
                        app.active_session.permissions = permissions;
                        if app.auto_approve {
                            app.sweep_pending_permissions(window, cx);
                        }
                        if app.active_session.forms.is_empty()
                            && app.active_session.permissions.is_empty()
                        {
                            app.attention_sessions.remove(&session_id);
                        }
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn refresh_fleet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let generation = self.generation;
        let poll = self.harness_control.poll;
        let task = self.runtime.spawn(async move {
            let workers = client.list_workers().await.ok();
            let harnesses = client.list_harnesses().await.ok();
            (workers, harnesses)
        });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok((workers, harnesses)) = task.await {
                let _ = owner.update_in(cx, |app, window, cx| {
                    if app.generation != generation {
                        return;
                    }
                    if workers.is_some() {
                        app.workers = workers;
                    }
                    if harnesses.is_some() && app.harness_control.poll == poll {
                        app.harness_control.stale = false;
                        app.harnesses = harnesses;
                        app.sync_keep_awake();
                        app.schedule_harness_refresh(window, cx);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

impl Drop for RedcodeDesktop {
    fn drop(&mut self) {
        #[cfg(not(test))]
        if !self.detached && self.quit_daemon_on_exit {
            crate::daemon::stop_local_daemon_detached();
        }
    }
}

fn play_notification_sound() {
    #[cfg(all(target_os = "windows", not(test)))]
    {
        unsafe extern "system" {
            fn MessageBeep(u_type: u32) -> i32;
        }
        unsafe {
            let _ = MessageBeep(0x0000_0040);
        }
    }
}

fn format_connection_error(err: &redcode_client::ClientError, endpoint_url: &str) -> String {
    let input: FailureInput = match err {
        redcode_client::ClientError::Status { status, body } => {
            FailureError::new(body.clone()).with_status(*status).into()
        }
        redcode_client::ClientError::Http(http_err) => {
            FailureError::transport(http_err.to_string()).into()
        }
        redcode_client::ClientError::Decode(decode_err) => {
            FailureError::new(decode_err.to_string()).into()
        }
    };
    let classified = connection_failure(&input);
    match classified.kind {
        ConnectionFailureKind::Credential => {
            "Authentication rejected — check server password in Settings.".to_owned()
        }
        ConnectionFailureKind::Timeout => {
            format!("Timed out while connecting to {endpoint_url}.")
        }
        ConnectionFailureKind::Status => match classified.status {
            Some(code) => format!("Server at {endpoint_url} returned HTTP {code}."),
            None => format!("Server at {endpoint_url} returned an error status."),
        },
        ConnectionFailureKind::Unreachable => {
            format!("Could not reach {endpoint_url}.")
        }
        ConnectionFailureKind::Unknown => {
            if classified.detail.is_empty() {
                format!("Could not reach {endpoint_url}.")
            } else {
                classified.detail
            }
        }
    }
}
