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
    pub metadata: Option<SessionMetadata>,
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

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionMetadata {
    #[serde(default, rename = "redcode.threadGroup")]
    pub group: Option<Value>,
}

impl SessionInfo {
    pub fn thread_group(&self) -> Option<&str> {
        self.metadata.as_ref()?.group.as_ref()?.as_str().map(str::trim).filter(|s| !s.is_empty())
    }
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
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum SessionMessage {
    User {
        id: String,
        text: String,
        #[serde(default)]
        attachments: Vec<PromptAttachment>,
        #[serde(default)]
        files: Vec<Value>,
        #[serde(default)]
        comments: Vec<Value>,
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
        #[serde(default)]
        error: Option<Value>,
        #[serde(default)]
        retry: Option<Value>,
        #[serde(default)]
        snapshot: Option<Value>,
    },
    System {
        id: String,
        text: String,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        metadata: Option<Value>,
    },
    Synthetic {
        id: String,
        text: String,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        metadata: Option<Value>,
    },
    Shell {
        id: String,
        command: String,
        #[serde(default)]
        status: Option<String>,
        #[serde(default)]
        exit: Option<f64>,
        #[serde(default)]
        output: Option<Value>,
    },
    AgentSwitched {
        id: String,
        #[serde(default)]
        agent: String,
        #[serde(default)]
        previous: Option<String>,
        #[serde(default)]
        time: Option<MessageTime>,
    },
    ModelSwitched {
        id: String,
        #[serde(default)]
        model: Option<ModelRef>,
        #[serde(default)]
        previous: Option<ModelRef>,
        #[serde(default)]
        time: Option<MessageTime>,
    },
    LocationSwitched {
        id: String,
        #[serde(default)]
        location: Option<Value>,
        #[serde(default)]
        subpath: Option<String>,
        #[serde(default)]
        time: Option<MessageTime>,
    },
    Skill {
        id: String,
        #[serde(default)]
        name: String,
        #[serde(default)]
        text: String,
        #[serde(default)]
        time: Option<MessageTime>,
    },
    Compaction {
        id: String,
        #[serde(default)]
        status: Option<String>,
        #[serde(default)]
        reason: Option<String>,
        #[serde(default)]
        summary: Option<String>,
        #[serde(default)]
        error: Option<Value>,
        #[serde(default)]
        time: Option<MessageTime>,
    },
    Idle {
        id: String,
        #[serde(default)]
        outcome: Option<String>,
        #[serde(default)]
        error: Option<Value>,
        #[serde(default)]
        time: Option<MessageTime>,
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
    #[serde(default)]
    pub metadata: BTreeMap<String, Value>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PermissionReply {
    Once,
    Always,
    Reject,
}

/// Supported external harness drivers (including generic ACP and Google Antigravity CLI runtimes).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HarnessDriver {
    Claude,
    Codex,
    Acp,
    Antigravity,
}

impl HarnessDriver {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Acp => "acp",
            Self::Antigravity => "antigravity",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessLimit {
    pub window: String,
    #[serde(default)]
    pub model: Option<String>,
    pub used: f64,
    #[serde(default)]
    pub resets_at: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessProvider {
    #[serde(default)]
    pub id: Option<String>,
    pub driver: HarnessDriver,
    #[serde(default)]
    pub label: Option<String>,
    pub executable: String,
    #[serde(default)]
    pub home: Option<String>,
    #[serde(default)]
    pub arguments: Vec<String>,
    pub installed: bool,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub authenticated: Option<bool>,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub limits: Vec<HarnessLimit>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessRun {
    pub id: String,
    pub driver: HarnessDriver,
    pub directory: String,
    pub state: String,
    #[serde(default)]
    pub host: Option<String>,
    #[serde(default)]
    pub effective_model: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default, rename = "nativeID")]
    pub native_id: Option<String>,
    #[serde(default)]
    pub queued: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessRunActivity {
    #[serde(rename = "runID")]
    pub run_id: String,
    #[serde(default, rename = "parentRunID")]
    pub parent_run_id: Option<String>,
    #[serde(default, rename = "parentSessionID")]
    pub parent_session_id: Option<String>,
    pub depth: usize,
    pub requests: usize,
    #[serde(default)]
    pub decision: Option<String>,
    #[serde(default)]
    pub descendant_decision: Option<String>,
    #[serde(default)]
    pub waiting_on_task: bool,
    pub active_tasks: usize,
    pub active_descendants: usize,
    pub working: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HarnessSnapshot {
    pub providers: Vec<HarnessProvider>,
    pub runs: Vec<HarnessRun>,
    #[serde(default)]
    pub activity: Vec<HarnessRunActivity>,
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
    pub report: Value,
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

/// Typed option inside a `string` or `multiselect` form field (including Decision Card metadata).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormOption {
    pub value: String,
    pub label: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub tradeoff: Option<String>,
    #[serde(default)]
    pub evidence: Option<String>,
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
        #[serde(default)]
        when: Option<Value>,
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
        #[serde(default)]
        when: Option<Value>,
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
        #[serde(default)]
        when: Option<Value>,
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
        #[serde(default)]
        when: Option<Value>,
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
        #[serde(default)]
        when: Option<Value>,
    },
    External {
        key: String,
        url: String,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        when: Option<Value>,
    },
    #[serde(other)]
    Other,
}

impl FormField {
    pub fn when(&self) -> Option<&Value> {
        match self {
            Self::String { when, .. }
            | Self::Number { when, .. }
            | Self::Integer { when, .. }
            | Self::Boolean { when, .. }
            | Self::Multiselect { when, .. }
            | Self::External { when, .. } => when.as_ref(),
            Self::Other => None,
        }
    }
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

// ---------- M2: Power Composer (Commands, Skills, Inbox Queue/Steer, Goals, Attachments) ----------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandInfo {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub template: Option<String>,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub subtask: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillInfo {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub location: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PromptDelivery {
    Steer,
    Queue,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptAttachment {
    pub path: String,
    pub name: String,
    #[serde(default)]
    pub mime: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxItem {
    pub id: String,
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
    #[serde(default)]
    pub delivery: Option<String>,
    #[serde(default)]
    pub created: Option<u64>,
    #[serde(default)]
    pub payload: Value,
}

impl InboxItem {
    pub fn preview_text(&self) -> String {
        self.payload["metadata"]["displayText"].as_str().filter(|s| !s.is_empty())
            .or_else(|| self.payload.get("text")
                .and_then(Value::as_str))
            .or_else(|| self.payload.get("summary").and_then(Value::as_str))
            .unwrap_or("(queued input)")
            .to_owned()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalState {
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub goal: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub iteration: Option<u32>,
    #[serde(default)]
    pub max_iterations: Option<u32>,
}

impl GoalState {
    /// The initial response and live updates share the same goal payload.
    pub fn decode(mut value: Value) -> Result<Option<Self>, serde_json::Error> {
        if value.is_null() {
            return Ok(None);
        }
        if let Some(fields) = value.as_object_mut() {
            if let Some(objective) = fields.remove("objective") {
                fields.insert("goal".into(), objective);
            }
            if let Some(reason) = fields.remove("reason") {
                fields.insert("summary".into(), reason);
            }
            if let Some(turns) = fields.remove("turns") {
                fields.insert("iteration".into(), turns["used"].clone());
                fields.insert("maxIterations".into(), turns["max"].clone());
            }
        }
        let mut goal: Self = serde_json::from_value(value)?;
        if let Some(status) = goal.status.as_deref() {
            goal.active = matches!(status, "active" | "waiting");
        }
        Ok(Some(goal))
    }
}

// ---------- M3: Right Workbench Core (PTY, FS Explorer, Artifacts) ----------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PtyInfo {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub pid: Option<u32>,
    #[serde(default)]
    pub exit_code: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PtyConnectToken {
    pub ticket: String,
    #[serde(default)]
    pub expires_at: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FsEntry {
    pub name: String,
    pub path: String,
    #[serde(default, rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub ignored: Option<bool>,
}

impl FsEntry {
    pub fn is_dir(&self) -> bool {
        self.kind == "directory" || self.kind == "dir"
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactInfo {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub created: Option<u64>,
}

// ---------- M4: Right Workbench Advanced (Execution, Monitors, VCS, Creator, Design, Import, Pairing) ----------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcsInfo {
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub remote: Option<String>,
    #[serde(default)]
    pub dirty: Option<bool>,
    #[serde(default)]
    pub ahead: Option<u32>,
    #[serde(default)]
    pub behind: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatorComponentInfo {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatorPluginInfo {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub enabled: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignInfo {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub revision_count: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForeignSourceInfo {
    pub id: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub path: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForeignSessionInfo {
    pub id: String,
    pub source: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub directory: Option<String>,
    #[serde(default)]
    pub updated: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteAccessInfo {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub active_codes: Vec<Value>,
}

// ---------- M6: Agents Central (Automations, Stats, Worktrees, Environments, Resources, Memory) ----------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationInfo {
    pub id: String,
    #[serde(default, rename = "sessionID")]
    pub session_id: Option<String>,
    #[serde(default, alias="title")]
    pub name: Option<String>,
    #[serde(default, deserialize_with="automation_schedule")]
    pub schedule: Option<String>,
    #[serde(default)]
    pub prompt: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub enabled: Option<bool>,
}

fn automation_schedule<'de,D:serde::Deserializer<'de>>(input:D)->Result<Option<String>,D::Error>{
    let raw=Value::deserialize(input)?;
    Ok(match &raw {
        Value::String(s)=>Some(s.clone()),
        Value::Object(_)=>Some(crate::agents_operations::schedule_label(&serde_json::json!({"schedule":raw}))),
        _=>None,
    })
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeInfo {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(alias = "directory")]
    pub path: String,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub head: Option<String>,
    #[serde(default)]
    pub primary: Option<bool>,
    #[serde(default)]
    pub dirty: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryCaptureInfo {
    pub id: String,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub created: Option<u64>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
}

// ---------- M7: Settings (Providers, MCP, Projects, Saved Permissions, Credentials, LSP, System) ----------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInfo {
    pub id: String,
    #[serde(default, rename = "integrationID")]
    pub integration_id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub connected: Option<bool>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub catalog: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServerInfo {
    pub name: String,
    #[serde(default)]
    pub status: Value,
    #[serde(default)]
    pub transport: Option<String>,
    #[serde(default)]
    pub command: Option<Vec<String>>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub tools_count: Option<usize>,
}

impl McpServerInfo {
    pub fn status_label(&self) -> String {
        if let Some(s) = self.status.as_str() {
            return s.to_owned();
        }
        if let Some(s) = self.status.get("status").and_then(Value::as_str) {
            return s.to_owned();
        }
        if let Some(s) = self.status.get("type").and_then(Value::as_str) {
            return s.to_owned();
        }
        "unknown".into()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpToolInfo {
    pub name: String,
    #[serde(default)]
    pub server: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedPermissionInfo {
    pub id: String,
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub resource: Option<String>,
    #[serde(default)]
    pub effect: Option<String>,
    #[serde(default)]
    pub scope: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, alias = "canonical")]
    pub worktree: Option<String>,
    #[serde(default)]
    pub directory: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CredentialInfo {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub integration_id: Option<String>,
    #[serde(default)]
    pub active: Option<bool>,
}

// ---------- Waves 1–5 Deep Parity Models ----------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchInfo {
    pub name: String,
    #[serde(default)]
    pub current: bool,
    #[serde(default)]
    pub remote: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceInfo {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub hidden: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntelligenceStatus {
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub effective_mode: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub principal: Option<Value>,
    #[serde(default)]
    pub fast: Option<Value>,
    #[serde(default)]
    pub evaluator: Option<Value>,
    #[serde(default)]
    pub latest_evaluation: Option<Value>,
    #[serde(default)]
    pub raw: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookInfo {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub event: Option<String>,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub trusted: bool,
    #[serde(default)]
    pub source: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebSearchProviderInfo {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginInfo {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub outdated: bool,
    #[serde(default)]
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn deserializes_expanded_session_message_variants_and_optional_fields() {
        let msgs: Vec<SessionMessage> = serde_json::from_value(json!([
            {
                "id": "msg_1",
                "type": "agent-switched",
                "agent": "plan",
                "previous": "build",
                "time": { "created": 1000 }
            },
            {
                "id": "msg_2",
                "type": "model-switched",
                "model": { "providerID": "openai", "id": "gpt-5.4", "variant": "high" },
                "previous": { "providerID": "anthropic", "id": "claude-sonnet-4" },
                "time": { "created": 1001 }
            },
            {
                "id": "msg_3",
                "type": "location-switched",
                "location": { "directory": "/repo/wt-1" },
                "subpath": "apps/desktop-gpui",
                "time": { "created": 1002 }
            },
            {
                "id": "msg_4",
                "type": "skill",
                "name": "review-pr",
                "text": "Review checklist loaded.",
                "time": { "created": 1003 }
            },
            {
                "id": "msg_5",
                "type": "compaction",
                "status": "completed",
                "reason": "auto",
                "summary": "Condensed 42 messages.",
                "time": { "created": 1004 }
            },
            {
                "id": "msg_6",
                "type": "idle",
                "outcome": "failed",
                "error": { "message": "Rate limit exceeded" },
                "time": { "created": 1005 }
            },
            {
                "id": "msg_7",
                "type": "assistant",
                "agent": "build",
                "error": { "message": "Timeout" },
                "retry": { "attempt": 2, "at": 2000 },
                "snapshot": { "start": "snap_1", "end": "snap_2" },
                "content": []
            },
            {
                "id": "msg_8",
                "type": "shell",
                "command": "cargo test",
                "status": "exited",
                "exit": 0,
                "output": { "stdout": "ok" }
            },
            {
                "id": "msg_9",
                "type": "system",
                "text": "Loaded instructions",
                "metadata": { "source": "AGENTS.md" }
            },
            {
                "id": "msg_10",
                "type": "synthetic",
                "text": "Continue working",
                "metadata": { "internal": true }
            }
        ]))
        .expect("decode expanded SessionMessage variants");

        assert_eq!(msgs.len(), 10);
        assert!(matches!(
            &msgs[0],
            SessionMessage::AgentSwitched { agent, previous, .. }
            if agent == "plan" && previous.as_deref() == Some("build")
        ));
        assert!(matches!(
            &msgs[1],
            SessionMessage::ModelSwitched { model: Some(m), previous: Some(_), .. }
            if m.model_id.as_deref() == Some("gpt-5.4")
        ));
        assert!(matches!(
            &msgs[2],
            SessionMessage::LocationSwitched { location: Some(_), subpath, .. }
            if subpath.as_deref() == Some("apps/desktop-gpui")
        ));
        assert!(matches!(
            &msgs[3],
            SessionMessage::Skill { name, text, .. }
            if name == "review-pr" && text == "Review checklist loaded."
        ));
        assert!(matches!(
            &msgs[4],
            SessionMessage::Compaction { status, reason, summary, .. }
            if status.as_deref() == Some("completed")
                && reason.as_deref() == Some("auto")
                && summary.as_deref() == Some("Condensed 42 messages.")
        ));
        assert!(matches!(
            &msgs[5],
            SessionMessage::Idle { outcome, error: Some(_), .. }
            if outcome.as_deref() == Some("failed")
        ));
        assert!(matches!(
            &msgs[6],
            SessionMessage::Assistant { error: Some(_), retry: Some(_), snapshot: Some(_), .. }
        ));
        assert!(matches!(
            &msgs[7],
            SessionMessage::Shell { exit: Some(code), output: Some(_), .. }
            if code.abs() < f64::EPSILON
        ));
        assert!(matches!(
            &msgs[8],
            SessionMessage::System { metadata: Some(_), .. }
        ));
        assert!(matches!(
            &msgs[9],
            SessionMessage::Synthetic { metadata: Some(_), .. }
        ));
    }
}
