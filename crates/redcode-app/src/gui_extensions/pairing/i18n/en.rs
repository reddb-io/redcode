//! 1:1 port of `packages/gui-extensions/src/pairing/i18n/en.ts`.
//! English-only UI string catalog for the `pairing` GUI extension (Rule 8: English-only).

use std::collections::BTreeMap;

pub const DICT: &[(&str, &str)] = &[
    ("command.title", "Pair device"),
    ("title", "Pairing"),
    ("connection", "Local Network"),
    (
        "local.description",
        "View connection details and a QR code to connect a device on the same network.",
    ),
    ("local.open", "Show details"),
    ("screenActive.title", "Keep screen active"),
    (
        "screenActive.description",
        "Prevent this computer’s display from sleeping while Redcode is running.",
    ),
    (
        "screenActive.error",
        "Could not update the screen activity setting. Try again.",
    ),
    (
        "description",
        "Connect another device to this machine's Redcode server.",
    ),
    ("qr", "Pairing QR code"),
    ("copyLink", "Copy link"),
    (
        "copy.error",
        "Could not copy pairing details. Try again.",
    ),
    (
        "error",
        "Could not update pairing details. Try again.",
    ),
    ("routes", "Connect with"),
    ("route.local", "Local network"),
    ("route.local.description", "Devices on the same network"),
    ("route.vpn", "VPN"),
    ("route.vpn.description", "Devices on the same VPN"),
    ("route.custom", "Custom address"),
    (
        "route.custom.description",
        "Devices that can open this address",
    ),
    ("route.other", "Network address"),
    (
        "route.other.description",
        "Devices that can reach this address",
    ),
    ("expires", "Expires in {{time}}"),
    ("refresh", "New code"),
    ("custom.title", "Custom address"),
    (
        "custom.description",
        "An address that reaches this computer from other devices, such as a VPN, tunnel, or reverse proxy URL.",
    ),
    ("custom.placeholder", "https://redcode.example.com"),
    (
        "custom.invalid",
        "Enter an HTTP or HTTPS address without a path, such as https://redcode.example.com.",
    ),
    (
        "unreachable.title",
        "Only this computer can reach the Redcode server",
    ),
    (
        "unreachable.description",
        "To pair a device on your network, run this command in a terminal, then reopen Pairing. You can also add a custom address below.",
    ),
    ("unreachable.copy", "Copy command"),
];

pub fn dict() -> BTreeMap<&'static str, &'static str> {
    DICT.iter().copied().collect()
}

pub fn lookup(key: &str) -> Option<&'static str> {
    DICT.iter().find_map(|&(k, v)| (k == key).then_some(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictionary_has_unique_non_empty_entries() {
        assert_eq!(DICT.len(), 31);
        let map = dict();
        assert_eq!(map.len(), DICT.len());
        for &(k, v) in DICT {
            assert!(!k.is_empty());
            assert!(!v.is_empty());
            assert_eq!(lookup(k), Some(v));
        }
        assert_eq!(lookup("title"), Some("Pairing"));
        assert_eq!(lookup("missing.key"), None);
    }
}
