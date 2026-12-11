//! 1:1 port of `packages/app/src/providers/catalog/plugin.ts`.

use serde::{Deserialize, Serialize};

/// Plugin source discriminant matching `Plugin.Source` in `packages/schema/src/plugin.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum PluginSource {
    Builtin,
    Package {
        target: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        version: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        outdated: Option<bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        updating: Option<bool>,
    },
    Local {
        path: String,
    },
    Sdk,
}

/// Plugin capability flags matching `Plugin.Features`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginFeatures {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tui: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rpc: Option<bool>,
}

/// Plugin load state matching `Plugin.State`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum PluginState {
    Active,
    Failed {
        error: String,
        #[serde(rename = "ref", skip_serializing_if = "Option::is_none")]
        reference: Option<String>,
    },
}

/// Plugin descriptor matching `PluginInfo` from `@opencode/client`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub source: PluginSource,
    #[serde(default)]
    pub features: PluginFeatures,
    pub state: PluginState,
}

pub fn plugin_label(plugin: &PluginInfo) -> String {
    if let Some(id) = plugin.id.as_deref()
        && !id.is_empty()
    {
        return id.to_owned();
    }

    match &plugin.source {
        PluginSource::Package { target, .. } => target.clone(),
        PluginSource::Local { path } => path.clone(),
        PluginSource::Builtin => "builtin".to_owned(),
        PluginSource::Sdk => "sdk".to_owned(),
    }
}

pub fn plugin_labels(plugins: &[PluginInfo]) -> Vec<String> {
    plugins
        .iter()
        .filter(|plugin| !matches!(plugin.source, PluginSource::Builtin))
        .map(plugin_label)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin(id: Option<&str>, source: PluginSource) -> PluginInfo {
        PluginInfo {
            id: id.map(str::to_owned),
            source,
            features: PluginFeatures::default(),
            state: PluginState::Active,
        }
    }

    #[test]
    fn resolves_labels_by_id_then_source_specific_field() {
        let with_id = plugin(
            Some("custom-id"),
            PluginSource::Package {
                target: "@acme/plugin".to_owned(),
                version: Some("1.0.0".to_owned()),
                outdated: None,
                updating: None,
            },
        );
        assert_eq!(plugin_label(&with_id), "custom-id");

        let pkg = plugin(
            None,
            PluginSource::Package {
                target: "@acme/plugin".to_owned(),
                version: None,
                outdated: None,
                updating: None,
            },
        );
        assert_eq!(plugin_label(&pkg), "@acme/plugin");

        let local = plugin(
            Some(""),
            PluginSource::Local {
                path: "/plugins/local.ts".to_owned(),
            },
        );
        assert_eq!(plugin_label(&local), "/plugins/local.ts");

        let sdk = plugin(None, PluginSource::Sdk);
        assert_eq!(plugin_label(&sdk), "sdk");

        let builtin = plugin(None, PluginSource::Builtin);
        assert_eq!(plugin_label(&builtin), "builtin");
    }

    #[test]
    fn filters_out_builtin_plugins_when_listing_labels() {
        let plugins = vec![
            plugin(Some("core"), PluginSource::Builtin),
            plugin(
                None,
                PluginSource::Package {
                    target: "@acme/alpha".to_owned(),
                    version: None,
                    outdated: None,
                    updating: None,
                },
            ),
            plugin(
                None,
                PluginSource::Local {
                    path: "./local-plugin".to_owned(),
                },
            ),
            plugin(None, PluginSource::Sdk),
        ];

        assert_eq!(
            plugin_labels(&plugins),
            vec!["@acme/alpha", "./local-plugin", "sdk"]
        );
    }
}
