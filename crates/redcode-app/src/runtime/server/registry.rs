//! Types-first declarations and pure helpers from `packages/app/src/runtime/server/registry.tsx`.

use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase, ServerKey};
use serde::{Deserialize, Serialize};

pub type ServerConnectionKey = ServerKey;

pub const RECENTLY_CLOSED_DISPLAY_LIMIT: usize = 5;

pub fn normalize_server_url(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    let with_protocol = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("http://{trimmed}")
    };
    Some(with_protocol.trim_end_matches('/').to_string())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerSidecar {
    pub variant: String,
    pub http: ServerHttpBase,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerExtension {
    pub key: String,
    pub extension: String,
    pub state: String,
    pub connecting: bool,
    pub authentication_required: bool,
    pub managed: bool,
    pub http: ServerHttpBase,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ServerConnectionAny {
    Http(ServerHttp),
    Sidecar(ServerSidecar),
    Extension(ServerExtension),
}

impl ServerConnectionAny {
    pub fn http(&self) -> &ServerHttpBase {
        match self {
            Self::Http(s) => &s.http,
            Self::Sidecar(s) => &s.http,
            Self::Extension(s) => &s.http,
        }
    }

    pub fn display_name(&self) -> Option<&str> {
        match self {
            Self::Http(s) => s.display_name.as_deref(),
            Self::Sidecar(s) => s.display_name.as_deref(),
            Self::Extension(s) => s.display_name.as_deref(),
        }
    }
}

pub fn server_name(conn: Option<&ServerConnectionAny>, ignore_display_name: bool) -> String {
    let Some(conn) = conn else {
        return String::new();
    };
    if !ignore_display_name
        && let Some(name) = conn.display_name()
        && !name.is_empty()
    {
        return name.to_string();
    }
    let url = conn.http().url.as_str();
    let without_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    without_scheme.trim_end_matches('/').to_string()
}

fn is_local_host(url: &str) -> bool {
    let without_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let host = without_scheme.split(':').next().unwrap_or("");
    host == "localhost" || host == "127.0.0.1"
}

pub struct ServerConnection;

impl ServerConnection {
    pub fn key(conn: &ServerConnectionAny) -> ServerKey {
        match conn {
            ServerConnectionAny::Http(s) => ServerKey::make(s.http.url.clone()),
            ServerConnectionAny::Sidecar(_) => ServerKey::make("sidecar"),
            ServerConnectionAny::Extension(s) => ServerKey::make(s.key.clone()),
        }
    }

    pub fn key_http(conn: &ServerHttp) -> ServerKey {
        ServerKey::make(conn.http.url.clone())
    }

    pub fn builtin(conn: &ServerConnectionAny) -> bool {
        matches!(conn, ServerConnectionAny::Sidecar(s) if s.variant == "base")
    }

    pub fn local(conn: Option<&ServerConnectionAny>) -> bool {
        let Some(conn) = conn else {
            return false;
        };
        Self::builtin(conn)
            || matches!(conn, ServerConnectionAny::Http(s) if is_local_host(&s.http.url))
    }
}
