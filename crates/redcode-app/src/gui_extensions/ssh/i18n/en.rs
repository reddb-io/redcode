//! 1:1 port of `packages/gui-extensions/src/ssh/i18n/en.ts`.
//! English-only UI string catalog for the `ssh` GUI extension (Rule 8: English-only).

use std::collections::BTreeMap;

pub const DICT: &[(&str, &str)] = &[
    ("label", "SSH"),
    ("placeholder", "ssh user@example.com"),
    ("add", "Add SSH server"),
    ("server.menu.label", "SSH server"),
    ("target", "Host or SSH command"),
    ("connect", "Connect"),
    ("connectTo", "Connect to {{host}}"),
    ("authenticate", "SSH authentication"),
    ("session.disconnected", "SSH connection inactive"),
    ("session.connecting", "Connecting to SSH server"),
    (
        "session.reconnectDescription",
        "Reconnect to view this session and continue working. Your remote session is preserved.",
    ),
    ("session.reconnect", "Reconnect"),
    ("trust", "Trust and connect"),
    ("continue", "Continue"),
    ("update", "Update and reconnect"),
    ("project", "Open project on {{host}}"),
    ("stage.incompatible", "Server update required"),
    (
        "error.input",
        "Enter a host or SSH connection command. Remote commands and unsupported SSH options aren’t allowed.",
    ),
    (
        "error.connection",
        "Could not establish the SSH connection. Check your network and SSH configuration.",
    ),
    (
        "error.platform",
        "This remote platform is not supported. Automatic setup requires 64-bit Windows, Linux or macOS on x64 or arm64.",
    ),
    (
        "error.version",
        "The remote service must match this Desktop version before connecting.",
    ),
    (
        "error.install",
        "Could not install the remote server. Check connectivity, disk space, and that tar is installed.",
    ),
    (
        "error.unpublished",
        "This Desktop version has no published remote server. For development builds, install and start V2 on the host, then retry.",
    ),
    (
        "error.service",
        "SSH connected, but the Redcode server did not become ready.",
    ),
    (
        "error.host-key",
        "The host’s identity could not be verified. Verify its fingerprint before updating your SSH known hosts.",
    ),
    (
        "error.ssh-missing",
        "OpenSSH was not found. Install an OpenSSH client and ensure ssh is available on PATH.",
    ),
    ("error.unavailable", "SSH is unavailable"),
    ("action.authenticate", "Authenticate"),
    ("stage.connecting", "Connecting over SSH…"),
    ("stage.checking", "Checking remote server…"),
    ("stage.downloading", "Downloading Redcode…"),
    ("stage.uploading", "Installing Redcode on the machine…"),
    ("stage.starting", "Starting remote server…"),
    ("stage.authentication", "Authentication required"),
    ("form.name", "Server name (optional)"),
    ("form.namePlaceholder", "Localhost"),
    ("form.add", "Add server"),
    ("form.connectionOptions", "Username, port and SSH key"),
    ("form.user", "SSH username (optional)"),
    ("form.port", "SSH port (optional)"),
    ("form.identity", "Private key path on this machine (optional)"),
    (
        "form.authenticationNote",
        "Leave these empty to use your SSH configuration and agent. If a password or key passphrase is needed, Redcode asks for it during connection and does not save it. Redcode checks and installs the remote server automatically.",
    ),
    ("menu.delete", "Delete"),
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
        assert_eq!(DICT.len(), 43);
        let map = dict();
        assert_eq!(map.len(), DICT.len());
        for &(k, v) in DICT {
            assert!(!k.is_empty());
            assert!(!v.is_empty());
            assert_eq!(lookup(k), Some(v));
        }
        assert_eq!(lookup("label"), Some("SSH"));
        assert_eq!(lookup("missing.key"), None);
    }
}
