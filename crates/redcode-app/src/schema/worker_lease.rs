//! 1:1 port of `packages/schema/src/worker-lease.ts`.

use crate::schema::schema::{AbsolutePath, NonNegativeInt, PositiveInt};
use crate::schema::session;
use crate::schema::session_message;
use serde::{Deserialize, Deserializer, Serialize, de};

fn deserialize_owner<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<String, D::Error> {
    let s = String::deserialize(deserializer)?;
    let len = s.encode_utf16().count();
    if (1..=128).contains(&len) {
        Ok(s)
    } else {
        Err(de::Error::custom(format!(
            "owner length must be in 1..=128, got {len}"
        )))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claim {
    pub directory: AbsolutePath,
    #[serde(deserialize_with = "deserialize_owner")]
    pub owner: String,
    #[serde(rename = "sessionID")]
    pub session_id: session::ID,
    #[serde(rename = "messageID")]
    pub message_id: session_message::ID,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fence {
    #[serde(deserialize_with = "deserialize_owner")]
    pub owner: String,
    #[serde(deserialize_with = "deserialize_owner")]
    pub holder: String,
    pub generation: PositiveInt,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub directory: AbsolutePath,
    #[serde(deserialize_with = "deserialize_owner")]
    pub owner: String,
    #[serde(rename = "sessionID")]
    pub session_id: session::ID,
    #[serde(rename = "messageID")]
    pub message_id: session_message::ID,
    #[serde(deserialize_with = "deserialize_owner")]
    pub holder: String,
    pub generation: PositiveInt,
    pub expires_at: PositiveInt,
    /// Remaining duration at the worker when this snapshot was produced.
    pub remaining_ms: NonNegativeInt,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Acquire {
    pub directory: AbsolutePath,
    #[serde(deserialize_with = "deserialize_owner")]
    pub owner: String,
    #[serde(rename = "sessionID")]
    pub session_id: session::ID,
    #[serde(rename = "messageID")]
    pub message_id: session_message::ID,
    #[serde(deserialize_with = "deserialize_owner")]
    pub holder: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recover: Option<Fence>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Result {
    Acquired { lease: Info },
    Held { lease: Info },
    Released { lease: Info },
    Busy,
}
