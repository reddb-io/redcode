//! Local daemon discovery (`service.json`) and authentication helpers.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Contents of the local Redcode / OpenCode service registration file (`service.json`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceRegistration {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    pub url: String,
    pub pid: u32,
    #[serde(default)]
    pub password: Option<String>,
}

/// Resolved server connection endpoint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub url: String,
    pub username: String,
    pub password: Option<String>,
}

impl Endpoint {
    pub fn new(url: impl Into<String>, password: Option<String>) -> Self {
        Self {
            url: normalize_client_url(&url.into()),
            username: "opencode".to_owned(),
            password,
        }
    }

    pub fn from_registration(reg: &ServiceRegistration) -> Self {
        Self::new(reg.url.clone(), reg.password.clone())
    }

    /// Returns the HTTP `Authorization` header value when password auth is configured.
    pub fn authorization_header(&self) -> Option<String> {
        let password = self.password.as_deref()?;
        let token = STANDARD.encode(format!("{}:{password}", self.username));
        Some(format!("Basic {token}"))
    }
}

/// Normalizes server bind wildcards (`0.0.0.0`, `[::]`) into loopback addresses so Windows /
/// cross-platform HTTP clients can dial services advertised as `http://0.0.0.0:35555`.
pub fn normalize_client_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if let Some(rest) = trimmed.strip_prefix("http://0.0.0.0") {
        return format!("http://127.0.0.1{rest}");
    }
    if let Some(rest) = trimmed.strip_prefix("https://0.0.0.0") {
        return format!("https://127.0.0.1{rest}");
    }
    if let Some(rest) = trimmed.strip_prefix("http://[::]") {
        return format!("http://[::1]{rest}");
    }
    if let Some(rest) = trimmed.strip_prefix("https://[::]") {
        return format!("https://[::1]{rest}");
    }
    trimmed.to_owned()
}

/// Candidate registration file locations checked when discovering the managed background daemon.
pub fn default_service_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(explicit) = std::env::var("REDCODE_SERVICE_FILE")
        && !explicit.trim().is_empty()
    {
        paths.push(PathBuf::from(explicit));
    }
    if let Some(home) = home_dir() {
        let name = if std::env::var("REDCODE_DESKTOP_SERVER_CHANNEL").as_deref() == Ok("local") {
            "service-local.json"
        } else {
            "service.json"
        };
        let base = home.join(".red").join("code");
        paths.push(base.join("state").join(name));
        paths.push(base.join(name));
    }
    paths
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("REDCODE_TEST_HOME").filter(|s| !s.is_empty())
        .or_else(|| std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }))
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

/// Reads and decodes a single `service.json` registration file.
pub fn read_service_file(path: &Path) -> Result<ServiceRegistration, std::io::Error> {
    let raw = std::fs::read_to_string(path)?;
    serde_json::from_str(&raw)
        .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))
}

/// Discovers the first readable local service registration file from [`default_service_paths`].
pub fn discover_local_service() -> Option<(PathBuf, ServiceRegistration)> {
    for path in default_service_paths() {
        if let Ok(reg) = read_service_file(&path) {
            return Some((path, reg));
        }
    }
    None
}
