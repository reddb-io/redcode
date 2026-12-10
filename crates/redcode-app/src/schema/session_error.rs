//! 1:1 port of `packages/schema/src/session-error.ts`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorResponseBody {
    pub body: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Error {
    pub r#type: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response: Option<ErrorResponseBody>,
    /// The provider a failed model request went to, so a wrong host, key or model can be told apart.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// The model a failed model request asked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The failed request's URL without credentials, query string or fragment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}
