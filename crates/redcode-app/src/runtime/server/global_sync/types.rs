//! 1:1 port of `packages/app/src/runtime/server/global-sync/types.ts`.

pub use crate::runtime::server::persistence::{IconState, ProjectMeta, ProjectState};
use crate::runtime::server::types::{
    Agent, Config, LspStatus, Path, ProviderListResponse, VcsInfo,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

pub const MAX_DIR_STORES: usize = 30;
pub const DIR_IDLE_TTL_MS: u64 = 20 * 60 * 1000;
pub const SESSION_RECENT_WINDOW: u64 = 4 * 60 * 60 * 1000;
pub const SESSION_RECENT_LIMIT: usize = 50;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SyncStatus {
    #[default]
    Loading,
    Partial,
    Complete,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub status: SyncStatus,
    pub agent: Vec<Agent>,
    pub command: Vec<Value>,
    pub reference: Vec<Value>,
    pub project: String,
    #[serde(rename = "projectMeta", skip_serializing_if = "Option::is_none")]
    pub project_meta: Option<ProjectMeta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub provider_ready: bool,
    pub provider: ProviderListResponse,
    pub config: Config,
    pub path: Path,
    pub mcp_ready: bool,
    pub mcp: BTreeMap<String, Value>,
    pub mcp_resource: BTreeMap<String, Value>,
    pub lsp_ready: bool,
    pub lsp: Vec<LspStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vcs: Option<VcsInfo>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MetaCache {
    pub store: ProjectState,
    pub ready: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IconCache {
    pub store: IconState,
    pub ready: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChildOptions {
    pub bootstrap: Option<bool>,
    pub mcp: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DirState {
    pub last_access_at: u64,
}

#[derive(Clone, Debug, Default)]
pub struct EvictPlan {
    pub stores: Vec<String>,
    pub state: HashMap<String, DirState>,
    pub pins: HashSet<String>,
    pub max: usize,
    pub ttl: u64,
    pub now: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DisposeCheck {
    pub directory: String,
    pub has_store: bool,
    pub pinned: bool,
    pub booting: bool,
    pub loading_sessions: bool,
}
