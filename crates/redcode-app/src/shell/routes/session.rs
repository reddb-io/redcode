//! 1:1 port of `packages/app/src/shell/routes/session.ts`.

use crate::runtime::persistence::base64::decode64;
use crate::runtime::server::persistence::ServerKey;
use crate::util::encode::base64_encode;
use anyhow::{Result, bail};
use std::collections::HashSet;

pub fn session_href(server: &ServerKey, session_id: &str) -> String {
    format!("/server/{}/session/{session_id}", base64_encode(server.as_str()))
}

pub fn require_server_key(segment: Option<&str>) -> Result<ServerKey> {
    let Some(seg) = segment else {
        bail!("Invalid server route");
    };
    let Some(key) = decode64(Some(seg)).filter(|k| !k.is_empty()) else {
        bail!("Invalid server route");
    };
    if base64_encode(&key) != seg {
        bail!("Invalid server route");
    }
    Ok(ServerKey::make(key))
}

pub trait SessionParent {
    fn id(&self) -> &str;
    fn parent_id(&self) -> Option<&str>;
}

pub fn root_session<T, F>(session: T, mut get: F) -> Result<T>
where
    T: SessionParent,
    F: FnMut(&str) -> Result<T>,
{
    let mut seen = HashSet::from([session.id().to_owned()]);
    let mut current = session;

    while let Some(parent_id) = current.parent_id().map(str::to_owned) {
        if !seen.insert(parent_id.clone()) {
            bail!("Session parent cycle: {parent_id}");
        }
        current = get(&parent_id)?;
    }

    Ok(current)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Node {
        id: &'static str,
        parent_id: Option<&'static str>,
    }

    impl SessionParent for Node {
        fn id(&self) -> &str {
            self.id
        }
        fn parent_id(&self) -> Option<&str> {
            self.parent_id
        }
    }

    #[test]
    fn builds_and_decodes_server_keyed_session_route() {
        let server = ServerKey::make("https://example.com:4096");
        let href = session_href(&server, "session-1");
        assert_eq!(href, "/server/aHR0cHM6Ly9leGFtcGxlLmNvbTo0MDk2/session/session-1");
        let segment = href.split('/').nth(2);
        assert_eq!(require_server_key(segment).unwrap(), server);
    }

    #[test]
    fn rejects_malformed_server_keys() {
        assert_eq!(
            require_server_key(Some("not-base64"))
                .unwrap_err()
                .to_string(),
            "Invalid server route"
        );
    }

    #[test]
    fn resolves_root_session() {
        let sessions = HashMap::from([
            (
                "child",
                Node {
                    id: "child",
                    parent_id: Some("parent"),
                },
            ),
            (
                "parent",
                Node {
                    id: "parent",
                    parent_id: Some("root"),
                },
            ),
            (
                "root",
                Node {
                    id: "root",
                    parent_id: None,
                },
            ),
        ]);

        let resolved = root_session(sessions["child"].clone(), |id| {
            sessions
                .get(id)
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("Missing session: {id}"))
        })
        .unwrap();
        assert_eq!(resolved, sessions["root"]);
    }

    #[test]
    fn rejects_parent_cycle() {
        let sessions = HashMap::from([
            (
                "child",
                Node {
                    id: "child",
                    parent_id: Some("parent"),
                },
            ),
            (
                "parent",
                Node {
                    id: "parent",
                    parent_id: Some("child"),
                },
            ),
        ]);

        let err = root_session(sessions["child"].clone(), |id| Ok(sessions[id].clone()))
            .unwrap_err();
        assert_eq!(err.to_string(), "Session parent cycle: child");
    }
}
