//! 1:1 port of `packages/schema/src/provider-removal.ts`.

use serde::{Deserialize, Serialize};

/// The integration whose saved key also registers the router's MCP server.
const ROUTER_ID: &str = "red-router";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovedSummary {
    pub credentials: i64,
    pub config: bool,
    pub references: Vec<String>,
    pub learned_limits: i64,
    pub hidden: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Result {
    #[serde(rename = "providerID")]
    pub provider_id: String,
    pub dry_run: bool,
    pub removed: RemovedSummary,
    pub config_path: String,
    pub referencing_files: Vec<String>,
    pub env_variables: Vec<String>,
}

/// One effect of a removal, in display order. Clients render each kind in their own language.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Item {
    Credentials { count: i64 },
    Mcp,
    Config { path: String },
    Reference { name: String },
    LearnedLimits { count: i64 },
    Hidden { variables: Vec<String> },
    ReferencingFile { path: String },
}

/// Lists what a preview says a removal will do, followed by the configuration it leaves behind.
pub fn items(result: &Result) -> Vec<Item> {
    let mut out = Vec::new();
    if result.removed.credentials != 0 {
        out.push(Item::Credentials {
            count: result.removed.credentials,
        });
    }
    if result.provider_id == ROUTER_ID && result.removed.credentials != 0 {
        out.push(Item::Mcp);
    }
    if result.removed.config {
        out.push(Item::Config {
            path: result.config_path.clone(),
        });
    }
    for name in &result.removed.references {
        out.push(Item::Reference { name: name.clone() });
    }
    if result.removed.learned_limits != 0 {
        out.push(Item::LearnedLimits {
            count: result.removed.learned_limits,
        });
    }
    if result.removed.hidden {
        out.push(Item::Hidden {
            variables: result.env_variables.clone(),
        });
    }
    for path in &result.referencing_files {
        out.push(Item::ReferencingFile { path: path.clone() });
    }
    out
}

/// Whether a removal would change nothing; files that still reference the provider are left alone.
pub fn empty(result: &Result) -> bool {
    result.removed.credentials == 0
        && !result.removed.config
        && result.removed.references.is_empty()
        && result.removed.learned_limits == 0
        && !result.removed.hidden
}

/// The English line for one removal effect.
pub fn describe(item: &Item) -> String {
    match item {
        Item::Credentials { count } => format!("{count} saved credential(s)"),
        Item::Mcp => "RedRouter MCP server registered by the saved key".to_owned(),
        Item::Config { path } => format!("Global provider configuration in {path}"),
        Item::Reference { name } => format!("Reference: {name}"),
        Item::LearnedLimits { count } => format!("{count} learned model limit(s)"),
        Item::Hidden { variables } => {
            if variables.is_empty() {
                "Ambient provider will be hidden by policy".to_owned()
            } else {
                format!(
                    "Ambient provider will be hidden by policy (still set: {})",
                    variables.join(", ")
                )
            }
        }
        Item::ReferencingFile { path } => {
            format!("Other configuration still references this provider: {path}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preview() -> Result {
        Result {
            provider_id: "anthropic".into(),
            dry_run: true,
            removed: RemovedSummary::default(),
            config_path: "/home/user/.config/redcode/redcode.json".into(),
            referencing_files: Vec::new(),
            env_variables: Vec::new(),
        }
    }

    #[test]
    fn lists_every_removal_effect_in_display_order() {
        let mut result = preview();
        result.removed = RemovedSummary {
            credentials: 2,
            config: true,
            references: vec!["model".into()],
            learned_limits: 3,
            hidden: true,
        };
        result.referencing_files = vec!["/project/redcode.json".into()];
        result.env_variables = vec!["ANTHROPIC_API_KEY".into()];

        let lines: Vec<String> = items(&result).iter().map(describe).collect();
        assert_eq!(
            lines,
            vec![
                "2 saved credential(s)",
                "Global provider configuration in /home/user/.config/redcode/redcode.json",
                "Reference: model",
                "3 learned model limit(s)",
                "Ambient provider will be hidden by policy (still set: ANTHROPIC_API_KEY)",
                "Other configuration still references this provider: /project/redcode.json",
            ]
        );
        assert!(!empty(&result));
    }

    #[test]
    fn names_the_router_mcp_server_when_router_keys_are_removed() {
        let mut result = preview();
        result.provider_id = "red-router".into();
        result.removed.credentials = 1;

        assert_eq!(
            items(&result),
            vec![Item::Credentials { count: 1 }, Item::Mcp]
        );
    }

    #[test]
    fn treats_a_preview_that_only_reports_other_references_as_empty() {
        let mut result = preview();
        result.referencing_files = vec!["/project/redcode.json".into()];

        assert!(empty(&result));
        assert_eq!(
            items(&result),
            vec![Item::ReferencingFile {
                path: "/project/redcode.json".into(),
            }]
        );
    }
}
