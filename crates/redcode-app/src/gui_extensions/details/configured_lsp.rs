//! 1:1 port of `packages/gui-extensions/src/details/configured-lsp.ts`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LspServerConfig {
    #[serde(default)]
    pub disabled: Option<bool>,
    #[serde(default)]
    pub command: Option<Vec<String>>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LspSetting {
    Toggle(bool),
    Servers(BTreeMap<String, LspServerConfig>),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ConfigDocumentInfo {
    #[serde(default)]
    pub lsp: Option<LspSetting>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ConfigEntry {
    Document { info: ConfigDocumentInfo },
    Other {
        #[serde(flatten)]
        extra: BTreeMap<String, Value>,
    },
}

pub fn configured_lsps(entries: &[ConfigEntry]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();

    for entry in entries {
        let ConfigEntry::Document { info } = entry else {
            continue;
        };
        let Some(ref lsp) = info.lsp else {
            continue;
        };
        match lsp {
            LspSetting::Toggle(_) => names.clear(),
            LspSetting::Servers(servers) => {
                names.retain(|name| !servers.contains_key(name));
                for (name, server) in servers {
                    if !server.disabled.unwrap_or(false) {
                        names.push(name.clone());
                    }
                }
            }
        }
    }

    names.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)));
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc_servers(items: Vec<(&str, bool, Option<Vec<&str>>)>) -> ConfigEntry {
        let mut map = BTreeMap::new();
        for (name, disabled, command) in items {
            map.insert(
                name.to_string(),
                LspServerConfig {
                    disabled: if disabled { Some(true) } else { None },
                    command: command.map(|c| c.into_iter().map(str::to_string).collect()),
                    extra: BTreeMap::new(),
                },
            );
        }
        ConfigEntry::Document {
            info: ConfigDocumentInfo {
                lsp: Some(LspSetting::Servers(map)),
            },
        }
    }

    fn doc_toggle(enabled: bool) -> ConfigEntry {
        ConfigEntry::Document {
            info: ConfigDocumentInfo {
                lsp: Some(LspSetting::Toggle(enabled)),
            },
        }
    }

    #[test]
    fn lists_configured_lsp_names_with_project_overrides_and_no_inferred_builtins() {
        assert_eq!(
            configured_lsps(&[
                doc_servers(vec![
                    ("typescript", false, Some(vec!["typescript-language-server", "--stdio"])),
                    ("rust", false, Some(vec!["rust-analyzer"])),
                ]),
                doc_servers(vec![
                    ("typescript", true, None),
                    ("eslint", false, Some(vec!["vscode-eslint-language-server", "--stdio"])),
                ]),
            ]),
            vec!["eslint".to_string(), "rust".to_string()]
        );
        assert_eq!(configured_lsps(&[doc_toggle(true)]), Vec::<String>::new());
    }

    #[test]
    fn a_later_whole_lsp_setting_clears_earlier_names() {
        assert_eq!(
            configured_lsps(&[
                doc_servers(vec![("rust", false, Some(vec!["rust-analyzer"]))]),
                doc_toggle(false),
                doc_servers(vec![("custom", false, Some(vec!["custom-lsp"]))]),
            ]),
            vec!["custom".to_string()]
        );
    }
}
