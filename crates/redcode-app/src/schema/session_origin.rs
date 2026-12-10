//! 1:1 port of `packages/schema/src/session-origin.ts`.

use crate::schema::client_presence;
use serde::{Deserialize, Serialize};

/// Reserved Session metadata key. The server preserves the first value for the Session lifetime.
pub const METADATA_KEY: &str = "redcode.origin";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub surface: client_presence::Surface,
    #[serde(rename = "clientID", skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub created_at: f64,
}
