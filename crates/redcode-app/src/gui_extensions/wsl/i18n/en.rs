//! 1:1 port of `packages/gui-extensions/src/wsl/i18n/en.ts`.
//! English-only UI string catalog for the `wsl` GUI extension (Rule 8: English-only).

use std::collections::BTreeMap;

pub const DICT: &[(&str, &str)] = &[
    ("server.add", "Add WSL server"),
    ("server.label", "WSL"),
    ("server.menu.label", "WSL server"),
    ("server.retryStart", "Retry start"),
    ("server.updating", "Updating…"),
    (
        "onboarding.restartRequired",
        "Windows needs a restart to finish installing WSL.",
    ),
    (
        "onboarding.distroNotInstalled",
        "{{distro}} is not installed yet.",
    ),
    (
        "onboarding.openDistroOnce",
        "Open {{distro}} once to finish setup.",
    ),
    ("onboarding.updatingOpencode", "Updating Redcode…"),
    ("onboarding.updateOpencode", "Update Redcode"),
    ("onboarding.installOpencode", "Install Redcode"),
    ("onboarding.installedDistros", "Installed distros"),
    ("onboarding.checkAgain", "Check again"),
    ("onboarding.distroStatus.ready", "Ready"),
    ("onboarding.distroStatus.checking", "Checking…"),
    (
        "onboarding.distroStatus.opencodeMissing",
        "Redcode not installed",
    ),
    (
        "onboarding.distroStatus.missingTools",
        "Missing bash, curl",
    ),
    (
        "onboarding.distroStatus.unsupported",
        "Unsupported · Use WSL 2",
    ),
    ("onboarding.needAnotherDistro", "Need another distro?"),
    (
        "onboarding.needAnotherDistroHint",
        "Install a Linux distribution from the WSL catalog",
    ),
    ("onboarding.wslNotInstalled.title", "WSL not installed"),
    (
        "onboarding.wslNotInstalled.description",
        "WSL (Windows Subsystem for Linux) is required before Redcode can add a WSL server",
    ),
    ("onboarding.wslUnavailable.title", "WSL unavailable"),
    (
        "onboarding.wslUnavailable.description",
        "Redcode could not verify WSL on this machine.",
    ),
    ("onboarding.installWsl", "Install WSL"),
    (
        "onboarding.windowsRestartRequired",
        "Restart Windows to finish installing WSL, then reopen Redcode.",
    ),
    (
        "onboarding.allDistrosAdded",
        "All installed distros are already added.",
    ),
    ("onboarding.noDistros", "No distros detected yet."),
    ("onboarding.installDistro", "Install distro"),
    ("onboarding.searchDistros", "Search distros"),
    ("onboarding.adding", "Adding…"),
    ("error.unavailable", "WSL is unavailable"),
    (
        "error.listInstalled",
        "Failed to list installed WSL distros",
    ),
    ("error.listOnline", "Failed to list online WSL distros"),
    ("error.executeDistro", "Cannot execute commands in distro"),
    ("error.installWsl", "WSL installation failed"),
    ("error.installDistro", "Failed to install distro: {{distro}}"),
    ("error.installOpencode", "Redcode installation failed"),
    ("error.alreadyAdded", "{{distro}} is already added"),
    (
        "error.opencodeMissing",
        "Redcode is not installed in this distro",
    ),
    (
        "error.opencodeCannotRun",
        "Redcode is installed but could not run",
    ),
    (
        "error.opencodeNotInstalled",
        "Redcode is not installed in {{distro}}",
    ),
    (
        "error.updateVersion",
        "Redcode update finished but {{distro}} still reports {{installed}}; expected {{expected}}",
    ),
    ("error.noVersion", "no version"),
    (
        "error.serverExited",
        "WSL server exited after startup (code={{code}} signal={{signal}})",
    ),
    (
        "error.serverExitedBeforeHealthy",
        "WSL server exited before becoming healthy (code={{code}} signal={{signal}}){{output}}",
    ),
    (
        "error.healthTimeout",
        "Sidecar for {{distro}} health check timed out after {{timeout}}ms",
    ),
    (
        "error.commandTimeout",
        "{{command}} {{args}} timed out after {{timeout}}ms",
    ),
    ("error.failedPort", "Failed to get port"),
    ("menu.remove", "Remove"),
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
        assert_eq!(DICT.len(), 50);
        let map = dict();
        assert_eq!(map.len(), DICT.len());
        for &(k, v) in DICT {
            assert!(!k.is_empty());
            assert!(!v.is_empty());
            assert_eq!(lookup(k), Some(v));
        }
        assert_eq!(lookup("server.label"), Some("WSL"));
        assert_eq!(lookup("missing.key"), None);
    }
}
