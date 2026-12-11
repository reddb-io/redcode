//! 1:1 port of `packages/app/src/servers/connect/browser.ts`.

use crate::servers::connect::pairing::server_address;
use url::Url;

fn is_loopback_ipv4(host: &str) -> bool {
    let mut parts = host.split('.');
    let Some(first) = parts.next() else {
        return false;
    };
    if first != "127" {
        return false;
    }
    let mut count = 0usize;
    for part in parts {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        count += 1;
    }
    count == 3
}

pub fn is_mixed_content(page: &str, address: &str) -> bool {
    let Ok(page_url) = Url::parse(page) else {
        return false;
    };
    if page_url.scheme() != "https" {
        return false;
    }

    let Some(normalized) = server_address(address) else {
        return false;
    };
    let Ok(url) = Url::parse(&normalized) else {
        return false;
    };

    if url.scheme() != "http" {
        return false;
    }

    // Secure Contexts treats loopback HTTP origins as potentially trustworthy.
    let raw_host = url.host_str().unwrap_or("");
    let host = raw_host.strip_suffix('.').unwrap_or(raw_host);

    !(host == "localhost"
        || host.ends_with(".localhost")
        || host == "[::1]"
        || is_loopback_ipv4(host))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_non_loopback_http_targets_from_https_pages() {
        assert!(is_mixed_content(
            "https://app.opencode.ai",
            "http://192.168.1.2:4096"
        ));
        assert!(is_mixed_content(
            "https://app.opencode.ai",
            "192.168.1.2:4096"
        ));
        assert!(is_mixed_content(
            "https://app.opencode.ai",
            "http://devbox.local:4096"
        ));
    }

    #[test]
    fn allows_http_pages_https_targets_and_invalid_addresses() {
        assert!(!is_mixed_content(
            "http://app.opencode.ai",
            "http://192.168.1.2:4096"
        ));
        assert!(!is_mixed_content(
            "https://app.opencode.ai",
            "https://192.168.1.2:4096"
        ));
        assert!(!is_mixed_content("https://app.opencode.ai", ""));
        assert!(!is_mixed_content(
            "https://app.opencode.ai",
            "ftp://example.com"
        ));
    }

    #[test]
    fn treats_loopback_http_origins_as_trustworthy() {
        for addr in [
            "http://localhost:4096",
            "http://localhost.:4096",
            "http://app.localhost:4096",
            "http://app.localhost.:4096",
            "http://[::1]:4096",
            "http://127.0.0.1:4096",
            "http://127.0.1.1:4096",
        ] {
            assert!(
                !is_mixed_content("https://app.opencode.ai", addr),
                "expected trustworthy loopback for {addr}"
            );
        }
    }
}
