//! 1:1 port of `packages/gui-extensions/src/wsl/contract.ts`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WslServerConfig {
    pub id: String,
    pub distro: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum WslServerRuntime {
    Starting,
    Ready {
        url: String,
        password: Option<String>,
    },
    Failed {
        message: String,
    },
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum WslJob {
    Runtime {
        #[serde(rename = "startedAt")]
        started_at: u64,
    },
    Distros {
        #[serde(rename = "startedAt")]
        started_at: u64,
    },
    InstallWsl {
        #[serde(rename = "startedAt")]
        started_at: u64,
    },
    InstallDistro {
        distro: String,
        #[serde(rename = "startedAt")]
        started_at: u64,
    },
    ProbeAddable {
        distros: Vec<String>,
        #[serde(rename = "startedAt")]
        started_at: u64,
    },
    InstallOpencode {
        distro: String,
        #[serde(rename = "startedAt")]
        started_at: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WslRuntimeCheck {
    pub available: bool,
    pub version: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WslInstalledDistro {
    pub name: String,
    pub version: Option<i32>,
    pub is_default: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WslOnlineDistro {
    pub name: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WslDistroProbe {
    pub name: String,
    pub can_execute: bool,
    pub has_bash: bool,
    pub has_curl: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WslOpencodeCheck {
    pub distro: String,
    pub resolved_path: Option<String>,
    pub version: Option<String>,
    pub expected_version: Option<String>,
    pub matches_desktop: Option<bool>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WslServerItem {
    pub config: WslServerConfig,
    pub runtime: WslServerRuntime,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WslServersState {
    pub runtime: Option<WslRuntimeCheck>,
    pub installed: Vec<WslInstalledDistro>,
    pub online: Vec<WslOnlineDistro>,
    pub distro_probes: BTreeMap<String, WslDistroProbe>,
    pub opencode_checks: BTreeMap<String, WslOpencodeCheck>,
    pub pending_restart: bool,
    pub servers: Vec<WslServerItem>,
    pub job: Option<WslJob>,
}

/// IPC contract identifier matching `Wsl` in `packages/gui-extensions/src/wsl/contract.ts`.
pub const WSL_IPC_ID: &str = "wsl";
