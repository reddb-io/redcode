//! 1:1 port of `packages/app/src/servers/connect/share.ts`.

use crate::servers::connect::pairing::server_address;
use std::collections::HashSet;
use url::Url;

/// Addresses another device can use; a wildcard or loopback address belongs to this computer only.
pub fn pairing_addresses<S: AsRef<str>>(values: &[S]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();

    for value in values {
        let Some(address) = server_address(value.as_ref()) else {
            continue;
        };
        let Ok(url) = Url::parse(&address) else {
            continue;
        };
        if url.path() != "/" {
            continue;
        }
        let host = url.host_str().unwrap_or("").to_ascii_lowercase();
        if host == "localhost"
            || host.ends_with(".localhost")
            || host.starts_with("127.")
            || host == "[::1]"
            || host == "0.0.0.0"
            || host == "[::]"
        {
            continue;
        }
        if seen.insert(address.clone()) {
            out.push(address);
        }
    }

    out.sort_by_key(|addr| if addr.starts_with("https:") { 0u8 } else { 1u8 });
    out
}

/// An explicit SSH forward can use loopback on the connecting device.
pub fn forwarded_pairing_address(value: &str) -> Option<String> {
    let address = server_address(value)?;
    let url = Url::parse(&address).ok()?;
    let host = url.host_str().unwrap_or("");
    if url.path() != "/" || host == "0.0.0.0" || host == "[::]" {
        return None;
    }
    Some(address)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_reachable_addresses_removes_duplicates_and_prefers_https_over_local_network_routes() {
        assert_eq!(
            pairing_addresses(&[
                "http://127.0.0.1:49374",
                "http://127.0.0.2:49374",
                "http://LOCALHOST:49374",
                "http://dev.localhost:49374",
                "http://[::1]:49374",
                "http://0.0.0.0:49374",
                "http://[::]:49374",
                "http://192.168.1.2:49374",
                "http://192.168.1.2:49374/",
                "https://remote.example.test/",
                "ftp://remote.example.test",
                "http://user:secret@remote.example.test",
                "https://remote.example.test/?token=secret",
                "https://remote.example.test/prefix",
                "https://remote.example.test/#secret",
            ]),
            vec![
                "https://remote.example.test".to_string(),
                "http://192.168.1.2:49374".to_string(),
            ]
        );
        assert_eq!(
            pairing_addresses(&["http://localhost:49374"]),
            Vec::<String>::new()
        );
    }

    #[test]
    fn allows_explicit_ssh_forward_without_advertising_loopback_as_network_route() {
        assert_eq!(
            forwarded_pairing_address("http://127.0.0.1:4096").as_deref(),
            Some("http://127.0.0.1:4096")
        );
        assert_eq!(
            forwarded_pairing_address("https://remote.example.test/").as_deref(),
            Some("https://remote.example.test")
        );
        for address in [
            "http://0.0.0.0:4096",
            "http://[::]:4096",
            "https://remote.example.test/prefix",
            "https://remote.example.test/#secret",
            "http://user:secret@remote.example.test",
            "ftp://host",
        ] {
            assert_eq!(forwarded_pairing_address(address), None, "addr={address}");
        }
    }
}
