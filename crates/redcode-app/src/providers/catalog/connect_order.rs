//! 1:1 port of `packages/app/src/providers/catalog/connect-order.ts`.

use crate::util::integration_order::{Integration, compare};

/// Fuzzy subsequence match (case-insensitive) matching `fuzzysort.go` semantics for filtering.
pub fn fuzzy_subsequence_match(query: &str, candidate: &str) -> bool {
    let mut needle = query.chars().flat_map(char::to_lowercase);
    let Some(mut target) = needle.next() else {
        return true;
    };
    for ch in candidate.chars().flat_map(char::to_lowercase) {
        if ch == target {
            match needle.next() {
                Some(next) => target = next,
                None => return true,
            }
        }
    }
    false
}

/// The connect list as the TUI orders it: connected first, then popular providers (RedRouter and 9router
/// leading), then everything else. MCP servers sign in from the MCP settings instead. A search keeps that
/// order and only drops what does not match.
pub fn connect_options(list: &[Integration], query: &str) -> Vec<Integration> {
    let mut ordered: Vec<Integration> = list
        .iter()
        .filter(|integration| {
            integration
                .metadata
                .as_ref()
                .and_then(|m| m.get("source"))
                .and_then(serde_json::Value::as_str)
                != Some("mcp")
        })
        .cloned()
        .collect();
    ordered.sort_by(compare);

    let needle = query.trim();
    if needle.is_empty() {
        return ordered;
    }

    ordered
        .into_iter()
        .filter(|item| {
            fuzzy_subsequence_match(needle, &item.name) || fuzzy_subsequence_match(needle, &item.id)
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderSummary {
    pub id: String,
    pub integration_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelSummary {
    pub provider_id: String,
    pub status: Option<String>,
}

/// The provider a connected integration lists models under, preferring one that has models.
pub fn connected_provider_id(
    providers: &[ProviderSummary],
    models: &[ModelSummary],
    integration_id: &str,
) -> Option<String> {
    let matches: Vec<&ProviderSummary> = providers
        .iter()
        .filter(|p| p.integration_id.as_deref() == Some(integration_id) || p.id == integration_id)
        .collect();

    matches
        .iter()
        .find(|p| {
            models
                .iter()
                .any(|m| m.provider_id == p.id && m.status.as_deref() != Some("deprecated"))
        })
        .or_else(|| matches.first())
        .map(|p| p.id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::integration_order::IntegrationConnectionRef;
    use serde_json::{Map, json};

    fn integration(
        id: &str,
        name: &str,
        source: Option<&str>,
        connections: Vec<IntegrationConnectionRef>,
    ) -> Integration {
        let metadata = source.map(|s| {
            let mut m = Map::new();
            m.insert("source".into(), json!(s));
            m
        });
        Integration {
            id: id.into(),
            name: name.into(),
            metadata,
            connections,
        }
    }

    fn catalog() -> Vec<Integration> {
        vec![
            integration("mistral", "Mistral", None, Vec::new()),
            integration("openai", "OpenAI", None, Vec::new()),
            integration("ollama", "Ollama", None, Vec::new()),
            integration(
                "openai-compatible",
                "OpenAI-compatible endpoint",
                None,
                Vec::new(),
            ),
            integration("9router", "9router", None, Vec::new()),
            integration("red-router", "RedRouter", None, Vec::new()),
            integration("github", "GitHub", Some("mcp"), Vec::new()),
            integration(
                "anthropic",
                "Anthropic",
                None,
                vec![
                    IntegrationConnectionRef::Credential {
                        id: "cred_work".into(),
                    },
                    IntegrationConnectionRef::Credential {
                        id: "cred_home".into(),
                    },
                ],
            ),
            integration(
                "groq",
                "Groq",
                None,
                vec![IntegrationConnectionRef::Env {
                    name: "GROQ_API_KEY".into(),
                }],
            ),
        ]
    }

    fn ids(list: &[Integration]) -> Vec<&str> {
        list.iter().map(|item| item.id.as_str()).collect()
    }

    #[test]
    fn lists_connected_integrations_first_then_popular_then_rest() {
        let cat = catalog();
        assert_eq!(
            ids(&connect_options(&cat, "")),
            vec![
                "anthropic",
                "groq",
                "red-router",
                "9router",
                "openai",
                "openai-compatible",
                "mistral",
                "ollama",
            ]
        );
    }

    #[test]
    fn keeps_mcp_servers_out() {
        let cat = catalog();
        assert!(!connect_options(&cat, "").iter().any(|i| i.id == "github"));
    }

    #[test]
    fn a_search_keeps_the_list_order_and_finds_local_and_compatible_endpoints() {
        let cat = catalog();
        assert_eq!(ids(&connect_options(&cat, "ollama")), vec!["ollama"]);
        assert_eq!(
            ids(&connect_options(&cat, "compatible")),
            vec!["openai-compatible"]
        );
        assert_eq!(
            ids(&connect_options(&cat, "openai")),
            vec!["openai", "openai-compatible"]
        );
    }

    #[test]
    fn prefers_the_integrations_provider_that_lists_models() {
        assert_eq!(
            connected_provider_id(
                &[
                    ProviderSummary {
                        id: "opencode".into(),
                        integration_id: Some("opencode".into()),
                    },
                    ProviderSummary {
                        id: "console-openai".into(),
                        integration_id: Some("opencode".into()),
                    },
                ],
                &[
                    ModelSummary {
                        provider_id: "console-openai".into(),
                        status: None,
                    },
                    ModelSummary {
                        provider_id: "opencode".into(),
                        status: Some("deprecated".into()),
                    },
                ],
                "opencode",
            )
            .as_deref(),
            Some("console-openai")
        );
    }

    #[test]
    fn falls_back_to_the_first_matching_provider_or_none() {
        assert_eq!(
            connected_provider_id(
                &[ProviderSummary {
                    id: "my-endpoint".into(),
                    integration_id: Some("my-endpoint".into()),
                }],
                &[],
                "my-endpoint",
            )
            .as_deref(),
            Some("my-endpoint")
        );
        assert_eq!(connected_provider_id(&[], &[], "missing"), None);
    }
}
