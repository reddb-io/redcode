//! Pure UI state, endpoint discovery, timeline turn projection, and formatting helpers.

use redcode_app::gui_extensions::{
    browser as ext_browser, btw as ext_btw, context as ext_context, creator as ext_creator,
    debug as ext_debug, delivery as ext_delivery, design as ext_design, details as ext_details,
    execution as ext_execution, file as ext_file, import as ext_import,
    microsoft_office as ext_office, review as ext_review, ssh as ext_ssh,
    terminal as ext_terminal, updater as ext_updater,
};
use redcode_app::session::search::looks_like_session_id;
use redcode_app::util::session_title_fallback::display_label as fallback_session_display_label;
use redcode_client::{
    ArtifactInfo, AssistantContent, CreatorComponentInfo, CreatorPluginInfo, DesignInfo, Endpoint,
    FileDiffInfo, ForeignSessionInfo, ForeignSourceInfo, FormInfo, FsEntry, GoalState,
    HarnessDriver, InboxItem, MessageTime, ModelInfo, ModelRef, MonitorInfo, PermissionRequest,
    PtyInfo, RemoteAccessInfo, ServerInfo, SessionInfo, SessionMessage, TodoInfo, TokenUsage,
    VcsInfo, WorkerInvitation, WorkerSnapshot, discover_local_service,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Page {
    Home,
    NewSession,
    #[default]
    Threads,
    Workers,
    Harnesses,
    Connection,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SidebarMode {
    Attention,
    #[default]
    ByProject,
}

/// All 18 built-in RedCode right-hand GUI extensions (`packages/gui-extensions/src/renderer.ts`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum InspectorTab {
    #[default]
    Review,
    Terminal,
    File,
    Context,
    Details,
    Execution,
    Delivery,
    Btw,
    Debug,
    Creator,
    Design,
    Browser,
    Pairing,
    Import,
    Ssh,
    Wsl,
    Updater,
    Office,
}

impl InspectorTab {
    pub const ALL: [Self; 18] = [
        Self::Review,
        Self::Terminal,
        Self::File,
        Self::Context,
        Self::Details,
        Self::Execution,
        Self::Delivery,
        Self::Btw,
        Self::Debug,
        Self::Creator,
        Self::Design,
        Self::Browser,
        Self::Pairing,
        Self::Import,
        Self::Ssh,
        Self::Wsl,
        Self::Updater,
        Self::Office,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Review => ext_review::EXTENSION_ID,
            Self::Terminal => ext_terminal::EXTENSION_ID,
            Self::File => ext_file::EXTENSION_ID,
            Self::Context => ext_context::EXTENSION_ID,
            Self::Details => ext_details::EXTENSION_ID,
            Self::Execution => ext_execution::EXTENSION_ID,
            Self::Delivery => ext_delivery::EXTENSION_ID,
            Self::Btw => ext_btw::EXTENSION_ID,
            Self::Debug => ext_debug::EXTENSION_ID,
            Self::Creator => ext_creator::EXTENSION_ID,
            Self::Design => ext_design::EXTENSION_ID,
            Self::Browser => ext_browser::EXTENSION_ID,
            Self::Pairing => "pairing",
            Self::Import => ext_import::EXTENSION_ID,
            Self::Ssh => ext_ssh::EXTENSION_ID,
            Self::Wsl => "wsl",
            Self::Updater => ext_updater::EXTENSION_ID,
            Self::Office => ext_office::EXTENSION_ID,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Review => "Review",
            Self::Terminal => "Terminal",
            Self::File => "Files",
            Self::Context => "Context",
            Self::Details => "Details",
            Self::Execution => "Execution",
            Self::Delivery => "Delivery",
            Self::Btw => "BTW",
            Self::Debug => "Debug",
            Self::Creator => "Creator",
            Self::Design => "Design",
            Self::Browser => "Browser",
            Self::Pairing => "Pairing",
            Self::Import => "Import",
            Self::Ssh => "SSH",
            Self::Wsl => "WSL",
            Self::Updater => "Updater",
            Self::Office => "Office",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Review => "Diff by file, line comments to composer, revert",
            Self::Terminal => "Interactive WebSocket PTY & shell tabs",
            Self::File => "Project file tree & viewer (/api/fs)",
            Self::Context => "Token window breakdown & compaction",
            Self::Details => "Session metadata, artifacts & export",
            Self::Execution => "Execution graph, subagents & monitors",
            Self::Delivery => "Git branch status, PR & worktree delivery",
            Self::Btw => "Parallel side-question scratchpad (/btw)",
            Self::Debug => "Live SSE event stream & JSON inspector",
            Self::Creator => "Visual components & project plugins",
            Self::Design => "Design sessions, revisions & browser preview",
            Self::Browser => "Browser automation & inspection status",
            Self::Pairing => "Remote access & pairing codes",
            Self::Import => "Import Claude Code / Codex / Cursor sessions",
            Self::Ssh => "Remote SSH tunnels & hosts",
            Self::Wsl => "Windows WSL distros & path bridge",
            Self::Updater => "Desktop update status & release channel",
            Self::Office => "Office document preview & OS launcher",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            ext_review::EXTENSION_ID | "changes" => Some(Self::Review),
            ext_terminal::EXTENSION_ID => Some(Self::Terminal),
            ext_file::EXTENSION_ID | "files" => Some(Self::File),
            ext_context::EXTENSION_ID | "usage" => Some(Self::Context),
            ext_details::EXTENSION_ID | "summary" => Some(Self::Details),
            ext_execution::EXTENSION_ID => Some(Self::Execution),
            ext_delivery::EXTENSION_ID => Some(Self::Delivery),
            ext_btw::EXTENSION_ID => Some(Self::Btw),
            ext_debug::EXTENSION_ID => Some(Self::Debug),
            ext_creator::EXTENSION_ID => Some(Self::Creator),
            ext_design::EXTENSION_ID => Some(Self::Design),
            ext_browser::EXTENSION_ID => Some(Self::Browser),
            "pairing" => Some(Self::Pairing),
            ext_import::EXTENSION_ID => Some(Self::Import),
            ext_ssh::EXTENSION_ID => Some(Self::Ssh),
            "wsl" => Some(Self::Wsl),
            ext_updater::EXTENSION_ID => Some(Self::Updater),
            ext_office::EXTENSION_ID | "office" => Some(Self::Office),
            _ => None,
        }
    }
}

/// All 12 Central `Agents` views (`packages/app/src/shell/navigation/agents-menu-model.ts`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AgentsView {
    #[default]
    Sessions,
    Tasks,
    Automations,
    Inbox,
    Harness,
    Usage,
    ProjectEnvironments,
    Environments,
    Worktrees,
    Servers,
    Hosts,
    Memory,
}

impl AgentsView {
    #[cfg(test)]
    pub const ALL: [Self; 12] = [
        Self::Sessions,
        Self::Tasks,
        Self::Automations,
        Self::Inbox,
        Self::Harness,
        Self::Usage,
        Self::ProjectEnvironments,
        Self::Environments,
        Self::Worktrees,
        Self::Servers,
        Self::Hosts,
        Self::Memory,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Sessions => "sessions",
            Self::Tasks => "tasks",
            Self::Automations => "automations",
            Self::Inbox => "inbox",
            Self::Harness => "harness",
            Self::Usage => "usage",
            Self::ProjectEnvironments => "project-environments",
            Self::Environments => "environments",
            Self::Worktrees => "worktrees",
            Self::Servers => "servers",
            Self::Hosts => "hosts",
            Self::Memory => "memory",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Sessions => "Sessions Fleet",
            Self::Tasks => "Tasks & Integration",
            Self::Automations => "Automations",
            Self::Inbox => "Unified Inbox",
            Self::Harness => "Harnesses (ACP)",
            Self::Usage => "Usage & Cost",
            Self::ProjectEnvironments => "Project Envs",
            Self::Environments => "Worker Envs",
            Self::Worktrees => "Git Worktrees",
            Self::Servers => "Workers & Batches",
            Self::Hosts => "Host Resources",
            Self::Memory => "Memory Captures",
        }
    }
}

/// All 16 Settings pages (`packages/app/src/settings/pages.ts`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SettingsSection {
    #[default]
    General,
    Appearance,
    Voice,
    Notifications,
    Shortcuts,
    Projects,
    Workspaces,
    Providers,
    Models,
    Reporting,
    AgentTools,
    Extensions,
    Servers,
    Experimental,
    GuiExtensions,
    About,
}

impl SettingsSection {
    pub const ALL: [Self; 16] = [
        Self::General,
        Self::Appearance,
        Self::Voice,
        Self::Notifications,
        Self::Shortcuts,
        Self::Projects,
        Self::Workspaces,
        Self::Providers,
        Self::Models,
        Self::Reporting,
        Self::AgentTools,
        Self::Extensions,
        Self::Servers,
        Self::Experimental,
        Self::GuiExtensions,
        Self::About,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Appearance => "appearance",
            Self::Voice => "voice",
            Self::Notifications => "notifications",
            Self::Shortcuts => "shortcuts",
            Self::Projects => "projects",
            Self::Workspaces => "workspaces",
            Self::Providers => "providers",
            Self::Models => "models",
            Self::Reporting => "reporting",
            Self::AgentTools => "agent-tools",
            Self::Extensions => "extensions",
            Self::Servers => "servers",
            Self::Experimental => "experimental",
            Self::GuiExtensions => "gui-extensions",
            Self::About => "about",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Voice => "Voice",
            Self::Notifications => "Notifications",
            Self::Shortcuts => "Shortcuts",
            Self::Projects => "Projects & LSP",
            Self::Workspaces => "Workspaces",
            Self::Providers => "Providers",
            Self::Models => "Models",
            Self::Reporting => "Usage Reporting",
            Self::AgentTools => "Agent Tools & Rules",
            Self::Extensions => "MCP & Extensions",
            Self::Servers => "Servers & Pairing",
            Self::Experimental => "Experimental",
            Self::GuiExtensions => "GUI Extensions",
            Self::About => "About",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ReviewComment {
    pub id: String,
    pub file: String,
    pub line: Option<u32>,
    pub line_end: Option<u32>,
    pub is_original: bool,
    pub body: String,
}

#[derive(Clone, Debug)]
pub struct SseDebugEntry {
    pub seq: u64,
    pub event_type: String,
    pub preview: String,
    pub raw_json: String,
}

#[derive(Clone, Debug)]
pub struct BtwMessage {
    pub prompt: String,
    pub reply: String,
}

#[derive(Clone, Debug)]
pub struct PtyTabState {
    pub info: PtyInfo,
    pub output: String,
    pub connected: bool,
    pub stdin_tx: Option<mpsc::UnboundedSender<String>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContextBreakdown {
    pub user_chars: usize,
    pub assistant_chars: usize,
    pub tool_chars: usize,
    pub system_chars: usize,
    pub total_messages: usize,
}

pub fn compute_context_breakdown(messages: &[SessionMessage]) -> ContextBreakdown {
    let mut b = ContextBreakdown {
        total_messages: messages.len(),
        ..Default::default()
    };
    for msg in messages {
        match msg {
            SessionMessage::User { text, .. } => b.user_chars += text.len(),
            SessionMessage::Assistant { content, .. } => {
                for part in content {
                    match part {
                        AssistantContent::Text { text } | AssistantContent::Reasoning { text } => {
                            b.assistant_chars += text.len();
                        }
                        AssistantContent::Tool { state, name, .. } => {
                            b.tool_chars += name.len() + state.to_string().len();
                        }
                        AssistantContent::Other => {}
                    }
                }
            }
            SessionMessage::Shell { command, .. } => b.tool_chars += command.len(),
            SessionMessage::System { text, .. }
            | SessionMessage::Synthetic { text, .. }
            | SessionMessage::Skill { text, .. } => {
                b.system_chars += text.len();
            }
            SessionMessage::Compaction { summary, .. } => {
                if let Some(s) = summary {
                    b.system_chars += s.len();
                }
            }
            SessionMessage::AgentSwitched { .. }
            | SessionMessage::ModelSwitched { .. }
            | SessionMessage::LocationSwitched { .. }
            | SessionMessage::Idle { .. }
            | SessionMessage::Other => {}
        }
    }
    b
}

#[derive(Clone, Debug)]
pub struct TerminalEntry {
    pub id: String,
    pub command: String,
    pub status: String,
    pub exit_code: Option<i32>,
    pub output: String,
    pub cursor: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum ConnectionState {
    #[default]
    Connecting,
    Connected(ServerInfo),
    Disconnected(String),
}

#[derive(Clone, Debug, Default)]
pub struct ActiveSessionData {
    pub messages: Vec<SessionMessage>,
    pub context_messages: Vec<SessionMessage>,
    pub forms: Vec<FormInfo>,
    pub permissions: Vec<PermissionRequest>,
    pub diffs: Vec<FileDiffInfo>,
    pub selected_diff_file: Option<String>,
    pub review_comments: Vec<ReviewComment>,
    pub todos: Vec<TodoInfo>,
    pub inbox: Vec<InboxItem>,
    pub goal: Option<GoalState>,
    pub artifacts: Vec<ArtifactInfo>,
    pub monitors: Vec<MonitorInfo>,
    pub execution_graph: Option<Value>,
    pub vcs: Option<VcsInfo>,
    pub creator_components: Vec<CreatorComponentInfo>,
    pub creator_plugins: Vec<CreatorPluginInfo>,
    pub designs: Vec<DesignInfo>,
    pub foreign_sources: Vec<ForeignSourceInfo>,
    pub foreign_sessions: Vec<ForeignSessionInfo>,
    pub remote_access: Option<RemoteAccessInfo>,
    pub latest_pairing_code: Option<String>,
    pub fs_path: String,
    pub fs_entries: Vec<FsEntry>,
    pub fs_selected_file: Option<String>,
    pub fs_file_content: Option<String>,
    pub btw_history: Vec<BtwMessage>,
    pub btw_loading: bool,
    pub ptys: Vec<PtyTabState>,
    pub active_pty_id: Option<String>,
    pub terminals: Vec<TerminalEntry>,
    pub loading: bool,
    pub sending: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TodoSummary {
    pub total: usize,
    pub in_progress: usize,
    pub waiting: usize,
    pub blocked: usize,
    pub completed: usize,
    pub cancelled: usize,
}

/// Side effects requested by the pure incremental SSE reducer so the UI never refetches
/// the whole conversation on every streamed token delta.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SseEffects {
    pub unavailable_session: Option<String>,
    /// A streamed delta only changes the selected thread's message content.
    pub transcript_only: bool,
    /// Background titles can share a redraw. Interactive state stays immediate.
    pub background_title: bool,
    /// Outer None means no update. A null goal explicitly clears the current goal.
    pub goal_update: Option<Option<GoalState>>,
    pub reload_sessions: bool,
    pub reload_messages: bool,
    pub reload_diffs: bool,
    pub reload_todos: bool,
    pub reload_forms: bool,
    pub reload_permissions: bool,
    pub reload_inbox: bool,
    pub reload_global_attention: bool,
    pub reload_workers: bool,
    pub reload_harnesses: bool,
    pub auto_approve_permission: Option<(String, String)>,
    pub scroll_to_bottom: bool,
    pub changed: bool,
}

#[derive(Clone, Debug)]
pub struct ProjectGroup {
    pub directory: String,
    pub label: String,
    pub monogram: String,
    pub sessions: Vec<SessionInfo>,
}

/// Condensed tool call record grouped inside a turn work-summary row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolStep {
    pub id: String,
    pub name: String,
    pub status: String,
    pub detail: Option<String>,
    pub full_input: Option<String>,
    pub full_output: Option<String>,
}

/// Returns true when a permission payload carries `metadata.protected`, meaning it MUST NEVER
/// be auto-approved (1:1 with `packages/app/src/session/requests/auto-approve.ts`).
pub fn is_protected_permission_json(data: &Value) -> bool {
    data.get("metadata")
        .and_then(|m| m.get("protected"))
        .is_some_and(|v| !v.is_null() && v != &Value::Bool(false))
}

pub fn is_protected_permission(req: &PermissionRequest) -> bool {
    req.metadata
        .get("protected")
        .is_some_and(|v| !v.is_null() && v != &Value::Bool(false))
}

/// Resolves the initial Redcode daemon endpoint from CLI `--url`, env vars, local `service.json`,
/// or the default managed daemon URL (`http://127.0.0.1:35555`).
pub fn resolve_initial_endpoint(cli_url: Option<String>) -> Endpoint {
    if let Some(url) = cli_url.filter(|v| !v.trim().is_empty()) {
        let password = std::env::var("REDCODE_PASSWORD").ok().filter(|v| !v.is_empty());
        return Endpoint::new(url, password);
    }

    if let Ok(url) = std::env::var("REDCODE_URL")
        && !url.trim().is_empty()
    {
        let password = std::env::var("REDCODE_PASSWORD").ok().filter(|v| !v.is_empty());
        return Endpoint::new(url, password);
    }

    if let Some((_path, reg)) = discover_local_service() {
        return Endpoint::from_registration(&reg);
    }

    Endpoint::new("http://127.0.0.1:35555", None)
}

/// BFS collecting `root_id` and all descendant child/grandchild subagent session IDs
/// (cycle-guarded, 1:1 with `packages/app/src/session/requests/session-request-tree.ts`).
pub fn session_tree_ids(sessions: &[SessionInfo], root_id: &str) -> Vec<String> {
    let mut visited = BTreeSet::new();
    let mut order = Vec::new();
    let mut queue = std::collections::VecDeque::new();
    visited.insert(root_id.to_owned());
    queue.push_back(root_id.to_owned());
    while let Some(cur) = queue.pop_front() {
        order.push(cur.clone());
        for s in sessions {
            if s.parent_id.as_deref() == Some(cur.as_str()) && visited.insert(s.id.clone()) {
                queue.push_back(s.id.clone());
            }
        }
    }
    order
}

/// Walks `parent_id` pointers to build the root-to-parent breadcrumb trail for child sessions.
pub fn session_ancestors<'a>(
    sessions: &'a [SessionInfo],
    session: &SessionInfo,
) -> Vec<&'a SessionInfo> {
    let mut chain = Vec::new();
    let mut seen = BTreeSet::new();
    seen.insert(session.id.clone());
    let mut next_parent = session.parent_id.as_deref();
    while let Some(pid) = next_parent {
        if !seen.insert(pid.to_owned()) {
            break;
        }
        if let Some(parent) = sessions.iter().find(|s| s.id == pid) {
            chain.push(parent);
            next_parent = parent.parent_id.as_deref();
        } else {
            break;
        }
    }
    chain.reverse();
    chain
}

pub fn session_display_title(session: &SessionInfo) -> String {
    let trimmed = session
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty());
    let label = fallback_session_display_label(trimmed, session.parent_id.as_deref());
    if !label.trim().is_empty() {
        return label;
    }
    let short = session.id.chars().take(10).collect::<String>();
    format!("New session · {short}")
}

pub fn directory_basename(path: &str) -> String {
    let trimmed = path.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return path.to_owned();
    }
    trimmed
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(trimmed)
        .to_owned()
}

pub fn monogram(label: &str) -> String {
    label
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "R".into())
}

pub fn truncate_chars(text: &str, max: usize) -> String {
    let single_line = text.lines().next().unwrap_or(text).trim();
    if single_line.chars().count() <= max {
        return single_line.to_owned();
    }
    let mut out: String = single_line.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

pub fn format_relative_age(epoch_ms: Option<u64>) -> String {
    let Some(ms) = epoch_ms else {
        return String::new();
    };
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(ms);
    let secs = now_ms.saturating_sub(ms) / 1000;
    if secs < 60 {
        "now".into()
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else if secs < 86_400 {
        format!("{}h", secs / 3600)
    } else if secs < 86_400 * 7 {
        format!("{}d", secs / 86_400)
    } else {
        format!("{}w", secs / (86_400 * 7))
    }
}

pub fn summarize_todos(todos: &[TodoInfo]) -> TodoSummary {
    let mut out = TodoSummary {
        total: todos.len(),
        ..TodoSummary::default()
    };
    for todo in todos {
        match todo.status.as_str() {
            "in_progress" => out.in_progress += 1,
            "pending" => out.waiting += 1,
            "blocked" => out.blocked += 1,
            "completed" => out.completed += 1,
            "cancelled" => out.cancelled += 1,
            _ => out.waiting += 1,
        }
    }
    out
}

/// Computes the percentage of the active model's context window currently occupied by the session.
pub fn compute_context_percent(session: &SessionInfo, models: &[ModelInfo]) -> Option<u32> {
    let tokens = session.tokens.as_ref()?;
    let used = tokens.total();
    if used <= 0.0 {
        return None;
    }
    let context_limit = session
        .model
        .as_ref()
        .and_then(|mref| {
            let mid = mref.model_id.as_deref()?;
            let pid = mref.provider_id.as_deref();
            models.iter().find(|m| {
                (m.id == mid || m.model_id.as_deref() == Some(mid))
                    && (pid.is_none() || pid == Some(m.provider_id.as_str()))
            })
        })
        .map(|m| m.limit.context)
        .filter(|&limit| limit > 0)
        .unwrap_or(200_000);
    let pct = ((used / context_limit as f64) * 100.0).round();
    Some(pct.clamp(0.0, 100.0) as u32)
}

/// Resolve saved tab order without cloning IDs or indexing the entire history.
pub fn visible_session_tabs<'a>(
    tabs: &[String],
    sessions: &'a [SessionInfo],
) -> Vec<&'a SessionInfo> {
    if tabs.len() <= 4 {
        return tabs
            .iter()
            .filter_map(|id| sessions.iter().find(|session| session.id == *id))
            .collect();
    }
    let mut slots: HashMap<&str, Option<&SessionInfo>> =
        tabs.iter().map(|id| (id.as_str(), None)).collect();
    let mut missing = slots.len();
    for session in sessions {
        if let Some(slot) = slots.get_mut(session.id.as_str())
            && slot.is_none()
        {
            *slot = Some(session);
            missing -= 1;
            if missing == 0 {
                break;
            }
        }
    }
    tabs.iter().filter_map(|id| slots[id.as_str()]).collect()
}

fn normalize_search(value: &str) -> String {
    value.to_lowercase().replace(['‘', '’'], "'").replace('\\', "/")
}

pub fn session_search_words(query: &str) -> Vec<String> {
    normalize_search(query).split_whitespace().map(str::to_owned).collect()
}

pub fn matches_session_search(session: &SessionInfo, words: &[String], project: &str) -> bool {
    if words.is_empty() {
        return true;
    }
    if words.len() == 1 && looks_like_session_id(&words[0]) {
        return session.id.eq_ignore_ascii_case(&words[0]);
    }
    let title = session_display_title(session);
    let text = normalize_search(&[
        title.as_str(), project, &session.location.directory, session.agent.as_deref().unwrap_or(""),
        session.thread_group().unwrap_or(""), &session.id,
    ].join("\n"));
    words.iter().all(|term| text.contains(term))
}

pub fn group_sessions_by_project(sessions: &[SessionInfo], filter: &str) -> Vec<ProjectGroup> {
    let words = session_search_words(filter);
    let mut map: BTreeMap<String, Vec<SessionInfo>> = BTreeMap::new();
    for session in sessions {
        if !words.is_empty() && !matches_session_search(
            session, &words, &crate::engine::normalize_workspace_key(&session.location.directory),
        ) {
            continue;
        }
        let key = session.thread_group().map(|name| format!("\0group:{name}"))
            .unwrap_or_else(|| crate::engine::normalize_workspace_key(&session.location.directory));
        map.entry(key).or_default().push(session.clone());
    }
    let mut groups: Vec<ProjectGroup> = map
        .into_iter()
        .map(|(directory, sessions)| {
            let label = directory.strip_prefix("\0group:").map(str::to_owned)
                .unwrap_or_else(|| directory_basename(&directory));
            let mono = monogram(&label);
            ProjectGroup {
                directory,
                label,
                monogram: mono,
                sessions,
            }
        })
        .collect();
    groups.sort_by(|a, b| {
        b.sessions
            .len()
            .cmp(&a.sessions.len())
            .then_with(|| a.label.cmp(&b.label))
    });
    groups
}

pub fn harness_driver_label(driver: HarnessDriver) -> &'static str {
    match driver {
        HarnessDriver::Claude => "CLAUDE",
        HarnessDriver::Codex => "CODEX",
        HarnessDriver::Acp => "ACP",
        HarnessDriver::Antigravity => "ANTIGRAVITY",
    }
}

pub fn online_worker_count(snapshot: &WorkerSnapshot) -> usize {
    snapshot
        .workers
        .iter()
        .filter(|w| w.connection == "online")
        .count()
}

pub fn tunnel_worker_count(snapshot: &WorkerSnapshot) -> usize {
    snapshot
        .workers
        .iter()
        .filter(|w| w.worker.is_tunnel())
        .count()
}

/// Formats the ready-to-run standalone reverse-tunnel command for Kubernetes / Raspberry Pi / NAT hosts.
pub fn build_tunnel_connect_command(server_url: &str, invite: &WorkerInvitation) -> String {
    let mut cmd = format!(
        "redcode workers connect --standalone --url {} --id {} --code {}",
        server_url.trim_end_matches('/'),
        invite.id,
        invite.code
    );
    for tag in &invite.tags {
        if !tag.trim().is_empty() {
            cmd.push_str(" --tag ");
            cmd.push_str(tag.trim());
        }
    }
    cmd
}

/// Applies a raw `/api/event` SSE JSON frame incrementally to in-memory session & timeline state
/// so streamed tokens and tool updates render smoothly at 120fps without refetching messages.
#[allow(clippy::too_many_arguments)]
pub fn apply_sse_event(
    raw_data: &str,
    selected_session_id: Option<&str>,
    auto_approve: bool,
    sessions: &mut Vec<SessionInfo>,
    active_messages: &mut Vec<SessionMessage>,
    active_sessions: &mut BTreeSet<String>,
    attention_sessions: &mut BTreeSet<String>,
) -> SseEffects {
    let mut fx = SseEffects::default();
    let Ok(payload) = serde_json::from_str::<Value>(raw_data) else {
        return fx;
    };
    let Some(event_type) = payload.get("type").and_then(Value::as_str) else {
        return fx;
    };
    let data = payload.get("data").unwrap_or(&Value::Null);
    let event_sid = data.get("sessionID").and_then(Value::as_str);
    let is_selected = event_sid.is_some() && event_sid == selected_session_id;

    match event_type {
        "session.execution.started" => {
            if let Some(sid) = event_sid {
                active_sessions.insert(sid.to_owned());
                fx.changed = true;
            }
        }
        "session.execution.succeeded"
        | "session.execution.failed"
        | "session.execution.interrupted"
        | "session.settled" => {
            if let Some(sid) = event_sid {
                active_sessions.remove(sid);
                fx.changed = true;
            }
            if is_selected {
                fx.reload_diffs = true;
                fx.reload_todos = true;
            }
        }
        "session.step.started" => {
            if let Some(sid) = event_sid {
                active_sessions.insert(sid.to_owned());
                fx.changed = true;
            }
            if is_selected
                && let Some(mid) = data.get("assistantMessageID").and_then(Value::as_str)
            {
                let agent = data.get("agent").and_then(Value::as_str).map(str::to_owned);
                let model = data
                    .get("model")
                    .and_then(|v| serde_json::from_value::<ModelRef>(v.clone()).ok());
                let started = data.get("started").and_then(Value::as_u64);
                ensure_assistant_message(active_messages, mid, agent, model, started);
                fx.scroll_to_bottom = true;
                fx.changed = true;
            }
        }
        "session.text.started" => {
            if is_selected
                && let Some(mid) = data.get("assistantMessageID").and_then(Value::as_str)
            {
                let content = ensure_assistant_message(active_messages, mid, None, None, None);
                if !matches!(content.last(), Some(AssistantContent::Text { .. })) {
                    content.push(AssistantContent::Text {
                        text: String::new(),
                    });
                    fx.changed = true;
                }
            }
        }
        "session.text.delta" => {
            if is_selected
                && let (Some(mid), Some(delta)) = (
                    data.get("assistantMessageID").and_then(Value::as_str),
                    data.get("delta").and_then(Value::as_str),
                )
            {
                let content = ensure_assistant_message(active_messages, mid, None, None, None);
                if let Some(AssistantContent::Text { text }) = content.last_mut() {
                    text.push_str(delta);
                } else {
                    content.push(AssistantContent::Text {
                        text: delta.to_owned(),
                    });
                }
                fx.scroll_to_bottom = true;
                fx.transcript_only = true;
                fx.changed = true;
            }
        }
        "session.text.ended" => {
            if is_selected
                && let (Some(mid), Some(full)) = (
                    data.get("assistantMessageID").and_then(Value::as_str),
                    data.get("text").and_then(Value::as_str),
                )
            {
                let content = ensure_assistant_message(active_messages, mid, None, None, None);
                if let Some(AssistantContent::Text { text }) = content.last_mut() {
                    *text = full.to_owned();
                } else {
                    content.push(AssistantContent::Text {
                        text: full.to_owned(),
                    });
                }
                fx.scroll_to_bottom = true;
                fx.changed = true;
            }
        }
        "session.reasoning.started" => {
            if is_selected
                && let Some(mid) = data.get("assistantMessageID").and_then(Value::as_str)
            {
                let content = ensure_assistant_message(active_messages, mid, None, None, None);
                if !matches!(content.last(), Some(AssistantContent::Reasoning { .. })) {
                    content.push(AssistantContent::Reasoning {
                        text: String::new(),
                    });
                    fx.changed = true;
                }
            }
        }
        "session.reasoning.delta" => {
            if is_selected
                && let (Some(mid), Some(delta)) = (
                    data.get("assistantMessageID").and_then(Value::as_str),
                    data.get("delta").and_then(Value::as_str),
                )
            {
                let content = ensure_assistant_message(active_messages, mid, None, None, None);
                if let Some(AssistantContent::Reasoning { text }) = content.last_mut() {
                    text.push_str(delta);
                } else {
                    content.push(AssistantContent::Reasoning {
                        text: delta.to_owned(),
                    });
                }
                fx.transcript_only = true;
                fx.changed = true;
            }
        }
        "session.reasoning.ended" => {
            if is_selected
                && let (Some(mid), Some(full)) = (
                    data.get("assistantMessageID").and_then(Value::as_str),
                    data.get("text").and_then(Value::as_str),
                )
            {
                let content = ensure_assistant_message(active_messages, mid, None, None, None);
                if let Some(AssistantContent::Reasoning { text }) = content.last_mut() {
                    *text = full.to_owned();
                } else {
                    content.push(AssistantContent::Reasoning {
                        text: full.to_owned(),
                    });
                }
                fx.changed = true;
            }
        }
        "session.tool.input.started" => {
            if is_selected
                && let (Some(mid), Some(tool_id), Some(name)) = (
                    data.get("assistantMessageID").and_then(Value::as_str),
                    data.get("id").and_then(Value::as_str),
                    data.get("name").and_then(Value::as_str),
                )
            {
                let content = ensure_assistant_message(active_messages, mid, None, None, None);
                upsert_tool_block(
                    content,
                    tool_id,
                    Some(name),
                    serde_json::json!({ "status": "running" }),
                );
                fx.scroll_to_bottom = true;
                fx.changed = true;
            }
        }
        "session.tool.called" => {
            if is_selected
                && let (Some(mid), Some(tool_id)) = (
                    data.get("assistantMessageID").and_then(Value::as_str),
                    data.get("id").and_then(Value::as_str),
                )
            {
                let content = ensure_assistant_message(active_messages, mid, None, None, None);
                let input = data.get("input").cloned().unwrap_or(Value::Null);
                upsert_tool_block(
                    content,
                    tool_id,
                    None,
                    serde_json::json!({ "status": "running", "input": input }),
                );
                fx.scroll_to_bottom = true;
                fx.changed = true;
            }
        }
        "session.tool.success" => {
            if is_selected
                && let (Some(mid), Some(tool_id)) = (
                    data.get("assistantMessageID").and_then(Value::as_str),
                    data.get("id").and_then(Value::as_str),
                )
            {
                let content = ensure_assistant_message(active_messages, mid, None, None, None);
                update_tool_status(content, tool_id, "completed");
                fx.changed = true;
            }
        }
        "session.tool.failed" => {
            if is_selected
                && let (Some(mid), Some(tool_id)) = (
                    data.get("assistantMessageID").and_then(Value::as_str),
                    data.get("id").and_then(Value::as_str),
                )
            {
                let content = ensure_assistant_message(active_messages, mid, None, None, None);
                update_tool_status(content, tool_id, "error");
                fx.changed = true;
            }
        }
        "session.step.ended" => {
            if let Some(sid) = event_sid
                && let Some(session) = sessions.iter_mut().find(|s| s.id == sid)
            {
                if let Some(cost) = data.get("cost").and_then(Value::as_f64) {
                    session.cost = Some(session.cost.unwrap_or(0.0) + cost);
                }
                if let Some(tokens) = data
                    .get("tokens")
                    .and_then(|v| serde_json::from_value::<TokenUsage>(v.clone()).ok())
                {
                    session.tokens = Some(tokens);
                }
                fx.changed = true;
            }
            if is_selected {
                fx.reload_diffs = true;
            }
        }
        "session.usage.updated" => {
            if let Some(sid) = event_sid
                && let Some(session) = sessions.iter_mut().find(|s| s.id == sid)
            {
                if let Some(cost) = data.get("cost").and_then(Value::as_f64) {
                    session.cost = Some(cost);
                }
                if let Some(tokens) = data
                    .get("tokens")
                    .and_then(|v| serde_json::from_value::<TokenUsage>(v.clone()).ok())
                {
                    session.tokens = Some(tokens);
                }
                fx.changed = true;
            }
        }
        "session.goal.updated" if is_selected => {
            if let Some(value) = data.get("goal")
                && let Ok(goal) = GoalState::decode(value.clone())
            {
                fx.goal_update = Some(goal);
                fx.changed = true;
            }
        }
        "session.metadata.updated" => {
            if let Some(sid) = event_sid
                && let Some(session) = sessions.iter_mut().find(|s| s.id == sid)
            {
                session.metadata = data.get("metadata").and_then(|m| serde_json::from_value(m.clone()).ok());
                fx.changed = true;
            }
        }
        "session.agent.selected" => {
            if let (Some(sid), Some(agent)) = (event_sid, data.get("agent").and_then(Value::as_str))
                && let Some(session) = sessions.iter_mut().find(|s| s.id == sid)
            {
                session.agent = Some(agent.to_owned());
                fx.changed = true;
            }
        }
        "session.model.selected" => {
            if let Some(sid) = event_sid
                && let Some(model) = data
                    .get("model")
                    .and_then(|v| serde_json::from_value::<ModelRef>(v.clone()).ok())
                && let Some(session) = sessions.iter_mut().find(|s| s.id == sid)
            {
                session.model = Some(model);
                fx.changed = true;
            }
        }
        "session.renamed" => {
            if let (Some(sid), Some(title)) = (event_sid, data.get("title").and_then(Value::as_str))
                && let Some(session) = sessions.iter_mut().find(|s| s.id == sid)
                && session.title.as_deref() != Some(title)
            {
                session.title = Some(title.to_owned());
                fx.background_title = !is_selected;
                fx.changed = true;
            }
        }
        "session.archived" => {
            if let Some(sid) = event_sid {
                if data.get("archived").and_then(Value::as_bool) == Some(true) {
                    fx.unavailable_session = Some(sid.to_owned());
                    sessions.retain(|s| s.id != sid);
                    active_sessions.remove(sid);
                    attention_sessions.remove(sid);
                } else {
                    fx.reload_sessions = true;
                }
                fx.changed = true;
            }
        }
        "session.deleted" => {
            if let Some(sid) = event_sid {
                fx.unavailable_session = Some(sid.to_owned());
                sessions.retain(|s| s.id != sid);
                active_sessions.remove(sid);
                attention_sessions.remove(sid);
                fx.changed = true;
            }
        }
        "session.created" | "session.forked" => {
            fx.reload_sessions = true;
        }
        "session.inbox.delivered" => {
            if is_selected {
                fx.reload_messages = true;
                fx.reload_inbox = true;
            }
        }
        "session.inbox.enqueued" | "session.inbox.removed" | "session.inbox.updated" => {
            if is_selected {
                fx.reload_inbox = true;
                fx.changed = true;
            }
        }
        "session.message.content.updated"
        | "session.retry"
        | "session.error"
        | "session.compaction.started"
        | "session.compaction.completed"
        | "session.shell.started"
        | "session.shell.completed"
        | "session.shell.exited" => {
            if is_selected {
                fx.reload_messages = true;
                fx.changed = true;
            }
        }
        "permission.asked" => {
            let sid = event_sid.map(str::to_owned);
            let req_id = data.get("id").and_then(Value::as_str).map(str::to_owned);
            let protected = is_protected_permission_json(data);
            if let Some(ref s) = sid {
                if auto_approve && !protected {
                    if let Some(rid) = req_id {
                        fx.auto_approve_permission = Some((s.clone(), rid));
                    }
                } else {
                    attention_sessions.insert(s.clone());
                }
                fx.changed = true;
            }
            if is_selected {
                fx.reload_permissions = true;
            }
            fx.reload_global_attention = true;
        }
        "permission.replied" | "permission.cleared" => {
            if is_selected {
                fx.reload_permissions = true;
            }
            fx.reload_global_attention = true;
        }
        t if t.starts_with("form.") => {
            if let Some(sid) = event_sid {
                if t == "form.created" {
                    attention_sessions.insert(sid.to_owned());
                }
                fx.changed = true;
            }
            if is_selected {
                fx.reload_forms = true;
            }
            fx.reload_global_attention = true;
        }
        t if t.contains("todo") => {
            if is_selected {
                fx.reload_todos = true;
            }
        }
        t if t.contains("worker") => {
            fx.reload_workers = true;
        }
        t if t.contains("harness") => {
            fx.reload_harnesses = true;
        }
        _ => {}
    }

    fx
}

fn ensure_assistant_message<'a>(
    messages: &'a mut Vec<SessionMessage>,
    message_id: &str,
    agent: Option<String>,
    model: Option<ModelRef>,
    started: Option<u64>,
) -> &'a mut Vec<AssistantContent> {
    let idx = if let Some(pos) = messages
        .iter()
        .position(|m| matches!(m, SessionMessage::Assistant { id, .. } if id == message_id))
    {
        pos
    } else {
        messages.push(SessionMessage::Assistant {
            id: message_id.to_owned(),
            agent: None,
            model: None,
            cost: None,
            time: started.map(|c| MessageTime {
                created: Some(c),
                completed: None,
            }),
            content: Vec::new(),
            error: None,
            retry: None,
            snapshot: None,
        });
        messages.len() - 1
    };
    match &mut messages[idx] {
        SessionMessage::Assistant {
            agent: existing_agent,
            model: existing_model,
            content,
            ..
        } => {
            if agent.is_some() {
                *existing_agent = agent;
            }
            if model.is_some() {
                *existing_model = model;
            }
            content
        }
        _ => unreachable!(),
    }
}

fn upsert_tool_block(
    content: &mut Vec<AssistantContent>,
    tool_id: &str,
    name: Option<&str>,
    new_state: Value,
) {
    if let Some(AssistantContent::Tool {
        name: existing_name,
        state,
        ..
    }) = content
        .iter_mut()
        .find(|b| matches!(b, AssistantContent::Tool { id, .. } if id == tool_id))
    {
        if let Some(n) = name {
            *existing_name = n.to_owned();
        }
        if let (Some(dst), Some(src)) = (state.as_object_mut(), new_state.as_object()) {
            for (k, v) in src {
                dst.insert(k.clone(), v.clone());
            }
        } else {
            *state = new_state;
        }
    } else {
        content.push(AssistantContent::Tool {
            id: tool_id.to_owned(),
            name: name.unwrap_or("tool").to_owned(),
            state: new_state,
        });
    }
}

fn update_tool_status(content: &mut [AssistantContent], tool_id: &str, status: &str) {
    if let Some(AssistantContent::Tool { state, .. }) = content
        .iter_mut()
        .find(|b| matches!(b, AssistantContent::Tool { id, .. } if id == tool_id))
    {
        if let Some(obj) = state.as_object_mut() {
            obj.insert("status".to_owned(), Value::String(status.to_owned()));
        } else {
            *state = serde_json::json!({ "status": status });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use redcode_client::{SessionLocation, TunnelKind, WorkerRegistration, WorkerStatus};

    #[test]
    fn visible_tabs_keep_saved_order_and_skip_unloaded_sessions() {
        let sessions: Vec<SessionInfo> = ["a", "b", "c", "d", "extra"]
            .map(|id| {
                serde_json::from_value(serde_json::json!({
                    "id": id, "location": { "directory": "/repo" }
                }))
                .unwrap()
            })
            .into();
        let tabs = ["d", "missing", "b", "a", "c"].map(str::to_string);
        let ids = |order: &[String]| {
            visible_session_tabs(order, &sessions)
                .into_iter()
                .map(|session| session.id.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&tabs[..3]), ["d", "b"]);
        assert_eq!(ids(&tabs), ["d", "b", "a", "c"]);
        assert!(ids(&[]).is_empty());
    }

    #[test]
    fn groups_sessions_by_normalized_directory_and_supports_exact_session_id_search() {
        let sessions = vec![
            SessionInfo {
                metadata: None,
                id: "ses_01JXYZABCDEF1234567890".into(),
                title: Some("Fix ACP".into()),
                location: SessionLocation {
                    directory: r"C:\Users\filip\redcode".into(),
                    workspace_id: None,
                },
                agent: Some("build".into()),
                model: None,
                cost: Some(1.25),
                tokens: None,
                outcome: None,
                time: None,
                share: None,
                parent_id: None,
            },
            SessionInfo {
                metadata: None,
                id: "ses_2".into(),
                title: None,
                location: SessionLocation {
                    directory: "C:/Users/filip/redcode/".into(),
                    workspace_id: None,
                },
                agent: Some("review".into()),
                model: None,
                cost: None,
                tokens: None,
                outcome: None,
                time: None,
                share: None,
                parent_id: None,
            },
            SessionInfo {
                metadata: None,
                id: "ses_3".into(),
                title: Some("K8s rollout".into()),
                location: SessionLocation {
                    directory: "/srv/k8s/cluster".into(),
                    workspace_id: None,
                },
                agent: None,
                model: None,
                cost: None,
                tokens: None,
                outcome: None,
                time: None,
                share: None,
                parent_id: None,
            },
        ];

        let groups = group_sessions_by_project(&sessions, "");
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].label, "redcode");
        assert_eq!(groups[0].sessions.len(), 2);
        assert_eq!(groups[1].label, "cluster");
        assert_eq!(session_display_title(&sessions[0]), "Fix ACP");
        assert_eq!(session_display_title(&sessions[1]), "New session");

        let filtered = group_sessions_by_project(&sessions, "k8s");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].label, "cluster");

        let by_exact_id = group_sessions_by_project(&sessions, "ses_01JXYZABCDEF1234567890");
        assert_eq!(by_exact_id.len(), 1);
        assert_eq!(by_exact_id[0].sessions.len(), 1);
        assert_eq!(by_exact_id[0].sessions[0].id, "ses_01JXYZABCDEF1234567890");

        let missing_id = group_sessions_by_project(&sessions, "ses_99ZZZZZZZZZZZZZZZZZZ");
        assert!(missing_id.is_empty());
        let mut named = sessions.clone();
        for session in &mut named {
            session.metadata = serde_json::from_value(serde_json::json!({"redcode.threadGroup":"Roadmap"})).ok();
        }
        let grouped = group_sessions_by_project(&named, "ROADMAP");
        assert_eq!(grouped.len(), 1);
        assert_eq!(grouped[0].label, "Roadmap");
        assert_eq!(grouped[0].sessions.len(), named.len());
        named[0].title = Some("Fix Julius’s sidebar scroll at 100%".into());
        let results = group_sessions_by_project(&named, "scroll roadmap JULIUS'S c:/users 100% fix");
        assert_eq!(results[0].sessions.len(), 1);
        assert_eq!(results[0].sessions[0].id, named[0].id);
        assert!(group_sessions_by_project(&named, "fix_scroll").is_empty());
    }

    #[test]
    fn resolves_canonical_inspector_tab_ids_and_legacy_aliases() {
        for &tab in &InspectorTab::ALL {
            assert_eq!(InspectorTab::from_id(tab.id()), Some(tab));
        }
        assert_eq!(InspectorTab::from_id("usage"), Some(InspectorTab::Context));
        assert_eq!(InspectorTab::from_id("summary"), Some(InspectorTab::Details));
        assert_eq!(InspectorTab::from_id("changes"), Some(InspectorTab::Review));
        assert_eq!(InspectorTab::from_id("files"), Some(InspectorTab::File));
        assert_eq!(InspectorTab::from_id("office"), Some(InspectorTab::Office));
        assert_eq!(InspectorTab::from_id("unknown-tab"), None);
    }

    #[test]
    fn collapses_timestamped_session_fallback_titles_via_redcode_app() {
        let base = SessionInfo {
            metadata: None,
            id: "ses_1234567890".into(),
            title: Some("New session - 2026-07-30T18:45:03.662Z".into()),
            location: SessionLocation {
                directory: "/repo".into(),
                workspace_id: None,
            },
            agent: None,
            model: None,
            cost: None,
            tokens: None,
            outcome: None,
            time: None,
            share: None,
            parent_id: None,
        };
        assert_eq!(session_display_title(&base), "New session");

        let mut child = base.clone();
        child.title = None;
        child.parent_id = Some("ses_parent".into());
        assert_eq!(session_display_title(&child), "Child session");
    }

    #[test]
    fn only_new_titles_in_background_sessions_can_wait_for_a_redraw() {
        let mut sessions: Vec<SessionInfo> = serde_json::from_value(serde_json::json!([
            {"id": "other", "title": "Before", "location": {"directory": "/project"}},
            {"id": "selected", "location": {"directory": "/project"}}
        ])).unwrap();
        let mut rename = |id: &str| apply_sse_event(
            &serde_json::json!({"type":"session.renamed","data":{"sessionID":id,"title":"After"}}).to_string(),
            Some("selected"), false, &mut sessions, &mut vec![],
            &mut BTreeSet::new(), &mut BTreeSet::new(),
        );
        let other = rename("other");
        assert!(other.changed && other.background_title);
        assert!(!rename("other").changed);
        let selected = rename("selected");
        assert!(selected.changed && !selected.background_title);
        assert_eq!(sessions[0].title.as_deref(), Some("After"));
    }

    #[test]
    fn goal_progress_is_scoped_and_clears_without_reloading_messages() {
        let event = |sid: &str, goal: Value| {
            apply_sse_event(
                &serde_json::json!({"type":"session.goal.updated","data":{"sessionID":sid,"goal":goal}}).to_string(),
                Some("selected"), false, &mut vec![], &mut vec![],
                &mut BTreeSet::new(), &mut BTreeSet::new(),
            )
        };
        let goal = serde_json::json!({
            "status":"waiting", "objective":"Ship a small binary", "turns":{"used":2,"max":20}
        });
        assert!(!event("other", goal.clone()).changed);
        let update = event("selected", goal);
        assert!(update.changed && !update.reload_messages);
        let value = update.goal_update.flatten().unwrap();
        assert!(value.active);
        assert_eq!(value.goal.as_deref(), Some("Ship a small binary"));
        assert_eq!((value.iteration, value.max_iterations), (Some(2), Some(20)));
        assert_eq!(event("selected", Value::Null).goal_update, Some(None));
    }

    #[test]
    fn applies_incremental_sse_deltas_without_refetching() {
        let mut sessions = vec![SessionInfo {
            metadata: None,
            id: "ses_1".into(),
            title: Some("Initial".into()),
            location: SessionLocation {
                directory: "/repo".into(),
                workspace_id: None,
            },
            agent: Some("build".into()),
            model: Some(ModelRef::new("openai", "gpt-5.4", None)),
            cost: Some(0.10),
            tokens: None,
            outcome: None,
            time: None,
            share: None,
            parent_id: None,
        }];
        let mut messages = Vec::new();
        let mut active = BTreeSet::new();
        let mut attention = BTreeSet::new();

        let fx1 = apply_sse_event(
            r#"{"type":"session.step.started","data":{"sessionID":"ses_1","assistantMessageID":"msg_1","agent":"creator","model":{"providerID":"openai","id":"gpt-5.4","variant":"high"},"started":1000}}"#,
            Some("ses_1"),
            false,
            &mut sessions,
            &mut messages,
            &mut active,
            &mut attention,
        );
        assert!(!fx1.reload_messages && !fx1.transcript_only);
        assert!(active.contains("ses_1"));

        let fx2 = apply_sse_event(
            r#"{"type":"session.text.delta","data":{"sessionID":"ses_1","assistantMessageID":"msg_1","ordinal":0,"delta":"Hello "}}"#,
            Some("ses_1"),
            false,
            &mut sessions,
            &mut messages,
            &mut active,
            &mut attention,
        );
        let fx3 = apply_sse_event(
            r#"{"type":"session.text.delta","data":{"sessionID":"ses_1","assistantMessageID":"msg_1","ordinal":0,"delta":"world!"}}"#,
            Some("ses_1"),
            false,
            &mut sessions,
            &mut messages,
            &mut active,
            &mut attention,
        );
        assert!(!fx2.reload_messages && !fx3.reload_messages && fx3.scroll_to_bottom);
        assert!(fx2.transcript_only && fx3.transcript_only);
        match &messages[0] {
            SessionMessage::Assistant { content, .. } => {
                assert_eq!(
                    content,
                    &vec![AssistantContent::Text {
                        text: "Hello world!".into()
                    }]
                );
            }
            other => panic!("unexpected: {other:?}"),
        }

        let fx_perm = apply_sse_event(
            r#"{"type":"permission.asked","data":{"id":"per_9","sessionID":"ses_1"}}"#,
            Some("ses_1"),
            true,
            &mut sessions,
            &mut messages,
            &mut active,
            &mut attention,
        );
        assert_eq!(
            fx_perm.auto_approve_permission,
            Some(("ses_1".into(), "per_9".into()))
        );

        apply_sse_event(
            r#"{"type":"session.usage.updated","data":{"sessionID":"ses_1","cost":1.5,"tokens":{"input":50000,"output":2000,"reasoning":0,"cache":{"read":0,"write":0}}}}"#,
            Some("ses_1"),
            false,
            &mut sessions,
            &mut messages,
            &mut active,
            &mut attention,
        );
        assert_eq!(compute_context_percent(&sessions[0], &[]), Some(26));
    }

    #[test]
    fn reasoning_deltas_notify_only_the_selected_transcript() {
        let mut messages = Vec::new();
        for selected in ["ses_other", "ses_1"] {
            let effects = apply_sse_event(
                r#"{"type":"session.reasoning.delta","data":{"sessionID":"ses_1","assistantMessageID":"msg_1","delta":"Plan"}}"#,
                Some(selected),
                false,
                &mut Vec::new(),
                &mut messages,
                &mut BTreeSet::new(),
                &mut BTreeSet::new(),
            );
            assert_eq!(effects.changed, selected == "ses_1");
            assert_eq!(effects.transcript_only, selected == "ses_1");
            assert_eq!(messages.len(), usize::from(selected == "ses_1"));
        }
    }

    #[test]
    fn builds_k8s_standalone_tunnel_connect_command() {
        let invite = WorkerInvitation {
            id: "rpi-01".into(),
            tags: vec!["k8s".into(), "arm64".into()],
            code: "inv_secret123".into(),
            expires_at: 1_900_000_000,
        };
        let cmd = build_tunnel_connect_command("http://192.168.1.10:35555/", &invite);
        assert_eq!(
            cmd,
            "redcode workers connect --standalone --url http://192.168.1.10:35555 --id rpi-01 --code inv_secret123 --tag k8s --tag arm64"
        );
    }

    #[test]
    fn counts_online_and_tunnel_workers() {
        let snapshot = WorkerSnapshot {
            available: true,
            reason: None,
            workers: vec![WorkerStatus {
                worker: WorkerRegistration::Tunnel {
                    id: "rpi-01".into(),
                    kind: TunnelKind::Tunnel,
                    token_env: "cred_1".into(),
                    directories: vec!["/workspace".into()],
                    tags: vec!["arm64".into()],
                },
                connection: "online".into(),
                platform: Some("linux".into()),
                latency_ms: Some(12.4),
            }],
            batches: vec![],
        };
        assert_eq!(online_worker_count(&snapshot), 1);
        assert_eq!(tunnel_worker_count(&snapshot), 1);
    }
}
