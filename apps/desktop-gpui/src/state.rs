//! Pure UI state, endpoint discovery, and projection helpers for `redcode-desktop`.

use redcode_client::{
    Endpoint, FileDiffInfo, FormInfo, HarnessDriver, HarnessSnapshot, PermissionRequest,
    ServerInfo, SessionInfo, SessionMessage, WorkerInvitation, WorkerSnapshot,
    discover_local_service,
};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Page {
    #[default]
    Threads,
    Workers,
    Harnesses,
    Connection,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum ConnectionState {
    #[default]
    Connecting,
    Connected(ServerInfo),
    Disconnected(String),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ThreadTab {
    #[default]
    Timeline,
    Changes,
    Terminal,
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
    pub sessions: Vec<SessionInfo>,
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
    let short = session.id.chars().take(12).collect::<String>();
    format!("Session {short}")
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

pub fn group_sessions_by_project(sessions: &[SessionInfo]) -> Vec<ProjectGroup> {
    let mut map: BTreeMap<String, Vec<SessionInfo>> = BTreeMap::new();
    for session in sessions {
        map.entry(session.location.directory.clone())
            .or_default()
            .push(session.clone());
    }
    map.into_iter()
        .map(|(directory, sessions)| ProjectGroup {
            label: directory_basename(&directory),
            directory,
            sessions,
        })
        .collect()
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

pub fn installed_harness_count(snapshot: &HarnessSnapshot) -> usize {
    snapshot.providers.iter().filter(|p| p.installed).count()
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
    use redcode_client::{SessionLocation, WorkerRegistration, WorkerStatus, TunnelKind};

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
                parent_id: None,
            },
        ];

        let groups = group_sessions_by_project(&sessions);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].label, "cluster");
        assert_eq!(groups[0].sessions.len(), 1);
        assert_eq!(groups[1].label, "redcode");
        assert_eq!(groups[1].sessions.len(), 2);
        assert_eq!(session_display_title(&sessions[0]), "Fix ACP");
        assert_eq!(session_display_title(&sessions[1]), "Session ses_2");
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
