//! 1:1 port of `packages/app/src/runtime/server/scope.ts`.

use crate::runtime::server::persistence::ServerKey;
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::fmt;

const SEPARATOR: char = '\0';

fn fragment(label: &str, value: &str) -> Result<String> {
    if value.contains(SEPARATOR) {
        bail!("{label} cannot contain null bytes");
    }
    Ok(value.to_owned())
}

fn compose(scope: &ServerScope, parts: &[&str]) -> Result<String> {
    let mut all = Vec::with_capacity(parts.len() + 1);
    all.push(fragment("Server scope", scope.as_str())?);
    for &part in parts {
        all.push(fragment("Scoped key part", part)?);
    }
    Ok(all.join("\0"))
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ServerScope(String);

impl ServerScope {
    pub const LOCAL: &'static str = "local";

    pub fn local() -> Self {
        Self(Self::LOCAL.to_owned())
    }

    pub fn make(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn from_server_key(
        key: &ServerKey,
        canonical_local_server: Option<&ServerKey>,
    ) -> Result<Self> {
        let raw = if key.as_str() == "sidecar"
            || canonical_local_server.is_some_and(|c| c == key)
        {
            Self::LOCAL
        } else {
            key.as_str()
        };
        Ok(Self(fragment("Server scope", raw)?))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ServerScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SessionRouteKey(String);

impl SessionRouteKey {
    pub fn from_route(dir: Option<&str>, session_id: Option<&str>) -> Result<Self> {
        let base = dir.unwrap_or("");
        let raw = match session_id.filter(|s| !s.is_empty()) {
            Some(id) => format!("{base}/{id}"),
            None => base.to_owned(),
        };
        Ok(Self(fragment("Session route", &raw)?))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SessionRouteKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SessionStateKey(String);

impl SessionStateKey {
    pub fn is(key: &str) -> bool {
        key.contains(SEPARATOR)
    }

    pub fn from(scope: &ServerScope, route: &SessionRouteKey) -> Result<Self> {
        Ok(Self(compose(scope, &[route.as_str()])?))
    }

    pub fn route(key: &str) -> Result<SessionRouteKey> {
        let Some(split) = key.rfind(SEPARATOR) else {
            bail!("Session state key must include server scope");
        };
        Ok(SessionRouteKey(fragment("Session route", &key[split + 1..])?))
    }

    pub fn scope(key: &str) -> Result<ServerScope> {
        let Some(split) = key.find(SEPARATOR) else {
            bail!("Session state key must include server scope");
        };
        Ok(ServerScope(fragment("Stored server scope", &key[..split])?))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SessionStateKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ScopedKey(String);

impl ScopedKey {
    pub fn from(scope: &ServerScope, parts: &[&str]) -> Result<Self> {
        Ok(Self(compose(scope, parts)?))
    }

    pub fn prefix(scope: &ServerScope, parts: &[&str]) -> Result<String> {
        Ok(format!("{}\0", Self::from(scope, parts)?))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ScopedKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_scope_maps_sidecar_loopback_and_canonical_web_server() {
        assert_eq!(
            ServerScope::from_server_key(&ServerKey::make("sidecar"), None)
                .unwrap()
                .as_str(),
            "local"
        );
        assert_eq!(
            ServerScope::from_server_key(&ServerKey::make("http://localhost:4096"), None)
                .unwrap()
                .as_str(),
            "http://localhost:4096"
        );
        assert_eq!(
            ServerScope::from_server_key(
                &ServerKey::make("http://localhost:4096"),
                Some(&ServerKey::make("http://localhost:4096"))
            )
            .unwrap()
            .as_str(),
            "local"
        );
    }

    #[test]
    fn session_state_key_combines_scope_with_route_and_extracts_route() {
        let route = SessionRouteKey::from_route(Some("cmVwbw"), Some("session-1")).unwrap();
        let local = SessionStateKey::from(&ServerScope::local(), &route).unwrap();
        let windows =
            SessionStateKey::from(&ServerScope::make("https://windows.example"), &route).unwrap();
        let debian =
            SessionStateKey::from(&ServerScope::make("https://debian.example"), &route).unwrap();

        assert_eq!(local.as_str(), "local\0cmVwbw/session-1");
        assert_eq!(
            windows.as_str(),
            "https://windows.example\0cmVwbw/session-1"
        );
        assert_ne!(debian, windows);
        assert_eq!(
            SessionStateKey::route("local\0cmVwbw/session-1")
                .unwrap()
                .as_str(),
            "cmVwbw/session-1"
        );
        assert_eq!(
            SessionStateKey::route("https://debian.example\0cmVwbw/session-1")
                .unwrap()
                .as_str(),
            "cmVwbw/session-1"
        );
    }

    #[test]
    fn rejects_unscoped_state_keys() {
        assert!(!SessionStateKey::is("cmVwbw/session-1"));
        assert!(SessionStateKey::is("local\0cmVwbw/session-1"));
        assert_eq!(
            SessionStateKey::route("cmVwbw/session-1")
                .unwrap_err()
                .to_string(),
            "Session state key must include server scope"
        );
        assert_eq!(
            SessionStateKey::scope("cmVwbw/session-1")
                .unwrap_err()
                .to_string(),
            "Session state key must include server scope"
        );
    }

    #[test]
    fn rejects_invalid_identity_fragments() {
        assert_eq!(
            ScopedKey::from(&ServerScope::local(), &["bad\0directory"])
                .unwrap_err()
                .to_string(),
            "Scoped key part cannot contain null bytes"
        );
    }
}
