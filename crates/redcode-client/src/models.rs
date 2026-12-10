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

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelRef {
    #[serde(default, rename = "providerID")]
    pub provider_id: Option<String>,
    #[serde(default, rename = "id", alias = "modelID")]
    pub model_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
}

impl ModelRef {
    pub fn new(
        provider_id: impl Into<String>,
        model_id: impl Into<String>,
        variant: Option<String>,
    ) -> Self {
        Self {
            provider_id: Some(provider_id.into()),
            model_id: Some(model_id.into()),
            variant,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TokenCache {
    #[serde(default)]
    pub read: f64,
    #[serde(default)]
    pub write: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TokenUsage {
    #[serde(default)]
    pub input: f64,
    #[serde(default)]
    pub output: f64,
    #[serde(default)]
    pub reasoning: f64,
    #[serde(default)]
    pub cache: TokenCache,
}

impl TokenUsage {
    pub fn total(&self) -> f64 {
        self.input + self.output + self.reasoning + self.cache.read + self.cache.write
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTime {
    #[serde(default)]
    pub created: Option<u64>,
    #[serde(default)]
    pub updated: Option<u64>,
    #[serde(default)]
    pub idle: Option<u64>,
    #[serde(default)]
    pub viewed: Option<u64>,
    #[serde(default)]
    pub archived: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionShareInfo {
    pub url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageTime {
    #[serde(default)]
    pub created: Option<u64>,
    #[serde(default)]
    pub completed: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    pub location: SessionLocation,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub model: Option<ModelRef>,
    #[serde(default)]
    pub cost: Option<f64>,
    #[serde(default)]
    pub tokens: Option<TokenUsage>,
    #[serde(default)]
    pub outcome: Option<String>,
    #[serde(default)]
    pub time: Option<SessionTime>,
    #[serde(default)]
    pub share: Option<SessionShareInfo>,
    #[serde(default, rename = "parentID")]
    pub parent_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveSessionInfo {
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentInfo {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub model: Option<ModelRef>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelVariant {
    pub id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelLimit {
    #[serde(default)]
    pub context: u64,
    #[serde(default)]
    pub input: Option<u64>,
    #[serde(default)]
    pub output: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: String,
    #[serde(default, rename = "modelID")]
    pub model_id: Option<String>,
    #[serde(rename = "providerID")]
    pub provider_id: String,
    pub name: String,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub variants: Vec<ModelVariant>,
    #[serde(default, rename = "reasoningVariantIDs")]
    pub reasoning_variant_ids: Vec<String>,
    #[serde(default)]
    pub limit: ModelLimit,
}

impl ModelInfo {
    pub fn variant_ids(&self) -> Vec<String> {
        if !self.reasoning_variant_ids.is_empty() {
            return self.reasoning_variant_ids.clone();
        }
        self.variants.iter().map(|v| v.id.clone()).collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TodoInfo {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    pub content: String,
    pub status: String,
    pub priority: String,
    #[serde(default)]
    pub phase: Option<String>,
    #[serde(default)]
    pub dependencies: Vec<String>,
    #[serde(default, rename = "parentID")]
    pub parent_id: Option<String>,
}

impl TodoInfo {
    pub fn display_label(&self) -> &str {
        self.title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| self.content.lines().next().unwrap_or(&self.content))
    }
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
        model: Option<ModelRef>,
        #[serde(default)]
        cost: Option<f64>,
        #[serde(default)]
        time: Option<MessageTime>,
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

/// Typed option inside a `string` or `multiselect` form field.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormOption {
    pub value: String,
    pub label: String,
    #[serde(default)]
    pub description: Option<String>,
}

/// Typed interactive field matching `@opencode/schema/form` (`Form.Field`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum FormField {
    String {
        key: String,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        required: Option<bool>,
        #[serde(default)]
        placeholder: Option<String>,
        #[serde(default)]
        default: Option<String>,
        #[serde(default)]
        options: Option<Vec<FormOption>>,
        #[serde(default)]
        custom: Option<bool>,
    },
    Number {
        key: String,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        required: Option<bool>,
        #[serde(default)]
        default: Option<f64>,
    },
    Integer {
        key: String,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        required: Option<bool>,
        #[serde(default)]
        default: Option<i64>,
    },
    Boolean {
        key: String,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        required: Option<bool>,
        #[serde(default)]
        default: Option<bool>,
    },
    Multiselect {
        key: String,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        required: Option<bool>,
        #[serde(default)]
        options: Vec<FormOption>,
        #[serde(default)]
        custom: Option<bool>,
        #[serde(default)]
        default: Option<Vec<String>>,
    },
    External {
        key: String,
        url: String,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        description: Option<String>,
    },
    #[serde(other)]
    Other,
}

impl FormField {
    pub fn key(&self) -> Option<&str> {
        match self {
            Self::String { key, .. }
            | Self::Number { key, .. }
            | Self::Integer { key, .. }
            | Self::Boolean { key, .. }
            | Self::Multiselect { key, .. }
            | Self::External { key, .. } => Some(key.as_str()),
            Self::Other => None,
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Self::String { title, key, .. }
            | Self::Number { title, key, .. }
            | Self::Integer { title, key, .. }
            | Self::Boolean { title, key, .. }
            | Self::Multiselect { title, key, .. }
            | Self::External { title, key, .. } => title.as_deref().unwrap_or(key.as_str()),
            Self::Other => "Field",
        }
    }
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
    pub fields: Vec<FormField>,
}

impl FormInfo {
    pub fn kind(&self) -> Option<&str> {
        self.metadata.get("kind").and_then(Value::as_str)
    }

    pub fn is_checkpoint(&self) -> bool {
        self.kind() == Some("checkpoint")
    }
}

/// Per-file diff entry returned by `GET /api/session/:sessionID/diff`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDiffInfo {
    pub file: String,
    pub patch: String,
    pub additions: u32,
    pub deletions: u32,
    pub status: String,
}

/// Server-side shell command execution returned by `/api/shell`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShellInfo {
    pub id: String,
    pub status: String,
    pub command: String,
    pub cwd: String,
    #[serde(default)]
    pub shell: Option<String>,
    #[serde(default)]
    pub exit: Option<i32>,
}

/// Paged combined stdout/stderr returned by `GET /api/shell/:id/output`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellOutput {
    pub output: String,
    pub cursor: u64,
    pub size: u64,
    pub truncated: bool,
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
