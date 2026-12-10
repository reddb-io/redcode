//! Types-first declarations from `packages/app/src/runtime/extension/servers.tsx`.

use crate::runtime::server::persistence::ServerHttpBase;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ServerEntryState {
    Ready,
    Starting,
    Stopped,
    Auth,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerEntry {
    pub id: String,
    pub name: String,
    pub state: ServerEntryState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub listed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http: Option<ServerHttpBase>,
}

/// A server an extension contributes. `key` is `${extension}:${entry.id}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionServer {
    pub key: String,
    pub extension: String,
    pub entry: ServerEntry,
}
