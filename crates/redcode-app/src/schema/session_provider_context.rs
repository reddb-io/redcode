//! 1:1 port of `packages/schema/src/session-provider-context.ts`.

use crate::schema::provider;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use serde_json::Value;

/// Exact producing model/deployment and route identity, never credentials or a connection ID.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provenance {
    /// Hash of the selected access identity; native state cannot move between accounts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<String>,
    #[serde(rename = "providerID")]
    pub provider_id: provider::ID,
    pub provider: String,
    #[serde(rename = "modelID")]
    pub model_id: String,
    pub route: String,
    pub protocol: String,
    /// Digest of the configured endpoint; raw URLs and query values are not persisted.
    pub endpoint: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Version1;

impl Serialize for Version1 {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u8(1)
    }
}

impl<'de> Deserialize<'de> for Version1 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let v = i64::deserialize(deserializer)?;
        if v == 1 {
            Ok(Self)
        } else {
            Err(de::Error::custom(format!("expected version 1, got {v}")))
        }
    }
}

/// Core validates the versioned canonical AI Message[] payload on installation and replay.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Info {
    pub version: Version1,
    pub provenance: Provenance,
    pub messages: Value,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn round_trips_version_1_and_rejects_other_versions() {
        let raw = json!({
            "version": 1,
            "provenance": {
                "providerID": "openai",
                "provider": "openai",
                "modelID": "gpt-5.4",
                "route": "responses",
                "protocol": "http",
                "endpoint": "sha256:abc"
            },
            "messages": []
        });
        let info: Info = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(serde_json::to_value(&info).unwrap(), raw);

        let bad = json!({
            "version": 2,
            "provenance": {
                "providerID": "openai",
                "provider": "openai",
                "modelID": "gpt-5.4",
                "route": "responses",
                "protocol": "http",
                "endpoint": "sha256:abc"
            },
            "messages": []
        });
        assert!(serde_json::from_value::<Info>(bad).is_err());
    }
}
