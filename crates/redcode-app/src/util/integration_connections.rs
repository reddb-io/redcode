//! 1:1 port of `packages/util/src/integration-connections.ts`.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Connection {
    Credential { id: String, label: String },
    Env { name: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectionRef {
    Credential { id: String },
    Env { name: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectMethod {
    pub r#type: String,
    pub id: Option<String>,
    pub label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExecutorAccount {
    pub label: Option<String>,
    pub method: Option<String>,
    pub plan: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelAuthRoute {
    Api,
    ChatGpt,
}

impl ModelAuthRoute {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Api => "api",
            Self::ChatGpt => "chatgpt",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Api => "Direct model API · billed to your API account",
            Self::ChatGpt => "ChatGPT subscription · Redcode session",
        }
    }
}

pub const MODEL_AUTH_ROUTE_DESCRIPTION_API: &str = "Direct model API · billed to your API account";
pub const MODEL_AUTH_ROUTE_DESCRIPTION_CHATGPT: &str = "ChatGPT subscription · Redcode session";

/// The methods a person can start, keys last; environment discovery is not one.
pub fn connect_methods<M: Clone>(methods: &[M], method_type: impl Fn(&M) -> &str) -> Vec<M> {
    let mut filtered: Vec<M> = methods
        .iter()
        .filter(|m| method_type(m) != "env")
        .cloned()
        .collect();
    filtered.sort_by_key(|m| u8::from(method_type(m) == "key"));
    filtered
}

pub fn model_auth_route(
    integration_id: &str,
    method_type: Option<&str>,
    method_id: Option<&str>,
) -> Option<ModelAuthRoute> {
    if (integration_id == "openai" || integration_id == "anthropic") && method_type == Some("key") {
        return Some(ModelAuthRoute::Api);
    }
    if integration_id == "openai"
        && method_type == Some("oauth")
        && matches!(
            method_id,
            Some("chatgpt-token-sharing" | "chatgpt-browser" | "chatgpt-headless")
        )
    {
        return Some(ModelAuthRoute::ChatGpt);
    }
    None
}

pub fn model_account_label(
    connections: Option<&[Connection]>,
    reference: Option<&ConnectionRef>,
) -> Option<String> {
    let reference = reference?;
    match reference {
        ConnectionRef::Env { name } => Some(format!("${name}")),
        ConnectionRef::Credential { id } => connections?.iter().find_map(|item| match item {
            Connection::Credential {
                id: item_id,
                label,
            } if item_id == id => Some(label.clone()),
            _ => None,
        }),
    }
}

pub fn executor_account_label(account: Option<&ExecutorAccount>) -> Option<String> {
    let account = account?;
    let method = account.method.as_deref().map(|m| match m {
        "chatgpt" => "ChatGPT",
        "claude.ai" => "Claude",
        "api_key" => "API key",
        other => other,
    });
    let mut parts: Vec<&str> = Vec::new();
    if let Some(m) = method
        && !m.is_empty()
    {
        parts.push(m);
    }
    if let Some(plan) = account.plan.as_deref()
        && !plan.is_empty()
    {
        parts.push(plan);
    }
    let identity = parts.join(" ");
    match account.label.as_deref() {
        None | Some("") => {
            if identity.is_empty() {
                None
            } else {
                Some(identity)
            }
        }
        Some(label) => {
            if identity.is_empty() {
                Some(label.to_owned())
            } else {
                Some(format!("{label} ({identity})"))
            }
        }
    }
}

/// Saved credentials, the active one first.
pub fn credential_connections(connections: &[Connection]) -> Vec<&Connection> {
    connections
        .iter()
        .filter(|c| matches!(c, Connection::Credential { .. }))
        .collect()
}

/// Every connection in words: credential labels and `$VARIABLE` names.
pub fn connection_summary(connections: &[Connection]) -> String {
    connections
        .iter()
        .map(|connection| match connection {
            Connection::Credential { label, .. } => label.clone(),
            Connection::Env { name } => format!("${name}"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offers_key_and_oauth_methods_but_not_environment_discovery() {
        let methods = vec![
            ConnectMethod {
                r#type: "env".into(),
                id: None,
                label: None,
            },
            ConnectMethod {
                r#type: "key".into(),
                id: None,
                label: Some("API key".into()),
            },
            ConnectMethod {
                r#type: "oauth".into(),
                id: Some("account".into()),
                label: Some("Account".into()),
            },
        ];
        let types: Vec<String> = connect_methods(&methods, |m| &m.r#type)
            .into_iter()
            .map(|m| m.r#type)
            .collect();
        assert_eq!(types, vec!["oauth", "key"]);
    }

    #[test]
    fn returns_removable_credential_connections_only() {
        let connections = vec![
            Connection::Env {
                name: "EXAMPLE_KEY".into(),
            },
            Connection::Credential {
                id: "cred_1".into(),
                label: "Work".into(),
            },
        ];
        let creds = credential_connections(&connections);
        assert_eq!(creds.len(), 1);
        assert_eq!(
            creds[0],
            &Connection::Credential {
                id: "cred_1".into(),
                label: "Work".into(),
            }
        );
    }

    #[test]
    fn identifies_direct_apis_and_chatgpt_sign_ins_without_guessing_for_other_methods() {
        assert_eq!(
            model_auth_route("openai", Some("key"), None),
            Some(ModelAuthRoute::Api)
        );
        assert_eq!(
            model_auth_route("anthropic", Some("key"), None),
            Some(ModelAuthRoute::Api)
        );
        assert_eq!(
            model_auth_route("openai", Some("oauth"), Some("chatgpt-token-sharing")),
            Some(ModelAuthRoute::ChatGpt)
        );
        assert_eq!(
            model_auth_route("openai", Some("oauth"), Some("chatgpt-headless")),
            Some(ModelAuthRoute::ChatGpt)
        );
        assert_eq!(
            model_auth_route("openai", Some("oauth"), Some("other-login")),
            None
        );
        assert_eq!(model_auth_route("anthropic", Some("env"), None), None);
    }

    #[test]
    fn shows_credential_labels_and_environment_variables() {
        let connections = vec![
            Connection::Credential {
                id: "cred_1".into(),
                label: "Work".into(),
            },
            Connection::Env {
                name: "EXAMPLE_KEY".into(),
            },
        ];
        assert_eq!(connection_summary(&connections), "Work, $EXAMPLE_KEY");
    }
}
