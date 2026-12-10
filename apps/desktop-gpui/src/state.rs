//! Pure UI state, endpoint discovery, timeline turn projection, and formatting helpers.

use redcode_client::{
    AssistantContent, Endpoint, FileDiffInfo, FormInfo, HarnessDriver, PermissionRequest,
    ServerInfo, SessionInfo, SessionMessage, WorkerInvitation, WorkerSnapshot,
    discover_local_service,
};
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Page {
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

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum InspectorTab {
    #[default]
    Changes,
    Terminal,
    Workers,
    Harnesses,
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
    pub forms: Vec<FormInfo>,
    pub permissions: Vec<PermissionRequest>,
    pub diffs: Vec<FileDiffInfo>,
    pub terminals: Vec<TerminalEntry>,
    pub loading: bool,
    pub sending: bool,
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
#[derive(Clone, Debug)]
pub enum TimelineEntry {
    User {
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
/// assistant steps collapse into a single expandable `WorkSummary` line right above the reply.
pub fn project_timeline(messages: &[SessionMessage]) -> Vec<TimelineEntry> {
    let mut entries = Vec::new();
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
            SessionMessage::User { id: _, text } => {
                flush_work(
                    &mut entries,
                    &mut pending_steps,
                    &mut pending_first_id,
                    &mut pending_start_ms,
                    &mut pending_end_ms,
                );
                entries.push(TimelineEntry::User { text: text.clone() });
            }
            SessionMessage::Assistant {
                id,
                agent,
                model,
                cost: _,
                time,
                content,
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
                        footer_bits.push(m.to_owned());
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
            SessionMessage::System {
                id: _,
                text,
                description,
            }
            | SessionMessage::Synthetic {
                id: _,
                text,
                description,
            } => {
                let summary = description.clone().unwrap_or_else(|| text.clone());
                if !summary.trim().is_empty() {
                    entries.push(TimelineEntry::SystemNote {
                        text: truncate_chars(&summary, 140),
                    });
                }
            }
            SessionMessage::Other => {}
        }
    }

    flush_work(
        &mut entries,
        &mut pending_steps,
        &mut pending_first_id,
        &mut pending_start_ms,
        &mut pending_end_ms,
    );

    entries
}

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

/// Checks whether an incoming SSE event payload likely touches sessions, messages, forms,
/// permissions, workers, or harnesses.
pub fn sse_event_targets(event_type: Option<&str>, data: &str) -> (bool, bool, bool) {
    let combined = format!("{} {}", event_type.unwrap_or_default(), data);
    let session = combined.contains("session")
        || combined.contains("message")
        || combined.contains("form")
        || combined.contains("permission")
        || combined.contains("todo");
    let workers = combined.contains("worker");
    let harnesses = combined.contains("harness");
    (session, workers, harnesses)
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
                time: None,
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
                time: None,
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
                time: None,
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
            },
        ];

        let projected = project_timeline(&messages);
        assert_eq!(projected.len(), 3);
        match &projected[1] {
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
