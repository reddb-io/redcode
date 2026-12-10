//! 1:1 port of `packages/gui-extensions/src/pairing/routes.ts`.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::LazyLock;
use url::Url;

/// How another device reaches this machine's server, which decides the label the pairing page shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RouteKind {
    Custom,
    Local,
    Vpn,
    Other,
}

impl RouteKind {
    fn order(self) -> u8 {
        match self {
            Self::Custom => 0,
            Self::Local => 1,
            Self::Vpn => 2,
            Self::Other => 3,
        }
    }
}

/// An address another device can open, with the kind of network it travels over.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingRoute {
    pub url: String,
    pub kind: RouteKind,
}

static LOOPBACK_OR_ZERO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(127|0)\.").unwrap());
static CGNAT_VPN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^100\.(6[4-9]|[7-9]\d|1[01]\d|12[0-7])\.").unwrap());
static LOCAL_IPV4: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.|169\.254\.)").unwrap()
});
static LOCAL_IPV6: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^f[cd][0-9a-f]{2}:").unwrap());

/// The addresses a pairing link can use: the saved custom address first, then the server's advertised addresses that
/// another device could reach. Loopback and wildcard addresses only work on this machine, so they drop out.
pub fn pairing_routes<S: AsRef<str>>(urls: &[S], custom: &str) -> Vec<PairingRoute> {
    let mut routes: Vec<PairingRoute> = Vec::new();

    if let Some(origin) = custom_address(custom) {
        routes.push(PairingRoute {
            url: origin,
            kind: RouteKind::Custom,
        });
    }

    for value in urls {
        let Ok(url) = Url::parse(value.as_ref()) else {
            continue;
        };
        let Some(host) = url.host_str() else {
            continue;
        };
        let Some(kind) = route_kind(host) else {
            continue;
        };
        routes.push(PairingRoute {
            url: url.origin().ascii_serialization(),
            kind,
        });
    }

    let mut seen = HashSet::new();
    routes.retain(|route| seen.insert(route.url.clone()));

    routes.sort_by_key(|route| (route.kind.order(), u8::from(link_local(&route.url))));
    routes
}

/// The origin of an address the user typed for other devices, or None when it is not one. Pairing links replace
/// the path, so an address with a path, query, hash or credentials would send devices somewhere else.
pub fn custom_address(value: &str) -> Option<String> {
    let url = Url::parse(value.trim()).ok()?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return None;
    }
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/"
    {
        return None;
    }
    Some(url.origin().ascii_serialization())
}

// A link-local address works only without a router in between, so it is offered after the other local addresses.
fn link_local(url: &str) -> bool {
    Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.starts_with("169.254.")))
        .unwrap_or(false)
}

fn route_kind(hostname: &str) -> Option<RouteKind> {
    let host = hostname
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase();

    if host == "localhost" || host.ends_with(".localhost") || host == "::1" || host == "::" {
        return None;
    }

    // A browser cannot open an IPv6 link-local address without its zone, so fe80:: addresses drop out too.
    if LOOPBACK_OR_ZERO.is_match(&host) || host.starts_with("fe80:") {
        return None;
    }

    // 100.64.0.0/10 is shared address space; on a computer it almost always belongs to a mesh VPN, as does fd7a:115c:a1e0::/48.
    if CGNAT_VPN.is_match(&host) || host.starts_with("fd7a:115c:a1e0:") {
        return Some(RouteKind::Vpn);
    }

    // 169.254.0.0/16 reaches devices on the same link, such as a direct cable without DHCP (RFC 3927).
    if LOCAL_IPV4.is_match(&host) || LOCAL_IPV6.is_match(&host) {
        return Some(RouteKind::Local);
    }

    Some(RouteKind::Other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_reachable_addresses_custom_first_then_local_then_vpn() {
        assert_eq!(
            pairing_routes(
                &[
                    "http://100.87.251.43:49374",
                    "http://127.0.0.1:49374",
                    "http://169.254.10.2:49374",
                    "http://192.168.10.248:49374",
                    "http://[fe80::1]:49374",
                    "http://[fd7a:115c:a1e0::901:fb9d]:49374",
                    "http://[fd12:3456::1]:49374",
                    "http://203.0.113.4:49374",
                    "http://0.0.0.0:49374",
                ],
                "https://opencode.example.com",
            ),
            vec![
                PairingRoute {
                    url: "https://opencode.example.com".to_string(),
                    kind: RouteKind::Custom
                },
                PairingRoute {
                    url: "http://192.168.10.248:49374".to_string(),
                    kind: RouteKind::Local
                },
                PairingRoute {
                    url: "http://[fd12:3456::1]:49374".to_string(),
                    kind: RouteKind::Local
                },
                PairingRoute {
                    url: "http://169.254.10.2:49374".to_string(),
                    kind: RouteKind::Local
                },
                PairingRoute {
                    url: "http://100.87.251.43:49374".to_string(),
                    kind: RouteKind::Vpn
                },
                PairingRoute {
                    url: "http://[fd7a:115c:a1e0::901:fb9d]:49374".to_string(),
                    kind: RouteKind::Vpn
                },
                PairingRoute {
                    url: "http://203.0.113.4:49374".to_string(),
                    kind: RouteKind::Other
                },
            ]
        );
    }

    #[test]
    fn stored_custom_address_not_an_http_origin_is_ignored() {
        assert_eq!(
            pairing_routes(&["http://192.168.1.2:4096"], "not a url"),
            vec![PairingRoute {
                url: "http://192.168.1.2:4096".to_string(),
                kind: RouteKind::Local,
            }]
        );
    }

    #[test]
    fn server_that_only_listens_on_this_computer_has_no_route() {
        assert_eq!(
            pairing_routes(&["http://127.0.0.1:49374", "http://localhost:49374"], ""),
            Vec::<PairingRoute>::new()
        );
    }

    #[test]
    fn custom_address_also_advertised_is_listed_once_as_custom() {
        assert_eq!(
            pairing_routes(&["http://192.168.1.2:4096"], "http://192.168.1.2:4096"),
            vec![PairingRoute {
                url: "http://192.168.1.2:4096".to_string(),
                kind: RouteKind::Custom,
            }]
        );
    }

    #[test]
    fn custom_address_accepts_http_or_https_origin_and_rejects_others() {
        assert_eq!(
            custom_address(" https://opencode.example.com/ ").as_deref(),
            Some("https://opencode.example.com")
        );
        assert_eq!(
            custom_address("http://10.0.0.5:4096").as_deref(),
            Some("http://10.0.0.5:4096")
        );
        for bad in [
            "opencode.example.com",
            "ftp://opencode.example.com",
            "https://opencode.example.com/app",
            "https://opencode.example.com/?a=1",
            "https://opencode.example.com/#a",
            "https://user:pass@opencode.example.com",
        ] {
            assert_eq!(custom_address(bad), None, "bad={bad}");
        }
    }
}
