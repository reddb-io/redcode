//! 1:1 port of `packages/app/src/session/composer/selection.ts`.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionDurableModel {
    pub id: String,
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSelectionInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<SessionDurableModel>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedComposerModel {
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(rename = "modelID")]
    pub model_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedSessionComposerSelection {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<ResolvedComposerModel>,
}

pub fn resolve_session_composer_selection(
    info: Option<&SessionSelectionInfo>,
    metadata: Option<&Map<String, Value>>,
) -> ResolvedSessionComposerSelection {
    let historical = metadata
        .and_then(|m| m.get("model"))
        .and_then(Value::as_object)
        .and_then(|model| {
            let provider_id = model.get("providerID")?.as_str()?.to_string();
            let model_id = model.get("modelID")?.as_str()?.to_string();
            let variant = model
                .get("variant")
                .and_then(Value::as_str)
                .map(str::to_string);
            Some(ResolvedComposerModel {
                provider_id,
                model_id,
                variant,
            })
        });

    let agent = info
        .and_then(|i| i.agent.clone())
        .or_else(|| metadata.and_then(|m| m.get("agent")?.as_str().map(str::to_string)));

    let model = info
        .and_then(|i| i.model.as_ref())
        .map(|m| ResolvedComposerModel {
            provider_id: m.provider_id.clone(),
            model_id: m.id.clone(),
            variant: m.variant.clone(),
        })
        .or(historical);

    ResolvedSessionComposerSelection { agent, model }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn prefers_durable_session_state_over_historical_message_metadata() {
        let info = SessionSelectionInfo {
            agent: Some("build".to_string()),
            model: Some(SessionDurableModel {
                id: "claude".to_string(),
                provider_id: "anthropic".to_string(),
                variant: None,
            }),
        };
        let meta = json!({
            "agent": "review",
            "model": { "modelID": "gpt", "providerID": "openai" }
        })
        .as_object()
        .cloned()
        .unwrap();

        assert_eq!(
            resolve_session_composer_selection(Some(&info), Some(&meta)),
            ResolvedSessionComposerSelection {
                agent: Some("build".to_string()),
                model: Some(ResolvedComposerModel {
                    model_id: "claude".to_string(),
                    provider_id: "anthropic".to_string(),
                    variant: None,
                }),
            }
        );
    }

    #[test]
    fn falls_back_to_historical_metadata_while_durable_state_is_unavailable() {
        let meta = json!({
            "agent": "review",
            "model": { "modelID": "gpt", "providerID": "openai", "variant": "high" }
        })
        .as_object()
        .cloned()
        .unwrap();

        assert_eq!(
            resolve_session_composer_selection(None, Some(&meta)),
            ResolvedSessionComposerSelection {
                agent: Some("review".to_string()),
                model: Some(ResolvedComposerModel {
                    model_id: "gpt".to_string(),
                    provider_id: "openai".to_string(),
                    variant: Some("high".to_string()),
                }),
            }
        );
    }
}
