//! 1:1 port of `packages/gui-extensions/src/browser/address.ts`.

use crate::gui_extensions::browser::policy::destination_origin;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use url::Url;

/// Where text that is not an address goes. Shared with the system browser's default so results look familiar.
const SEARCH: &str = "https://www.google.com/search?q=";

static ABOUT_SCHEME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^about:\S*$").unwrap());
static EXPLICIT_SCHEME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^[a-z][a-z\d+.-]*://").unwrap());
static LOCAL_OR_IPV6_HOST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(?:localhost|\[[\da-f:.]+\])(?::\d+)?$").unwrap());
static PORT_SUFFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r":\d+$").unwrap());
static DOTTED_HOST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[^.]+(?:\.[^.]+)+$").unwrap());
static ADDRESS_PARTS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)^([a-z][a-z\d+.-]*://)?([^/?#]*)(.*)$").unwrap());
static LOOPBACK_HOST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(?:localhost|127(?:\.\d{1,3}){3}|\[::1\]|::1)$").unwrap());

fn encode_uri_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for byte in s.bytes() {
        let unescaped = byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            );
        if unescaped {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// What the address field navigates to for the text the user entered: the text itself when it reads as an address
/// (a scheme, `localhost`, a port, or a dotted host), else a web search for it. Main adds the missing scheme.
pub fn resolve_address(input: &str) -> String {
    let value = input.trim();

    if value.is_empty() || value.eq_ignore_ascii_case("about:blank") {
        return "about:blank".to_string();
    }

    if searches(value) {
        format!("{SEARCH}{}", encode_uri_component(value))
    } else {
        value.to_string()
    }
}

/// Whether the address field would search for the text rather than open it. A typed scheme means an address, which
/// main opens or explains why not; it searches only when the text is no URL at all, such as a bare `https://`. Text
/// without one is an address when it names a host main opens as a web page.
pub fn searches(input: &str) -> bool {
    let value = input.trim();

    if value.is_empty() || ABOUT_SCHEME.is_match(value) {
        return false;
    }

    if EXPLICIT_SCHEME.is_match(value) {
        return Url::parse(value).is_err();
    }

    if value.chars().any(char::is_whitespace) {
        return true;
    }

    let host = value.split(['/', '?', '#']).next().unwrap_or("");
    let named = LOCAL_OR_IPV6_HOST.is_match(host)
        || PORT_SUFFIX.is_match(host)
        || DOTTED_HOST.is_match(host);

    // Main adds the scheme the same way, so the text opens only if the whole URL it becomes does.
    !named || destination_origin(&format!("https://{value}")).is_none()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddressParts {
    pub scheme: String,
    pub host: String,
    pub rest: String,
}

/// The address as the field draws it at rest: always the whole URL, with its host emphasized. The parts join back to
/// exactly the text given, so the drawing lines up with the input's own text.
pub fn address_parts(url: &str) -> AddressParts {
    if let Some(caps) = ADDRESS_PARTS.captures(url) {
        AddressParts {
            scheme: caps.get(1).map_or("", |m| m.as_str()).to_string(),
            host: caps.get(2).map_or(url, |m| m.as_str()).to_string(),
            rest: caps.get(3).map_or("", |m| m.as_str()).to_string(),
        }
    } else {
        AddressParts {
            scheme: String::new(),
            host: url.to_string(),
            rest: String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConnectionSecurity {
    Secure,
    Local,
    Insecure,
    File,
}

/// How a page reached its content, for the site information.
pub fn connection(url: &str) -> Option<ConnectionSecurity> {
    let parsed = Url::parse(url).ok()?;

    match parsed.scheme() {
        "https" => Some(ConnectionSecurity::Secure),
        "file" => Some(ConnectionSecurity::File),
        "http" => {
            let host = parsed.host_str().unwrap_or("");
            if loopback(host) {
                Some(ConnectionSecurity::Local)
            } else {
                Some(ConnectionSecurity::Insecure)
            }
        }
        _ => None,
    }
}

/// Whether a host names this machine; for a remote server that is the server's machine, not the user's.
pub fn loopback(hostname: &str) -> bool {
    LOOPBACK_HOST.is_match(hostname) || hostname.ends_with(".localhost")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::browser::history::{remember, suggest};

    #[test]
    fn address_field_navigates_to_addresses_and_searches_for_anything_else() {
        let search = |query: &str| format!("https://www.google.com/search?q={}", encode_uri_component(query));

        let inputs = [
            "",
            "https://example.com/a b",
            "about:blank",
            "localhost:3000",
            "localhost",
            "[::1]:5173/app",
            "127.0.0.1:8080",
            "dev-box:4096/health",
            "developer.mozilla.org/en-US/docs",
            "mdn",
            "css grid gap",
            "localhost 3000",
            "ABOUT:BLANK",
            "file:///C:/repo/index.html",
            "file://server/share/x.html",
            "ftp://example.com",
            "about:config",
            "https://",
            "http:// foo",
            "about: the movie",
            "user@example.com",
            ":8080",
            "error: cannot find module",
        ];

        let expected = vec![
            "about:blank".to_string(),
            "https://example.com/a b".to_string(),
            "about:blank".to_string(),
            "localhost:3000".to_string(),
            "localhost".to_string(),
            "[::1]:5173/app".to_string(),
            "127.0.0.1:8080".to_string(),
            "dev-box:4096/health".to_string(),
            "developer.mozilla.org/en-US/docs".to_string(),
            search("mdn"),
            search("css grid gap"),
            search("localhost 3000"),
            "about:blank".to_string(),
            "file:///C:/repo/index.html".to_string(),
            "file://server/share/x.html".to_string(),
            "ftp://example.com".to_string(),
            "about:config".to_string(),
            search("https://"),
            search("http:// foo"),
            search("about: the movie"),
            search("user@example.com"),
            search(":8080"),
            search("error: cannot find module"),
        ];

        let actual: Vec<String> = inputs.iter().map(|s| resolve_address(s)).collect();
        assert_eq!(actual, expected);
    }

    #[test]
    fn draws_whole_url_split_around_host_in_exact_input_characters() {
        let urls = [
            "https://developer.mozilla.org/en-US/docs/Web?q=1#top",
            "http://localhost:5173/",
            "https://alpha.example",
            "file:///C:/repo/out/index.html",
            "HTTPS://Example.COM/%7Euser",
        ];

        let parts: Vec<AddressParts> = urls.iter().map(|u| address_parts(u)).collect();
        assert_eq!(
            parts,
            vec![
                AddressParts {
                    scheme: "https://".to_string(),
                    host: "developer.mozilla.org".to_string(),
                    rest: "/en-US/docs/Web?q=1#top".to_string(),
                },
                AddressParts {
                    scheme: "http://".to_string(),
                    host: "localhost:5173".to_string(),
                    rest: "/".to_string(),
                },
                AddressParts {
                    scheme: "https://".to_string(),
                    host: "alpha.example".to_string(),
                    rest: String::new(),
                },
                AddressParts {
                    scheme: "file://".to_string(),
                    host: String::new(),
                    rest: "/C:/repo/out/index.html".to_string(),
                },
                AddressParts {
                    scheme: "HTTPS://".to_string(),
                    host: "Example.COM".to_string(),
                    rest: "/%7Euser".to_string(),
                },
            ]
        );
        for (url, p) in urls.iter().zip(parts.iter()) {
            assert_eq!(format!("{}{}{}", p.scheme, p.host, p.rest), *url);
        }
    }

    #[test]
    fn history_keeps_one_newest_first_visit_per_url_and_suggests_prefix_completions_first() {
        let initial = remember(&[], "https://developer.mozilla.org/", "Old title", None);
        let visits = [
            "https://docs.example/mdn-guide",
            "https://developer.mozilla.org/",
            "https://www.mdn.dev/",
        ]
        .into_iter()
        .fold(initial, |list, url| {
            let title = if url.contains("mozilla") {
                "MDN Web Docs"
            } else {
                "Other"
            };
            remember(&list, url, title, None)
        });

        let pairs: Vec<(&str, &str)> = visits
            .iter()
            .map(|v| (v.url.as_str(), v.title.as_str()))
            .collect();
        assert_eq!(
            pairs,
            vec![
                ("https://www.mdn.dev/", "Other"),
                ("https://developer.mozilla.org/", "MDN Web Docs"),
                ("https://docs.example/mdn-guide", "Other"),
            ]
        );

        let suggested: Vec<String> = suggest(&visits, "MDN", 5)
            .into_iter()
            .map(|v| v.url)
            .collect();
        assert_eq!(
            suggested,
            vec![
                "https://www.mdn.dev/".to_string(),
                "https://developer.mozilla.org/".to_string(),
                "https://docs.example/mdn-guide".to_string(),
            ]
        );
        assert!(suggest(&visits, "  ", 5).is_empty());

        let capped = (0..40).fold(visits, |list, index| {
            let url = format!("https://example.com/{index}");
            remember(&list, &url, "", None)
        });
        assert_eq!(capped.len(), 30);
    }
}
