//! 1:1 port of `packages/schema/src/provider.ts`.

use crate::schema::event::{Definition, ephemeral, inventory};
use crate::schema::integration;
use crate::schema::router;
use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ID(pub String);

impl ID {
    pub fn make(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn opencode() -> Self {
        Self::make("opencode")
    }

    pub fn anthropic() -> Self {
        Self::make("anthropic")
    }

    pub fn openai() -> Self {
        Self::make("openai")
    }

    pub fn google() -> Self {
        Self::make("google")
    }

    pub fn google_vertex() -> Self {
        Self::make("google-vertex")
    }

    pub fn github_copilot() -> Self {
        Self::make("github-copilot")
    }

    pub fn amazon_bedrock() -> Self {
        Self::make("amazon-bedrock")
    }

    pub fn azure() -> Self {
        Self::make("azure")
    }

    pub fn openrouter() -> Self {
        Self::make("openrouter")
    }

    pub fn mistral() -> Self {
        Self::make("mistral")
    }

    pub fn gitlab() -> Self {
        Self::make("gitlab")
    }
}

impl From<&str> for ID {
    fn from(value: &str) -> Self {
        Self(value.to_string())
    }
}

impl From<String> for ID {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl fmt::Display for ID {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

pub struct Event;

impl Event {
    pub fn updated() -> Definition {
        ephemeral("provider.updated", None, json!({}))
    }

    pub fn definitions() -> Vec<Definition> {
        inventory(vec![Self::updated()])
    }
}

pub type Package = String;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Activation {
    Auto,
    Enabled,
    Disabled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Compaction {
    Summary,
    Native,
}

/// `"websocket"` on a route without a WebSocket channel warns and falls back to HTTP.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    Http,
    Websocket,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogStatus {
    Loading,
    Ready,
    Stale,
    Error,
}

/// Account-specific discovery state. A cached inventory is not evidence of a successful generation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub status: CatalogStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http_status: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(rename = "requestID", skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
}

/// Finite millisecond duration or `false` to disable the timeout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TimeoutSetting {
    Ms(f64),
    Disabled,
}

impl Serialize for TimeoutSetting {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Ms(value) => serializer.serialize_f64(*value),
            Self::Disabled => serializer.serialize_bool(false),
        }
    }
}

impl<'de> Deserialize<'de> for TimeoutSetting {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TimeoutVisitor;

        impl<'de> Visitor<'de> for TimeoutVisitor {
            type Value = TimeoutSetting;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a finite number or false")
            }

            fn visit_bool<E: de::Error>(self, value: bool) -> Result<Self::Value, E> {
                if !value {
                    Ok(TimeoutSetting::Disabled)
                } else {
                    Err(E::custom("expected false or a finite number"))
                }
            }

            fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
                Ok(TimeoutSetting::Ms(value as f64))
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
                Ok(TimeoutSetting::Ms(value as f64))
            }

            fn visit_f64<E: de::Error>(self, value: f64) -> Result<Self::Value, E> {
                if value.is_finite() {
                    Ok(TimeoutSetting::Ms(value))
                } else {
                    Err(E::custom("timeout must be a finite number"))
                }
            }
        }

        deserializer.deserialize_any(TimeoutVisitor)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<TimeoutSetting>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header_timeout: Option<TimeoutSetting>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chunk_timeout: Option<TimeoutSetting>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compaction: Option<Compaction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transport: Option<Transport>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Overlays {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<Settings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headers: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<Map<String, Value>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Request {
    #[serde(default)]
    pub settings: Settings,
    pub headers: BTreeMap<String, String>,
    pub body: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub id: ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub canonical: Option<ID>,
    #[serde(rename = "integrationID", skip_serializing_if = "Option::is_none")]
    pub integration_id: Option<integration::ID>,
    pub name: String,
    pub activation: Activation,
    pub package: Package,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub router: Option<router::Connection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog: Option<Catalog>,
    #[serde(flatten)]
    pub overlays: Overlays,
}

impl Info {
    pub fn empty(id: ID) -> Self {
        let name = id.0.clone();
        Self {
            id,
            canonical: None,
            integration_id: None,
            name,
            activation: Activation::Auto,
            package: String::new(),
            router: None,
            catalog: None,
            overlays: Overlays::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_ids_and_empty_info() {
        assert_eq!(ID::google_vertex().as_str(), "google-vertex");
        assert_eq!(ID::github_copilot().as_str(), "github-copilot");
        assert_eq!(ID::amazon_bedrock().as_str(), "amazon-bedrock");

        let info = Info::empty(ID::openai());
        assert_eq!(info.id, ID::openai());
        assert_eq!(info.name, "openai");
        assert_eq!(info.activation, Activation::Auto);
        assert_eq!(info.package, "");
        let v = serde_json::to_value(&info).unwrap();
        assert_eq!(
            v,
            json!({
                "id": "openai",
                "name": "openai",
                "activation": "auto",
                "package": ""
            })
        );
    }

    #[test]
    fn timeout_setting_round_trip_and_rejects_true() {
        let s: Settings = serde_json::from_value(json!({
            "timeout": false,
            "headerTimeout": 15000,
            "compaction": { "type": "native" },
            "transport": "websocket",
            "custom": "value"
        }))
        .unwrap();
        assert_eq!(s.timeout, Some(TimeoutSetting::Disabled));
        assert_eq!(s.header_timeout, Some(TimeoutSetting::Ms(15000.0)));
        assert_eq!(s.compaction, Some(Compaction::Native));
        assert_eq!(s.transport, Some(Transport::Websocket));
        assert_eq!(s.extra.get("custom"), Some(&json!("value")));

        assert!(serde_json::from_value::<Settings>(json!({ "timeout": true })).is_err());
    }
}
