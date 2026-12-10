//! 1:1 port of `packages/gui-extensions/src/browser/policy.ts`.

use anyhow::{Result, bail};
use regex::Regex;
use std::sync::LazyLock;
use url::Url;

static HAS_SCHEME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^[a-z][a-z\d+.-]*://").unwrap());

static LOCAL_HOST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:(?:[a-z\d-]+\.)*localhost|127(?:\.\d{1,3}){3}|\[::1\])(?::\d+)?(?:[/?#]|$)")
        .unwrap()
});

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Policy {
    pub file_roots: Option<Vec<String>>,
}

pub fn destination_origin(input: &str) -> Option<String> {
    let url = Url::parse(input).ok()?;
    let http = url.scheme() == "http" || url.scheme() == "https";
    if http && url.username().is_empty() && url.password().is_none() {
        Some(url.origin().ascii_serialization())
    } else {
        None
    }
}

/// A file URL for this machine: no host, so UNC shares and remote hosts are rejected.
pub fn local_file_url(input: &str) -> Option<String> {
    let url = Url::parse(input).ok()?;
    if url.scheme() == "file" && url.host_str().is_none() {
        Some(url.as_str().to_string())
    } else {
        None
    }
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            )
        {
            out.push(((h << 4) | l) as u8);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Case-insensitive on Windows, where drive letters and paths compare that way.
fn canonical_path(input: &str) -> String {
    let decoded = percent_decode(input).replace('\\', "/");
    let stripped = if decoded.len() >= 4
        && decoded.as_bytes()[0] == b'/'
        && decoded.as_bytes()[1].is_ascii_alphabetic()
        && decoded.as_bytes()[2] == b':'
        && decoded.as_bytes()[3] == b'/'
    {
        decoded[1..].to_string()
    } else {
        decoded
    };
    if cfg!(windows) {
        stripped.to_lowercase()
    } else {
        stripped
    }
}

/// Whether a file URL points inside one of the allowed directories.
pub fn file_url_within(input: &str, roots: &[String]) -> bool {
    let Some(href) = local_file_url(input) else {
        return false;
    };
    if roots.is_empty() {
        return false;
    }
    let Ok(url) = Url::parse(&href) else {
        return false;
    };
    let path = canonical_path(url.path());

    roots.iter().any(|root| {
        let prefix = canonical_path(root).trim_end_matches('/').to_string();
        path == prefix || path.starts_with(&format!("{prefix}/"))
    })
}

pub fn allowed_destination(input: &str, policy: Option<&Policy>) -> bool {
    destination_origin(input).is_some()
        || file_url_within(
            input,
            policy
                .and_then(|p| p.file_roots.as_deref())
                .unwrap_or(&[]),
        )
}

fn with_scheme(input: &str) -> String {
    let value = input.trim();
    if value.is_empty() || value.eq_ignore_ascii_case("about:blank") {
        return "about:blank".to_string();
    }
    if HAS_SCHEME.is_match(value) {
        return value.to_string();
    }
    let scheme = if LOCAL_HOST.is_match(value) {
        "http"
    } else {
        "https"
    };
    format!("{scheme}://{value}")
}

/// Why the pane does not open an address, as the code the window explains it with; None when it opens.
pub fn refusal(input: &str, policy: Option<&Policy>) -> Option<&'static str> {
    let url = with_scheme(input);
    if url == "about:blank" || allowed_destination(&url, policy) {
        return None;
    }
    if let Ok(parsed) = Url::parse(&url)
        && (parsed.scheme() == "http" || parsed.scheme() == "https")
    {
        return Some("browser.address.credentials");
    }
    let has_roots = policy
        .and_then(|p| p.file_roots.as_ref())
        .is_some_and(|r| !r.is_empty());
    Some(if has_roots {
        "browser.address.workspace"
    } else {
        "browser.address.web"
    })
}

pub fn normalize_url(input: &str, policy: Option<&Policy>) -> Result<String> {
    let url = with_scheme(input);
    let reason = refusal(&url, policy);

    if reason == Some("browser.address.credentials") {
        bail!("URLs with a user name or password are not supported. Remove them from the URL.");
    }
    if reason.is_some() {
        let has_roots = policy
            .and_then(|p| p.file_roots.as_ref())
            .is_some_and(|r| !r.is_empty());
        if has_roots {
            bail!("Only HTTP, HTTPS, about:blank, and file URLs inside the workspace are supported.");
        } else {
            bail!("Only HTTP, HTTPS, and about:blank URLs are supported.");
        }
    }
    Ok(url)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewRequest<'a> {
    pub url: &'a str,
    pub method: &'a str,
    pub resource_type: &'a str,
    pub initiator_origin: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewServer<'a> {
    pub url: &'a str,
    pub session_id: &'a str,
    pub authorization: Option<&'a str>,
}

fn encode_uri_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')')
        {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn review_authorization<'a>(
    request: &ReviewRequest<'_>,
    server: &ReviewServer<'a>,
) -> Option<&'a str> {
    let auth = server.authorization.filter(|s| !s.is_empty())?;
    let url = Url::parse(request.url).ok()?;
    let server_url = Url::parse(server.url).ok()?;
    let origin = server_url.origin().ascii_serialization();
    let base = format!("/design/session/{}", encode_uri_component(server.session_id));
    if url.origin().ascii_serialization() != origin
        || (url.path() != base && !url.path().starts_with(&format!("{base}/")))
    {
        return None;
    }
    let own = request.initiator_origin == Some(origin.as_str());
    let opened = request.initiator_origin.is_none()
        && request.resource_type == "mainFrame"
        && request.method == "GET";
    (own || opened).then_some(auth)
}

/// The proxy bypass rule for exactly the Redcode server's origin: its scheme, host and port.
pub fn server_bypass(server: &str) -> String {
    let Ok(url) = Url::parse(server) else {
        return String::new();
    };
    if url.scheme() != "http" && url.scheme() != "https" {
        return String::new();
    }
    let Some(host) = url.host_str() else {
        return String::new();
    };
    let port = url
        .port_or_known_default()
        .unwrap_or(if url.scheme() == "https" { 443 } else { 80 });
    format!("{}://{host}:{port}", url.scheme())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_cross_origin_http_navigation_but_rejects_unsafe_destinations_and_embedded_credentials()
    {
        assert_eq!(
            destination_origin("https://other.example/path").as_deref(),
            Some("https://other.example")
        );
        assert_eq!(
            destination_origin("http://localhost:3000/").as_deref(),
            Some("http://localhost:3000")
        );
        for url in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,test",
            "https://user:pass@example.com",
        ] {
            assert_eq!(destination_origin(url), None);
        }
    }

    #[test]
    fn file_documents_load_only_from_allowed_workspace_roots_and_never_from_a_host() {
        assert_eq!(
            local_file_url("file:///C:/work/out/report.html").as_deref(),
            Some("file:///C:/work/out/report.html")
        );
        assert_eq!(local_file_url("file://server/share/report.html"), None);
        assert_eq!(local_file_url("https://example.com"), None);

        let roots = vec!["/home/me/repo".to_string()];
        let policy = Policy {
            file_roots: Some(roots.clone()),
        };

        assert!(file_url_within("file:///home/me/repo/out/index.html", &roots));
        assert!(file_url_within("file:///home/me/repo", &roots));
        assert!(!file_url_within("file:///home/me/repo-other/x.html", &roots));
        assert!(!file_url_within("file:///home/me/.aws/credentials", &roots));
        assert!(!file_url_within("file:///home/me/repo/../.aws/credentials", &roots));
        assert!(!file_url_within(
            "file:///home/me/repo/out/%2e%2e/%2e%2e/.aws/credentials",
            &roots
        ));
        assert!(!file_url_within("file:///home/me/repo/x.html", &[]));
        assert!(!file_url_within("file://server/home/me/repo/x.html", &roots));

        assert!(!allowed_destination("file:///home/me/repo/x.html", None));
        assert!(allowed_destination(
            "file:///home/me/repo/x.html",
            Some(&policy)
        ));
        assert!(!allowed_destination("file:///etc/passwd", Some(&policy)));
        assert!(!allowed_destination("javascript:alert(1)", Some(&policy)));

        assert_eq!(
            normalize_url("file:///home/me/repo/x.html", Some(&policy)).unwrap(),
            "file:///home/me/repo/x.html"
        );
        assert!(normalize_url("file:///home/me/repo/x.html", None).is_err());
        assert!(normalize_url("file:///etc/passwd", Some(&policy)).is_err());
        assert_eq!(
            normalize_url("localhost:3000", Some(&policy)).unwrap(),
            "http://localhost:3000"
        );
        assert_eq!(
            normalize_url("app.localhost:3000/", None).unwrap(),
            "http://app.localhost:3000/"
        );
        assert_eq!(
            normalize_url(" ABOUT:BLANK ", None).unwrap(),
            "about:blank"
        );
    }

    #[test]
    fn the_pane_names_why_it_refuses_an_address_so_the_window_can_explain_it() {
        let policy = Policy {
            file_roots: Some(vec!["/home/me/repo".to_string()]),
        };
        let urls = [
            "example.com",
            "about:blank",
            "file:///home/me/repo/x.html",
            "https://user:pass@example.com",
            "file:///etc/passwd",
            "file://server/home/me/repo/x.html",
            "ftp://example.com",
            "about:config",
        ];
        let results: Vec<Option<&str>> = urls.iter().map(|u| refusal(u, Some(&policy))).collect();
        assert_eq!(
            results,
            vec![
                None,
                None,
                None,
                Some("browser.address.credentials"),
                Some("browser.address.workspace"),
                Some("browser.address.workspace"),
                Some("browser.address.workspace"),
                Some("browser.address.workspace"),
            ]
        );
        assert_eq!(
            refusal("file:///home/me/repo/x.html", None),
            Some("browser.address.web")
        );
        let err = normalize_url("https://user:pass@example.com", None).unwrap_err();
        assert!(err.to_string().contains("user name or password"));
    }

    #[test]
    fn windows_workspace_roots_match_drive_letter_file_urls() {
        let roots = vec![r"C:\Users\me\repo".to_string()];
        let inside = cfg!(windows);
        assert!(file_url_within(
            "file:///C:/Users/me/repo/out/index.html",
            &roots
        ));
        assert_eq!(
            file_url_within("file:///c:/users/me/repo/out/index.html", &roots),
            inside
        );
        assert!(!file_url_within("file:///C:/Users/me/repo2/x.html", &roots));
        assert!(!file_url_within("file:///D:/Users/me/repo/x.html", &roots));
    }

    #[test]
    fn the_server_credential_reaches_only_this_sessions_design_review_on_the_servers_origin() {
        let server = ReviewServer {
            url: "http://127.0.0.1:4096",
            session_id: "ses_a",
            authorization: Some("Basic c2VjcmV0"),
        };
        let review = "http://127.0.0.1:4096/design/session/ses_a/review?embed=1";
        let own_origin = Some("http://127.0.0.1:4096");

        assert_eq!(
            review_authorization(
                &ReviewRequest {
                    url: review,
                    method: "GET",
                    resource_type: "mainFrame",
                    initiator_origin: None,
                },
                &server,
            ),
            server.authorization
        );
        assert_eq!(
            review_authorization(
                &ReviewRequest {
                    url: "http://127.0.0.1:4096/design/session/ses_a/feed?after=0",
                    method: "GET",
                    resource_type: "xhr",
                    initiator_origin: own_origin,
                },
                &server,
            ),
            server.authorization
        );
        assert_eq!(
            review_authorization(
                &ReviewRequest {
                    url: "http://127.0.0.1:4096/design/session/ses_a",
                    method: "POST",
                    resource_type: "xhr",
                    initiator_origin: own_origin,
                },
                &server,
            ),
            server.authorization
        );

        let rejected = [
            ReviewRequest {
                url: "http://127.0.0.1:5173/design/session/ses_a/review",
                method: "GET",
                resource_type: "xhr",
                initiator_origin: Some("http://127.0.0.1:5173"),
            },
            ReviewRequest {
                url: "http://localhost:4096/design/session/ses_a/review",
                method: "GET",
                resource_type: "xhr",
                initiator_origin: Some("http://localhost:4096"),
            },
            ReviewRequest {
                url: "https://127.0.0.1:4096/design/session/ses_a/review",
                method: "GET",
                resource_type: "xhr",
                initiator_origin: Some("https://127.0.0.1:4096"),
            },
            ReviewRequest {
                url: "https://evil.example/design/session/ses_a/review",
                method: "GET",
                resource_type: "mainFrame",
                initiator_origin: None,
            },
            ReviewRequest {
                url: "http://127.0.0.1:4096/api/session",
                method: "GET",
                resource_type: "xhr",
                initiator_origin: own_origin,
            },
            ReviewRequest {
                url: "http://127.0.0.1:4096/design/session/ses_b/review",
                method: "GET",
                resource_type: "xhr",
                initiator_origin: own_origin,
            },
            ReviewRequest {
                url: "http://127.0.0.1:4096/design/session/ses_ab/review",
                method: "GET",
                resource_type: "xhr",
                initiator_origin: own_origin,
            },
            ReviewRequest {
                url: "http://127.0.0.1:4096/design/session/ses_a/../../api/session",
                method: "GET",
                resource_type: "xhr",
                initiator_origin: own_origin,
            },
            ReviewRequest {
                url: review,
                method: "GET",
                resource_type: "xhr",
                initiator_origin: Some("https://evil.example"),
            },
            ReviewRequest {
                url: review,
                method: "GET",
                resource_type: "mainFrame",
                initiator_origin: Some("https://evil.example"),
            },
            ReviewRequest {
                url: review,
                method: "GET",
                resource_type: "subFrame",
                initiator_origin: Some("https://evil.example"),
            },
            ReviewRequest {
                url: review,
                method: "GET",
                resource_type: "xhr",
                initiator_origin: Some("null"),
            },
            ReviewRequest {
                url: review,
                method: "POST",
                resource_type: "mainFrame",
                initiator_origin: None,
            },
            ReviewRequest {
                url: review,
                method: "GET",
                resource_type: "image",
                initiator_origin: None,
            },
        ];

        for req in &rejected {
            assert_eq!(review_authorization(req, &server), None, "req: {req:?}");
        }

        let no_auth = ReviewServer {
            authorization: None,
            ..server
        };
        assert_eq!(
            review_authorization(
                &ReviewRequest {
                    url: review,
                    method: "GET",
                    resource_type: "mainFrame",
                    initiator_origin: None,
                },
                &no_auth,
            ),
            None
        );
    }

    #[test]
    fn bypasses_the_proxy_for_exactly_the_redcode_servers_origin() {
        assert_eq!(server_bypass("http://127.0.0.1:4097"), "http://127.0.0.1:4097");
        assert_eq!(
            server_bypass("http://127.0.0.1:4097/some/path?x=1"),
            "http://127.0.0.1:4097"
        );
        assert_eq!(
            server_bypass("https://redcode.example"),
            "https://redcode.example:443"
        );
        assert_eq!(server_bypass("http://localhost"), "http://localhost:80");
        assert_eq!(server_bypass("file:///tmp/server"), "");
        assert_eq!(server_bypass("not a url"), "");
    }
}
