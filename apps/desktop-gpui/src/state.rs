//! Pure UI state, endpoint discovery, timeline turn projection, and formatting helpers.

use redcode_client::{
    ArtifactInfo, AssistantContent, CreatorComponentInfo, CreatorPluginInfo, DesignInfo, Endpoint,
    FileDiffInfo, ForeignSessionInfo, ForeignSourceInfo, FormInfo, FsEntry, GoalState,
    HarnessDriver, InboxItem, MessageTime, ModelInfo, ModelRef, MonitorInfo, PermissionRequest,
    PtyInfo, RemoteAccessInfo, ServerInfo, SessionInfo, SessionMessage, TodoInfo, TokenUsage,
    VcsInfo, WorkerInvitation, WorkerSnapshot, discover_local_service,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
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
            Self::Review => "review",
            Self::Terminal => "terminal",
            Self::File => "file",
            Self::Context => "context",
            Self::Details => "details",
            Self::Execution => "execution",
            Self::Delivery => "delivery",
            Self::Btw => "btw",
            Self::Debug => "debug",
            Self::Creator => "creator",
            Self::Design => "design",
            Self::Browser => "browser",
            Self::Pairing => "pairing",
            Self::Import => "import",
            Self::Ssh => "ssh",
            Self::Wsl => "wsl",
            Self::Updater => "updater",
            Self::Office => "microsoft-office",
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
            "review" | "changes" => Some(Self::Review),
            "terminal" => Some(Self::Terminal),
            "file" | "files" => Some(Self::File),
            "context" => Some(Self::Context),
            "details" => Some(Self::Details),
            "execution" => Some(Self::Execution),
            "delivery" => Some(Self::Delivery),
            "btw" => Some(Self::Btw),
            "debug" => Some(Self::Debug),
            "creator" => Some(Self::Creator),
            "design" => Some(Self::Design),
            "browser" => Some(Self::Browser),
            "pairing" => Some(Self::Pairing),
            "import" => Some(Self::Import),
            "ssh" => Some(Self::Ssh),
            "wsl" => Some(Self::Wsl),
            "updater" => Some(Self::Updater),
            "microsoft-office" | "office" => Some(Self::Office),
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
    pub file: String,
    pub line: Option<u32>,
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

#[cfg(test)]
#[derive(Clone, Debug, Default)]
pub struct ProjectedTimeline {
    pub entries: Vec<TimelineEntry>,
    pub hidden_system_count: usize,
}

/// Side effects requested by the pure incremental SSE reducer so the UI never refetches
/// the whole conversation on every streamed token delta.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SseEffects {
    pub reload_sessions: bool,
    pub reload_messages: bool,
    pub reload_diffs: bool,
    pub reload_todos: bool,
    pub reload_forms: bool,
    pub reload_permissions: bool,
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
    pub name: String,
    pub status: String,
    pub detail: Option<String>,
}

/// Projected editorial conversation entry so consecutive tool-only assistant messages collapse
/// into a single quiet `Worked · ...` summary just like RedCode Desktop.
#[cfg(test)]
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub enum TimelineEntry {
    User {
        id: String,
        text: String,
    },
    WorkSummary {
        id: String,
        summary: String,
        failed_count: usize,
        steps: Vec<ToolStep>,
    },
    AssistantReply {
        id: String,
        text: String,
        footer: String,
    },
    SystemNote {
        text: String,
    },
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
    if let Some(title) = session.title.as_deref() {
        let trimmed = title.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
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

#[cfg(test)]
pub fn format_duration_ms(ms: u64) -> String {
    let secs = ms / 1000;
    if secs < 1 {
        return format!("{ms}ms");
    }
    if secs < 60 {
        return format!("{secs}s");
    }
    let mins = secs / 60;
    let rem = secs % 60;
    if rem == 0 {
        format!("{mins}m")
    } else {
        format!("{mins}m {rem}s")
    }
}

/// Projects raw server messages into a calm editorial timeline: consecutive tool runs across
/// assistant steps collapse into a single expandable `WorkSummary` line right above the reply,
/// and internal `Synthetic` / instruction-loaded / todo-reminder notices are hidden unless toggled.
#[cfg(test)]
pub fn project_timeline(
    messages: &[SessionMessage],
    show_system_notices: bool,
) -> ProjectedTimeline {
    let mut entries = Vec::new();
    let mut hidden_system_count = 0usize;
    let mut pending_steps: Vec<ToolStep> = Vec::new();
    let mut pending_first_id: Option<String> = None;
    let mut pending_start_ms: Option<u64> = None;
    let mut pending_end_ms: Option<u64> = None;

    let flush_work = |entries: &mut Vec<TimelineEntry>,
                      steps: &mut Vec<ToolStep>,
                      first_id: &mut Option<String>,
                      start_ms: &mut Option<u64>,
                      end_ms: &mut Option<u64>| {
        if steps.is_empty() {
            return;
        }
        let id = first_id.take().unwrap_or_else(|| "work".into());
        let failed = steps.iter().filter(|s| s.status == "error").count();
        let duration_label = match (*start_ms, *end_ms) {
            (Some(s), Some(e)) if e > s => Some(format_duration_ms(e - s)),
            _ => None,
        };
        let summary = summarize_tool_steps(steps, duration_label.as_deref());
        entries.push(TimelineEntry::WorkSummary {
            id,
            summary,
            failed_count: failed,
            steps: std::mem::take(steps),
        });
        *start_ms = None;
        *end_ms = None;
    };

    for msg in messages {
        match msg {
            SessionMessage::User { id, text } => {
                flush_work(
                    &mut entries,
                    &mut pending_steps,
                    &mut pending_first_id,
                    &mut pending_start_ms,
                    &mut pending_end_ms,
                );
                entries.push(TimelineEntry::User {
                    id: id.clone(),
                    text: text.clone(),
                });
            }
            SessionMessage::Assistant {
                id,
                agent,
                model,
                cost: _,
                time,
                content,
                ..
            } => {
                let mut text_parts = Vec::new();
                for block in content {
                    match block {
                        AssistantContent::Text { text } if !text.trim().is_empty() => {
                            text_parts.push(text.as_str());
                        }
                        AssistantContent::Tool { name, state, .. } => {
                            let status = block.tool_status().unwrap_or("running").to_owned();
                            let detail = extract_tool_detail(name, state);
                            if pending_first_id.is_none() {
                                pending_first_id = Some(id.clone());
                            }
                            if let Some(t) = time {
                                if pending_start_ms.is_none() {
                                    pending_start_ms = t.created;
                                }
                                if t.completed.is_some() {
                                    pending_end_ms = t.completed;
                                }
                            }
                            pending_steps.push(ToolStep {
                                name: name.clone(),
                                status,
                                detail,
                            });
                        }
                        _ => {}
                    }
                }
                if !text_parts.is_empty() {
                    flush_work(
                        &mut entries,
                        &mut pending_steps,
                        &mut pending_first_id,
                        &mut pending_start_ms,
                        &mut pending_end_ms,
                    );
                    let mut footer_bits = Vec::new();
                    footer_bits.push(agent.clone().unwrap_or_else(|| "Assistant".into()));
                    if let Some(m) = model.as_ref().and_then(|m| m.model_id.as_deref()) {
                        let label = match model.as_ref().and_then(|m| m.variant.as_deref()) {
                            Some(v) if !v.is_empty() => format!("{m} ({v})"),
                            _ => m.to_owned(),
                        };
                        footer_bits.push(label);
                    }
                    if let Some(t) = time
                        && let (Some(c), Some(done)) = (t.created, t.completed)
                        && done > c
                    {
                        footer_bits.push(format_duration_ms(done - c));
                    }
                    entries.push(TimelineEntry::AssistantReply {
                        id: id.clone(),
                        text: text_parts.join("\n\n"),
                        footer: footer_bits.join(" · "),
                    });
                }
            }
            SessionMessage::Shell {
                id,
                command,
                status,
                ..
            } => {
                if pending_first_id.is_none() {
                    pending_first_id = Some(id.clone());
                }
                pending_steps.push(ToolStep {
                    name: "shell".into(),
                    status: status.clone().unwrap_or_else(|| "completed".into()),
                    detail: Some(truncate_chars(command, 64)),
                });
            }
            SessionMessage::Synthetic {
                id: _,
                text,
                description,
                ..
            } => {
                let summary = description.clone().unwrap_or_else(|| text.clone());
                if !summary.trim().is_empty() {
                    if show_system_notices {
                        entries.push(TimelineEntry::SystemNote {
                            text: truncate_chars(&summary, 140),
                        });
                    } else {
                        hidden_system_count += 1;
                    }
                }
            }
            SessionMessage::System {
                id: _,
                text,
                description,
                ..
            } => {
                let summary = description.clone().unwrap_or_else(|| text.clone());
                let trimmed = summary.trim();
                if !trimmed.is_empty() {
                    if is_internal_noise_notice(trimmed) && !show_system_notices {
                        hidden_system_count += 1;
                    } else {
                        entries.push(TimelineEntry::SystemNote {
                            text: truncate_chars(trimmed, 140),
                        });
                    }
                }
            }
            SessionMessage::AgentSwitched { .. }
            | SessionMessage::ModelSwitched { .. }
            | SessionMessage::LocationSwitched { .. }
            | SessionMessage::Skill { .. }
            | SessionMessage::Compaction { .. }
            | SessionMessage::Idle { .. }
            | SessionMessage::Other => {}
        }
    }

    flush_work(
        &mut entries,
        &mut pending_steps,
        &mut pending_first_id,
        &mut pending_start_ms,
        &mut pending_end_ms,
    );

    ProjectedTimeline {
        entries,
        hidden_system_count,
    }
}

#[cfg(test)]
fn is_internal_noise_notice(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.starts_with("loaded ") && (lower.contains("agents.md") || lower.contains("claude.md"))
        || lower.contains("unfinished todo items")
        || lower.contains("continue working instead of giving a final response")
        || lower.starts_with("<system-reminder>")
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

#[cfg(test)]
fn extract_tool_detail(name: &str, state: &serde_json::Value) -> Option<String> {
    let input = state.get("input")?;
    for key in ["command", "file_path", "path", "pattern", "query", "title"] {
        if let Some(s) = input.get(key).and_then(|v| v.as_str()) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(truncate_chars(trimmed, 68));
            }
        }
    }
    let _ = name;
    None
}

#[cfg(test)]
fn summarize_tool_steps(steps: &[ToolStep], duration: Option<&str>) -> String {
    let mut counts: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for step in steps {
        let entry = counts.entry(step.name.as_str()).or_insert((0, 0));
        entry.0 += 1;
        if step.status == "error" {
            entry.1 += 1;
        }
    }
    let mut parts: Vec<String> = Vec::new();
    let mut ranked: Vec<(&str, usize, usize)> = counts
        .into_iter()
        .map(|(k, (total, errs))| (k, total, errs))
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));

    for (name, total, errs) in ranked.into_iter().take(3) {
        let label = match name {
            "shell" | "bash" => {
                if total == 1 {
                    "Ran 1 command".to_owned()
                } else {
                    format!("Ran {total} commands")
                }
            }
            "read" | "read_file" => format!("read {total}"),
            "patch" | "edit" | "write" => format!("edited {total}"),
            "glob" | "grep" | "search" => format!("searched {total}"),
            other => format!("{total} {other}"),
        };
        if errs > 0 {
            parts.push(format!("{label} ({errs} failed)"));
        } else {
            parts.push(label);
        }
    }

    let prefix = match duration {
        Some(d) => format!("Worked for {d}"),
        None => format!(
            "Worked ({} step{})",
            steps.len(),
            if steps.len() == 1 { "" } else { "s" }
        ),
    };
    if parts.is_empty() {
        prefix
    } else {
        format!("{prefix} · {}", parts.join(", "))
    }
}

pub fn group_sessions_by_project(sessions: &[SessionInfo], filter: &str) -> Vec<ProjectGroup> {
    let needle = filter.trim().to_lowercase();
    let mut map: BTreeMap<String, Vec<SessionInfo>> = BTreeMap::new();
    for session in sessions {
        if !needle.is_empty() {
            let title = session_display_title(session).to_lowercase();
            let dir = session.location.directory.to_lowercase();
            if !title.contains(&needle) && !dir.contains(&needle) {
                continue;
            }
        }
        map.entry(session.location.directory.clone())
            .or_default()
            .push(session.clone());
    }
    let mut groups: Vec<ProjectGroup> = map
        .into_iter()
        .map(|(directory, sessions)| {
            let label = directory_basename(&directory);
            let mono = monogram(&label);
            ProjectGroup {
                directory,
                label,
                monogram: mono,
                sessions,
            }
        })
        .collect();
    groups.sort_by(|a, b| b.sessions.len().cmp(&a.sessions.len()).then_with(|| a.label.cmp(&b.label)));
    groups
}

pub fn harness_driver_label(driver: HarnessDriver) -> &'static str {
    match driver {
        HarnessDriver::Claude => "CLAUDE",
        HarnessDriver::Codex => "CODEX",
        HarnessDriver::Acp => "ACP",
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
            {
                session.title = Some(title.to_owned());
                fx.changed = true;
            }
        }
        "session.archived" => {
            if let Some(sid) = event_sid {
                if data.get("archived").and_then(Value::as_bool) == Some(true) {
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
                sessions.retain(|s| s.id != sid);
                active_sessions.remove(sid);
                attention_sessions.remove(sid);
                fx.changed = true;
            }
        }
        "session.created" | "session.forked" => {
            fx.reload_sessions = true;
        }
        "session.inbox.delivered" | "session.message.content.updated" => {
            if is_selected {
                fx.reload_messages = true;
            }
        }
        "permission.asked" => {
            let sid = event_sid.map(str::to_owned);
            let req_id = data.get("id").and_then(Value::as_str).map(str::to_owned);
            if let Some(ref s) = sid {
                if auto_approve {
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
        }
        "permission.replied" | "permission.cleared" => {
            if is_selected {
                fx.reload_permissions = true;
            }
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
    use serde_json::json;

    #[test]
    fn groups_sessions_by_directory_with_clean_basenames() {
        let sessions = vec![
            SessionInfo {
                id: "ses_1".into(),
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
                id: "ses_2".into(),
                title: None,
                location: SessionLocation {
                    directory: r"C:\Users\filip\redcode".into(),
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

        let filtered = group_sessions_by_project(&sessions, "k8s");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].label, "cluster");
    }

    #[test]
    fn collapses_consecutive_tool_calls_into_one_work_summary() {
        let messages = vec![
            SessionMessage::User {
                id: "m1".into(),
                text: "Check plugin".into(),
            },
            SessionMessage::Assistant {
                id: "m2".into(),
                agent: Some("creator".into()),
                model: None,
                cost: None,
                time: None,
                content: vec![
                    AssistantContent::Tool {
                        id: "c1".into(),
                        name: "shell".into(),
                        state: json!({ "status": "completed", "input": { "command": "cargo test" } }),
                    },
                    AssistantContent::Tool {
                        id: "c2".into(),
                        name: "shell".into(),
                        state: json!({ "status": "error", "input": { "command": "curl :8787" } }),
                    },
                ],
                error: None,
                retry: None,
                snapshot: None,
            },
            SessionMessage::Assistant {
                id: "m3".into(),
                agent: Some("creator".into()),
                model: None,
                cost: None,
                time: None,
                content: vec![AssistantContent::Text {
                    text: "Found two versions.".into(),
                }],
                error: None,
                retry: None,
                snapshot: None,
            },
        ];

        let projected = project_timeline(&messages, false);
        assert_eq!(projected.entries.len(), 3);
        assert_eq!(projected.hidden_system_count, 0);
        match &projected.entries[1] {
            TimelineEntry::WorkSummary {
                summary,
                failed_count,
                steps,
                ..
            } => {
                assert_eq!(*failed_count, 1);
                assert_eq!(steps.len(), 2);
                assert!(summary.contains("Ran 2 commands (1 failed)"));
            }
            other => panic!("expected WorkSummary, got {other:?}"),
        }
    }

    #[test]
    fn suppresses_synthetic_and_internal_notices_by_default() {
        let messages = vec![
            SessionMessage::Synthetic {
                id: "s1".into(),
                text: "You still have unfinished todo items. Continue working.".into(),
                description: None,
                metadata: None,
            },
            SessionMessage::System {
                id: "s2".into(),
                text: "Loaded C:\\Users\\filip\\AGENTS.md".into(),
                description: None,
                metadata: None,
            },
            SessionMessage::User {
                id: "u1".into(),
                text: "Hello".into(),
            },
        ];
        let hidden = project_timeline(&messages, false);
        assert_eq!(hidden.entries.len(), 1);
        assert_eq!(hidden.hidden_system_count, 2);

        let shown = project_timeline(&messages, true);
        assert_eq!(shown.entries.len(), 3);
        assert_eq!(shown.hidden_system_count, 0);
    }

    #[test]
    fn applies_incremental_sse_deltas_without_refetching() {
        let mut sessions = vec![SessionInfo {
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
        assert!(!fx1.reload_messages);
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
