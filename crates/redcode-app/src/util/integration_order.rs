//! 1:1 port of `packages/util/src/integration-order.ts`.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::cmp::Ordering;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IntegrationConnectionRef {
    Credential { id: String },
    Env { name: String },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Integration {
    pub id: String,
    pub name: String,
    pub metadata: Option<Map<String, Value>>,
    pub connections: Vec<IntegrationConnectionRef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum IntegrationCategory {
    Connected,
    Popular,
    #[serde(rename = "MCP")]
    Mcp,
    Services,
}

impl IntegrationCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Connected => "Connected",
            Self::Popular => "Popular",
            Self::Mcp => "MCP",
            Self::Services => "Services",
        }
    }

    fn rank(self) -> u8 {
        match self {
            Self::Connected => 0,
            Self::Popular => 1,
            Self::Mcp => 2,
            Self::Services => 3,
        }
    }
}

fn priority(id: &str) -> Option<usize> {
    match id {
        "red-router" => Some(0),
        "9router" => Some(1),
        "opencode-go" => Some(2),
        "opencode" => Some(3),
        "openai" => Some(4),
        "github-copilot" => Some(5),
        "anthropic" => Some(6),
        "google" => Some(7),
        "openai-compatible" => Some(8),
        _ => None,
    }
}

/// Where a provider or integration id sits among the popular ones; anything else ranks after them.
pub fn provider_rank(id: &str) -> usize {
    priority(id).unwrap_or(99)
}

pub fn category(integration: &Integration) -> IntegrationCategory {
    if !integration.connections.is_empty() {
        return IntegrationCategory::Connected;
    }
    if priority(&integration.id).is_some() {
        return IntegrationCategory::Popular;
    }
    if integration
        .metadata
        .as_ref()
        .and_then(|m| m.get("source"))
        .and_then(Value::as_str)
        == Some("mcp")
    {
        return IntegrationCategory::Mcp;
    }
    IntegrationCategory::Services
}

fn locale_cmp(a: &str, b: &str) -> Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| a.cmp(b))
}

/// Keep sections contiguous: grouped pickers must preserve the same order as flat pickers.
pub fn compare(a: &Integration, b: &Integration) -> Ordering {
    category(a)
        .rank()
        .cmp(&category(b).rank())
        .then_with(|| provider_rank(&a.id).cmp(&provider_rank(&b.id)))
        .then_with(|| locale_cmp(&a.name, &b.name))
        .then_with(|| locale_cmp(&a.id, &b.id))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvaluatorTarget {
    pub transport: String,
    pub base_url: String,
    pub credential_id: Option<String>,
}

pub trait EvaluatorOption {
    fn name(&self) -> &str;
    fn configured(&self) -> bool;
    fn evaluator(&self) -> &EvaluatorTarget;
}

pub fn evaluators<T: EvaluatorOption + Clone>(
    options: &[T],
    integrations: &[Integration],
) -> Vec<T> {
    let active: HashSet<&str> = integrations
        .iter()
        .filter_map(|integration| match integration.connections.first() {
            Some(IntegrationConnectionRef::Credential { id }) => Some(id.as_str()),
            _ => None,
        })
        .collect();

    let rank = |option: &T| -> u8 {
        match option.evaluator().credential_id.as_deref() {
            None | Some("") => 1,
            Some(id) if active.contains(id) => 1,
            Some(_) => 0,
        }
    };

    let mut sorted = options.to_vec();
    sorted.sort_by(|a, b| {
        rank(b)
            .cmp(&rank(a))
            .then_with(|| u8::from(b.configured()).cmp(&u8::from(a.configured())))
            .then_with(|| {
                provider_rank(&a.evaluator().transport).cmp(&provider_rank(&b.evaluator().transport))
            })
            .then_with(|| locale_cmp(a.name(), b.name()))
            .then_with(|| locale_cmp(&a.evaluator().base_url, &b.evaluator().base_url))
            .then_with(|| {
                locale_cmp(
                    a.evaluator().credential_id.as_deref().unwrap_or(""),
                    b.evaluator().credential_id.as_deref().unwrap_or(""),
                )
            })
    });
    sorted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct TestEvaluator {
        name: String,
        configured: bool,
        evaluator: EvaluatorTarget,
    }

    impl EvaluatorOption for TestEvaluator {
        fn name(&self) -> &str {
            &self.name
        }
        fn configured(&self) -> bool {
            self.configured
        }
        fn evaluator(&self) -> &EvaluatorTarget {
            &self.evaluator
        }
    }

    #[test]
    fn ranks_categories_and_popular_providers_consistently() {
        assert_eq!(provider_rank("red-router"), 0);
        assert_eq!(provider_rank("openai-compatible"), 8);
        assert_eq!(provider_rank("custom-provider"), 99);

        let connected = Integration {
            id: "custom".into(),
            name: "Custom".into(),
            metadata: None,
            connections: vec![IntegrationConnectionRef::Credential {
                id: "cred_1".into(),
            }],
        };
        let popular = Integration {
            id: "openai".into(),
            name: "OpenAI".into(),
            metadata: None,
            connections: vec![],
        };
        let mut mcp_meta = Map::new();
        mcp_meta.insert("source".into(), Value::String("mcp".into()));
        let mcp = Integration {
            id: "figma".into(),
            name: "Figma".into(),
            metadata: Some(mcp_meta),
            connections: vec![],
        };
        let service = Integration {
            id: "other".into(),
            name: "Other".into(),
            metadata: None,
            connections: vec![],
        };

        assert_eq!(category(&connected), IntegrationCategory::Connected);
        assert_eq!(category(&popular), IntegrationCategory::Popular);
        assert_eq!(category(&mcp), IntegrationCategory::Mcp);
        assert_eq!(category(&service), IntegrationCategory::Services);

        let mut list = [service, mcp, popular, connected];
        list.sort_by(compare);
        let ids: Vec<&str> = list.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, vec!["custom", "openai", "figma", "other"]);
    }

    #[test]
    fn sorts_evaluators_with_active_credentials_and_configured_first() {
        let integrations = vec![Integration {
            id: "red-router".into(),
            name: "RedRouter".into(),
            metadata: None,
            connections: vec![IntegrationConnectionRef::Credential {
                id: "cred_active".into(),
            }],
        }];
        let options = vec![
            TestEvaluator {
                name: "Inactive".into(),
                configured: true,
                evaluator: EvaluatorTarget {
                    transport: "red-router".into(),
                    base_url: "https://a".into(),
                    credential_id: Some("cred_stale".into()),
                },
            },
            TestEvaluator {
                name: "OpenAI".into(),
                configured: false,
                evaluator: EvaluatorTarget {
                    transport: "openai".into(),
                    base_url: "https://b".into(),
                    credential_id: None,
                },
            },
            TestEvaluator {
                name: "Active RedRouter".into(),
                configured: true,
                evaluator: EvaluatorTarget {
                    transport: "red-router".into(),
                    base_url: "https://c".into(),
                    credential_id: Some("cred_active".into()),
                },
            },
        ];
        let sorted = evaluators(&options, &integrations);
        let names: Vec<&str> = sorted.iter().map(|o| o.name.as_str()).collect();
        assert_eq!(names, vec!["Active RedRouter", "OpenAI", "Inactive"]);
    }
}
