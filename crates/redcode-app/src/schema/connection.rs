//! 1:1 port of `packages/schema/src/connection.ts`.

use crate::schema::credential;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CredentialMethod {
    Key,
    Oauth,
    External,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CredentialInfo {
    pub id: credential::ID,
    pub label: String,
    pub method: CredentialMethod,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvInfo {
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Info {
    Credential(CredentialInfo),
    Env(EnvInfo),
}

/// Stable access identity; labels and refreshed OAuth tokens are not part of a selection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Ref {
    Credential { id: credential::ID },
    Env(EnvInfo),
}
