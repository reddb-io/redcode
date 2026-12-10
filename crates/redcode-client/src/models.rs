//! Typed `serde` models mirroring `@opencode/schema` contracts for GPUI / Rust clients.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerInfo {
    pub version: String,
    #[serde(default)]
    pub urls: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionLocation {
    pub directory: String,
    #[serde(default, rename = "workspaceID")]
    pub workspace_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    pub location: SessionLocation,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default, rename = "parentID")]
    pub parent_id: Option<String>,
}

/// Generic `{ "data": T }` wire envelope returned by Redcode HTTP endpoints.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataEnvelope<T> {
    pub data: T,
}

/// Projected session message returned by `GET /api/session/:id/message`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum SessionMessage {
    User {
        id: String,
        text: String,
    },
    Assistant {
        id: String,
        #[serde(default)]
        agent: Option<String>,
        #[serde(default)]
        content: Vec<AssistantContent>,
    },
    System {
        id: String,
        text: String,
        #[serde(default)]
        description: Option<String>,
    },
    Synthetic {
        id: String,
        text: String,
        #[serde(default)]
        description: Option<String>,
    },
    Shell {
        id: String,
        command: String,
        #[serde(default)]
        status: Option<String>,
    },
    #[serde(other)]
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum AssistantContent {
    Text {
        text: String,
    },
    Reasoning {
        text: String,
    },
    Tool {
        id: String,
        name: String,
        #[serde(default)]
        state: Value,
    },
    #[serde(other)]
    Other,
}

impl AssistantContent {
    pub fn tool_status(&self) -> Option<&str> {
        match self {
            Self::Tool { state, .. } => state.get("status").and_then(Value::as_str),
            _ => None,
        }
    }
}

/// Pending permission request returned by `GET /api/session/:id/permission`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionRequest {
    pub id: String,
    #[serde(rename = "sessionID")]
    pub session_id: String,
    pub action: String,
    #[serde(default)]
    pub resources: Vec<String>,
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PermissionReply {
    Once,
    Always,
    Reject,
}

/// Supported external harness drivers (including generic ACP client runtimes).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HarnessDriver {
    Claude,
    Codex,
    Acp,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessProvider {
    #[serde(default)]
    pub id: Option<String>,
    pub driver: HarnessDriver,
    #[serde(default)]
    pub label: Option<String>,
    pub executable: String,
    pub installed: bool,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub authenticated: Option<bool>,
    #[serde(default)]
    pub detail: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessRun {
    pub id: String,
    pub driver: HarnessDriver,
    pub directory: String,
    pub state: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default, rename = "nativeID")]
    pub native_id: Option<String>,
    #[serde(default)]
    pub queued: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarnessSnapshot {
    pub providers: Vec<HarnessProvider>,
    pub runs: Vec<HarnessRun>,
}

/// Worker registration union supporting local slots, outbound K8s/NAT reverse tunnels, and direct HTTP workers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum WorkerRegistration {
    Local {
        id: String,
        kind: LocalKind,
        directories: Vec<String>,
        tags: Vec<String>,
    },
    Tunnel {
        id: String,
        kind: TunnelKind,
        #[serde(rename = "tokenEnv")]
        token_env: String,
        directories: Vec<String>,
        tags: Vec<String>,
    },
    Remote {
        id: String,
        url: String,
        #[serde(rename = "passwordEnv")]
        password_env: String,
        directories: Vec<String>,
        tags: Vec<String>,
        #[serde(default)]
        kind: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LocalKind {
    Local,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TunnelKind {
    Tunnel,
}

impl WorkerRegistration {
    pub fn id(&self) -> &str {
        match self {
            Self::Local { id, .. } | Self::Tunnel { id, .. } | Self::Remote { id, .. } => id,
        }
    }

    pub fn is_tunnel(&self) -> bool {
        matches!(self, Self::Tunnel { .. })
    }

    pub fn display_address(&self) -> String {
        match self {
            Self::Local { .. } => "local".to_owned(),
            Self::Tunnel { id, .. } => format!("tunnel://{id}"),
            Self::Remote { url, .. } => url.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerStatus {
    pub worker: WorkerRegistration,
    pub connection: String,
    #[serde(default)]
    pub platform: Option<String>,
    #[serde(default)]
    pub latency_ms: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerInvitation {
    pub id: String,
    pub tags: Vec<String>,
    pub code: String,
    pub expires_at: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerBatch {
    pub id: String,
    pub created_at: String,
    pub observing: bool,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkerSnapshot {
    pub available: bool,
    #[serde(default)]
    pub reason: Option<String>,
    pub workers: Vec<WorkerStatus>,
    pub batches: Vec<WorkerBatch>,
}

/// Pending interactive form (`question`, `ask_form`, `checkpoint`, or MCP elicitation).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormInfo {
    pub id: String,
    #[serde(rename = "sessionID")]
    pub session_id: String,
    pub title: String,
    #[serde(default)]
    pub metadata: BTreeMap<String, Value>,
    #[serde(default)]
    pub fields: Vec<Value>,
}

impl FormInfo {
    pub fn kind(&self) -> Option<&str> {
        self.metadata.get("kind").and_then(Value::as_str)
    }

    pub fn is_checkpoint(&self) -> bool {
        self.kind() == Some("checkpoint")
    }
}

/// Structured autonomous PR / code review report (`@opencode/schema/review`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewSeverity {
    Critical,
    High,
    Medium,
    Low,
    Info,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewVerdict {
    Approve,
    RequestChanges,
    Comment,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewFinding {
    pub severity: ReviewSeverity,
    pub file: String,
    #[serde(default)]
    pub line: Option<u32>,
    pub title: String,
    pub detail: String,
    #[serde(default)]
    pub suggestion: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewReport {
    pub target: String,
    pub verdict: ReviewVerdict,
    pub risk: ReviewSeverity,
    pub summary: String,
    pub findings: Vec<ReviewFinding>,
    #[serde(default)]
    pub tests_verified: Option<bool>,
}
