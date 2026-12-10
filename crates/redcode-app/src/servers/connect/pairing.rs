//! 1:1 port of `packages/app/src/servers/connect/pairing.ts`.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use url::Url;

fn normalize_server_url(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    let with_protocol = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_owned()
    } else {
        format!("http://{trimmed}")
    };
    Some(with_protocol.trim_end_matches('/').to_owned())
}

fn is_valid_code(code: &str) -> bool {
    !code.is_empty()
        && code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn server_address(value: &str) -> Option<String> {
    if value.contains("://") {
        let trimmed = value.trim();
        if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
            return None;
        }
    }
    let normalized = normalize_server_url(value)?;
    let url = Url::parse(&normalized).ok()?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return None;
    }
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some_and(|q| !q.is_empty())
        || url.fragment().is_some_and(|f| !f.is_empty())
    {
        return None;
    }
    Some(normalized)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingLink {
    pub urls: Vec<String>,
    pub code: String,
}

#[derive(Deserialize)]
struct QrPayload {
    code: String,
    urls: Vec<String>,
}

/// `opencode pair` prints links carrying a single-use code that the server exchanges for a session token.
/// Its QR code carries the same code with every reachable server address as `{"code","urls"}` JSON.
pub fn pairing_link(value: &str) -> Option<PairingLink> {
    let trimmed = value.trim();

    if trimmed.starts_with('{') {
        let payload: QrPayload = serde_json::from_str(trimmed).ok()?;
        if !is_valid_code(&payload.code) {
            return None;
        }
        let mut seen = HashSet::new();
        let mut urls = Vec::new();
        for raw in payload.urls {
            if !seen.insert(raw.clone()) {
                continue;
            }
            let addr = server_address(&raw)?;
            urls.push(addr);
        }
        if urls.is_empty() {
            return None;
        }
        return Some(PairingLink {
            urls,
            code: payload.code,
        });
    }

    let url = Url::parse(trimmed).ok()?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return None;
    }
    let rest = url.path().strip_prefix("/auth/connect/")?;
    if rest.is_empty() || rest.contains('/') || !is_valid_code(rest) {
        return None;
    }
    let address = server_address(&url.origin().ascii_serialization())?;
    Some(PairingLink {
        urls: vec![address],
        code: rest.to_owned(),
    })
}

/// A server address typed where a pairing link was expected: a host with no path, so a bare code or
/// a cut-off link is not mistaken for a server. Paths stay allowed in the password form, where
/// servers behind a proxy prefix live.
pub fn bare_server_address(value: &str) -> Option<String> {
    let address = server_address(value)?;
    let url = Url::parse(&address).ok()?;
    if url.path() != "/" {
        return None;
    }
    let hostname = url.host_str().unwrap_or("");
    if hostname != "localhost"
        && !hostname.contains('.')
        && !hostname.starts_with('[')
        && url.port().is_none()
    {
        return None;
    }
    Some(address)
}

/// Servers before one-time links paired with `/connect#<credentials>` or `/connect?data=<credentials>`.
pub fn legacy_pairing_link(value: &str) -> bool {
    let Ok(url) = Url::parse(value.trim()) else {
        return false;
    };
    if url.scheme() != "http" && url.scheme() != "https" {
        return false;
    }
    url.path() == "/connect"
        && (url.fragment().is_some_and(|f| !f.is_empty())
            || url.query_pairs().any(|(k, _)| k == "data"))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pairing {
    pub url: String,
    pub password: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Redeemed {
    Paired { pairing: Pairing },
    Expired,
    Unreachable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectAttemptError {
    Unauthorized,
    Unreachable,
}

/// Every address may reach the same server, but the code is single-use, so at most one attempt succeeds.
/// Mirrors `redeemPairingLink` and `preferFirst` using injected transport and health-check functions.
pub fn redeem_pairing_link<C, H>(
    link: &PairingLink,
    mut connect: C,
    mut check_health: H,
) -> Redeemed
where
    C: FnMut(&str, &str) -> Result<String, ConnectAttemptError>,
    H: FnMut(&Pairing) -> bool,
{
    let mut paired: Option<Pairing> = None;
    let mut first_answered = false;
    let mut saw_unauthorized = false;

    for (index, url) in link.urls.iter().enumerate() {
        match connect(url, &link.code) {
            Ok(token) => {
                if index == 0 {
                    first_answered = true;
                }
                if paired.is_none() {
                    paired = Some(Pairing {
                        url: url.clone(),
                        password: token,
                    });
                }
            }
            Err(ConnectAttemptError::Unauthorized) => {
                if index == 0 {
                    first_answered = true;
                }
                saw_unauthorized = true;
            }
            Err(ConnectAttemptError::Unreachable) => {}
        }
    }

    let Some(pairing) = paired else {
        return if saw_unauthorized {
            Redeemed::Expired
        } else {
            Redeemed::Unreachable
        };
    };

    let preferred = prefer_first(&link.urls, pairing, first_answered, &mut check_health);
    Redeemed::Paired { pairing: preferred }
}

fn prefer_first<H>(
    urls: &[String],
    pairing: Pairing,
    first_answered: bool,
    check_health: &mut H,
) -> Pairing
where
    H: FnMut(&Pairing) -> bool,
{
    let Some(first) = urls.first() else {
        return pairing;
    };
    if first == &pairing.url || !first_answered {
        return pairing;
    }
    let candidate = Pairing {
        url: first.clone(),
        password: pairing.password.clone(),
    };
    if check_health(&candidate) {
        candidate
    } else {
        pairing
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_server_address_and_code_from_opencode_pair_links() {
        assert_eq!(
            pairing_link(" http://192.168.1.2:49374/auth/connect/abc_DEF-123 "),
            Some(PairingLink {
                urls: vec!["http://192.168.1.2:49374".to_owned()],
                code: "abc_DEF-123".to_owned(),
            })
        );
    }

    #[test]
    fn reads_every_server_address_from_opencode_pair_qr_codes() {
        let payload = json!({
            "code": "abc_DEF-123",
            "urls": ["http://192.168.1.2:49374", "http://100.64.0.3:49374"]
        })
        .to_string();
        assert_eq!(
            pairing_link(&payload),
            Some(PairingLink {
                urls: vec![
                    "http://192.168.1.2:49374".to_owned(),
                    "http://100.64.0.3:49374".to_owned(),
                ],
                code: "abc_DEF-123".to_owned(),
            })
        );
    }

    #[test]
    fn rejects_other_urls() {
        assert_eq!(pairing_link("http://192.168.1.2:49374/auth/connect/"), None);
        assert_eq!(
            pairing_link("http://192.168.1.2:49374/auth/connect/abc/extra"),
            None
        );
        assert_eq!(pairing_link("http://192.168.1.2:49374/connect#abc"), None);
        assert_eq!(pairing_link("opencode-ios://auth/connect/abc"), None);
        assert_eq!(pairing_link("192.168.1.2:49374"), None);
    }

    #[test]
    fn rejects_malformed_qr_payloads() {
        assert_eq!(
            pairing_link(&json!({ "code": "abc", "urls": [] }).to_string()),
            None
        );
        assert_eq!(
            pairing_link(&json!({ "code": "a/b", "urls": ["http://192.168.1.2:49374"] }).to_string()),
            None
        );
        assert_eq!(
            pairing_link(&json!({ "code": "abc", "urls": ["opencode-ios://host"] }).to_string()),
            None
        );
        assert_eq!(
            pairing_link(&json!({ "urls": ["http://192.168.1.2:49374"] }).to_string()),
            None
        );
        assert_eq!(pairing_link("{not json"), None);
    }

    #[test]
    fn treats_only_host_without_path_as_bare_server_address() {
        assert_eq!(
            bare_server_address("192.168.1.2:4096").as_deref(),
            Some("http://192.168.1.2:4096")
        );
        assert_eq!(
            bare_server_address("https://opencode.example.com/").as_deref(),
            Some("https://opencode.example.com")
        );
        assert_eq!(
            bare_server_address("localhost").as_deref(),
            Some("http://localhost")
        );
        assert_eq!(
            bare_server_address("devbox:4096").as_deref(),
            Some("http://devbox:4096")
        );
        assert_eq!(
            bare_server_address("[::1]:4096").as_deref(),
            Some("http://[::1]:4096")
        );
        assert_eq!(bare_server_address("abc_DEF-123"), None);
        assert_eq!(
            bare_server_address("http://192.168.1.2:4096/auth/connect/"),
            None
        );
        assert_eq!(
            bare_server_address("http://192.168.1.2:4096/auth/connect/…"),
            None
        );
        assert_eq!(
            bare_server_address("http://192.168.1.2:4096/connect"),
            None
        );
    }

    #[test]
    fn recognizes_legacy_credential_links() {
        assert!(legacy_pairing_link(
            "http://192.168.1.2:49374/connect#eyJ1c2VybmFtZSI6Im9wZW5jb2RlIn0"
        ));
        assert!(legacy_pairing_link(
            "http://192.168.1.2:49374/connect?data=eyJ1c2VybmFtZSI6Im9wZW5jb2RlIn0"
        ));
        assert!(!legacy_pairing_link("http://192.168.1.2:49374/connect"));
        assert!(!legacy_pairing_link(
            "http://192.168.1.2:49374/auth/connect/abc"
        ));
    }
}
