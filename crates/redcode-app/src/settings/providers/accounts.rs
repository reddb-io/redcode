//! 1:1 port of `packages/app/src/settings/providers/accounts.ts`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderAccount {
    pub id: String,
    pub label: String,
    pub method: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ConnectionInfo {
    Credential(ProviderAccount),
    Env { name: String },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntegrationInfo {
    pub id: String,
    pub name: String,
    #[serde(default, deserialize_with = "method_types")]
    pub methods: Vec<String>,
    pub connections: Vec<ConnectionInfo>,
}
// The daemon advertises method descriptors. Older snapshots only stored their kinds.
fn method_types<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<String>, D::Error> {
    let methods = Vec::<serde_json::Value>::deserialize(deserializer)?;
    Ok(methods
        .iter()
        .filter_map(|m| m.get("type").unwrap_or(m).as_str().map(str::to_owned))
        .collect())
}

pub fn provider_accounts(integration: Option<&IntegrationInfo>) -> Vec<ProviderAccount> {
    let Some(integration) = integration else {
        return Vec::new();
    };
    integration
        .connections
        .iter()
        .filter_map(|connection| match connection {
            ConnectionInfo::Credential(account) => Some(account.clone()),
            ConnectionInfo::Env { .. } => None,
        })
        .collect()
}

pub fn active_provider_account(integration: Option<&IntegrationInfo>) -> Option<ProviderAccount> {
    provider_accounts(integration).into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn integration(connections: Vec<ConnectionInfo>) -> IntegrationInfo {
        IntegrationInfo {
            id: "openai".to_string(),
            name: "OpenAI".to_string(),
            methods: Vec::new(),
            connections,
        }
    }

    #[test]
    fn provider_accounts_keep_active_first_credential_order_and_ignore_env_keys() {
        let work = ProviderAccount {
            id: "cred_work".to_string(),
            label: "Work".to_string(),
            method: "key".to_string(),
        };
        let personal = ProviderAccount {
            id: "cred_personal".to_string(),
            label: "Personal".to_string(),
            method: "oauth".to_string(),
        };
        let value = integration(vec![
            ConnectionInfo::Credential(work.clone()),
            ConnectionInfo::Env {
                name: "OPENAI_API_KEY".to_string(),
            },
            ConnectionInfo::Credential(personal.clone()),
        ]);

        assert_eq!(provider_accounts(Some(&value)), vec![work.clone(), personal]);
        assert_eq!(active_provider_account(Some(&value)), Some(work));

        let env = integration(vec![ConnectionInfo::Env {
            name: "OPENAI_API_KEY".to_string(),
        }]);
        assert_eq!(provider_accounts(Some(&env)), Vec::<ProviderAccount>::new());
        assert_eq!(active_provider_account(Some(&env)), None);
        assert_eq!(provider_accounts(None), Vec::<ProviderAccount>::new());
    }
}
