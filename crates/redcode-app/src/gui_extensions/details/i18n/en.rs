//! 1:1 port of `packages/gui-extensions/src/details/i18n/en.ts`.
//! English-only UI string catalog for the `details` GUI extension (Rule 8: English-only).

use std::collections::BTreeMap;

pub const DICT: &[(&str, &str)] = &[
    ("title", "Session details"),
    ("tooltip", "Summary"),
    ("command.toggle", "Toggle summary"),
    ("noBranch", "No branch"),
    ("move.title", "Move to worktree"),
    ("move.menu", "Move session to"),
    ("move.failed", "Failed to move session"),
    ("server", "Extensions"),
    ("mcp", "MCP"),
    ("mcp.title", "Configured MCP servers"),
    ("mcp.empty", "No MCP servers configured"),
    ("plugins", "Plugins"),
    ("plugins.configured", "Configured plugins"),
    ("plugins.empty", "No plugins configured"),
    ("skills", "Skills"),
    ("skills.configured", "Configured skills"),
    ("skills.empty", "No skills configured"),
    ("lsp", "LSP"),
    ("lsp.configured", "Configured LSPs"),
    ("lsp.empty", "No LSP servers configured"),
    ("failed", "Failed"),
    ("retry", "Retry"),
    ("connecting", "Connecting…"),
    ("needsAuth", "Sign in required"),
    ("configure", "Configuration file"),
    ("copyConfigPath", "Copy configuration file path"),
    ("configFileMissing", "No configuration file found"),
    ("loadingChanges", "Loading changes…"),
    ("noChanges", "No changes"),
    ("basedOn", "Based on {{branch}}"),
    ("workspace.local", "Local repository"),
    ("workspace.existing", "Worktree"),
    ("workspace.new", "New worktree"),
    (
        "mcp.interactiveAuth",
        "MCP server {{name}} requires an interactive authentication form",
    ),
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
        assert_eq!(DICT.len(), 34);
        let map = dict();
        assert_eq!(map.len(), DICT.len());
        for &(k, v) in DICT {
            assert!(!k.is_empty());
            assert!(!v.is_empty());
            assert_eq!(lookup(k), Some(v));
        }
        assert_eq!(lookup("title"), Some("Session details"));
        assert_eq!(lookup("missing.key"), None);
    }
}
