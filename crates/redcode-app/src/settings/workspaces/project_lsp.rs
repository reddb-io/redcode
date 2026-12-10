//! 1:1 port of `packages/app/src/settings/workspaces/project-lsp.ts`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LspServerEntry {
    #[serde(default)]
    pub disabled: Option<bool>,
    #[serde(default)]
    pub command: Option<Vec<String>>,
    #[serde(default)]
    pub extensions: Option<Vec<String>>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LspConfigValue {
    Bool(bool),
    Servers(BTreeMap<String, LspServerEntry>),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ConfigDocumentInfo {
    #[serde(default)]
    pub lsp: Option<LspConfigValue>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ConfigEntry {
    Document {
        #[serde(skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        info: ConfigDocumentInfo,
    },
    Directory {
        path: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfiguredServer {
    pub name: String,
    pub disabled: bool,
    pub extensions: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfiguredLanguageServers {
    pub disabled: bool,
    pub servers: Vec<ConfiguredServer>,
}

pub fn configured_language_servers(entries: &[ConfigEntry]) -> ConfiguredLanguageServers {
    let mut disabled = false;
    let mut servers: BTreeMap<String, ConfiguredServer> = BTreeMap::new();

    for entry in entries {
        let ConfigEntry::Document { info, .. } = entry else {
            continue;
        };
        let Some(ref config) = info.lsp else {
            continue;
        };

        // A boolean replaces the object form, so earlier named entries no longer apply.
        match config {
            LspConfigValue::Bool(enabled) => {
                disabled = !*enabled;
                servers.clear();
            }
            LspConfigValue::Servers(map) => {
                disabled = false;
                for (name, server) in map {
                    let previous = servers.get(name);
                    let next_disabled = server
                        .disabled
                        .or_else(|| previous.map(|p| p.disabled))
                        .unwrap_or(false);
                    let next_extensions = server
                        .extensions
                        .clone()
                        .or_else(|| previous.map(|p| p.extensions.clone()))
                        .unwrap_or_default();
                    servers.insert(
                        name.clone(),
                        ConfiguredServer {
                            name: name.clone(),
                            disabled: next_disabled,
                            extensions: next_extensions,
                        },
                    );
                }
            }
        }
    }

    let mut list: Vec<ConfiguredServer> = servers.into_values().collect();
    list.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.name.cmp(&b.name))
    });

    ConfiguredLanguageServers {
        disabled,
        servers: list,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(path: Option<&str>, lsp: LspConfigValue) -> ConfigEntry {
        ConfigEntry::Document {
            path: path.map(str::to_string),
            info: ConfigDocumentInfo { lsp: Some(lsp) },
        }
    }

    fn server(
        command: Option<Vec<&str>>,
        disabled: Option<bool>,
        extensions: Option<Vec<&str>>,
    ) -> LspServerEntry {
        LspServerEntry {
            disabled,
            command: command.map(|c| c.into_iter().map(str::to_string).collect()),
            extensions: extensions.map(|e| e.into_iter().map(str::to_string).collect()),
            extra: BTreeMap::new(),
        }
    }

    fn global_entry() -> ConfigEntry {
        let mut map = BTreeMap::new();
        map.insert(
            "typescript".to_string(),
            server(
                Some(vec!["typescript-language-server", "--stdio"]),
                None,
                Some(vec![".ts", ".tsx"]),
            ),
        );
        map.insert("eslint".to_string(), server(None, Some(true), None));
        doc(Some("/config/opencode.json"), LspConfigValue::Servers(map))
    }

    #[test]
    fn merges_inherited_entries_and_project_overrides_by_name() {
        let mut project_map = BTreeMap::new();
        project_map.insert("typescript".to_string(), server(None, Some(true), None));
        project_map.insert(
            "eslint".to_string(),
            server(Some(vec!["eslint-lsp"]), Some(false), Some(vec![".js"])),
        );
        project_map.insert(
            "rust".to_string(),
            server(Some(vec!["rust-analyzer"]), None, Some(vec![".rs"])),
        );

        assert_eq!(
            configured_language_servers(&[
                global_entry(),
                ConfigEntry::Directory {
                    path: "/project/.opencode".to_string(),
                },
                doc(
                    Some("/project/opencode.jsonc"),
                    LspConfigValue::Servers(project_map)
                ),
            ]),
            ConfiguredLanguageServers {
                disabled: false,
                servers: vec![
                    ConfiguredServer {
                        name: "eslint".to_string(),
                        disabled: false,
                        extensions: vec![".js".to_string()],
                    },
                    ConfiguredServer {
                        name: "rust".to_string(),
                        disabled: false,
                        extensions: vec![".rs".to_string()],
                    },
                    ConfiguredServer {
                        name: "typescript".to_string(),
                        disabled: true,
                        extensions: vec![".ts".to_string(), ".tsx".to_string()],
                    },
                ],
            }
        );
    }

    #[test]
    fn does_not_invent_servers_for_omitted_or_boolean_only_configuration() {
        assert_eq!(
            configured_language_servers(&[]),
            ConfiguredLanguageServers {
                disabled: false,
                servers: vec![],
            }
        );
        assert_eq!(
            configured_language_servers(&[global_entry(), doc(None, LspConfigValue::Bool(false))]),
            ConfiguredLanguageServers {
                disabled: true,
                servers: vec![],
            }
        );
        assert_eq!(
            configured_language_servers(&[global_entry(), doc(None, LspConfigValue::Bool(true))]),
            ConfiguredLanguageServers {
                disabled: false,
                servers: vec![],
            }
        );
    }

    #[test]
    fn allows_named_configuration_after_disabled_parent_without_reviving_earlier_entries() {
        let mut custom_map = BTreeMap::new();
        custom_map.insert(
            "custom".to_string(),
            server(Some(vec!["custom-lsp"]), None, None),
        );
        assert_eq!(
            configured_language_servers(&[
                global_entry(),
                doc(None, LspConfigValue::Bool(false)),
                doc(None, LspConfigValue::Servers(custom_map)),
            ]),
            ConfiguredLanguageServers {
                disabled: false,
                servers: vec![ConfiguredServer {
                    name: "custom".to_string(),
                    disabled: false,
                    extensions: vec![],
                }],
            }
        );
    }
}
