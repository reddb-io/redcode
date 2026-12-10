//! 1:1 port of `packages/schema/src/credential.ts`.

use crate::schema::event::{Definition, ephemeral, inventory};
use crate::schema::form;
use crate::schema::identifier::ascending;
use crate::schema::integration_id::{IntegrationID, IntegrationMethodID};
use crate::schema::schema::NonNegativeInt;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as JsonValue, json};
use std::fmt;

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ID(pub String);

impl ID {
    pub fn create() -> Self {
        Self(format!("cred_{}", ascending()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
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
        ephemeral(
            "credential.updated",
            None,
            json!({
                "integrationID": "IntegrationID?",
                "credentialID": "Credential.ID?"
            }),
        )
    }

    pub fn switched() -> Definition {
        ephemeral(
            "credential.switched",
            None,
            json!({
                "integrationID": "IntegrationID",
                "credentialID": "Credential.ID|null"
            }),
        )
    }

    pub fn definitions() -> Vec<Definition> {
        inventory(vec![Self::updated(), Self::switched()])
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OAuth {
    #[serde(rename = "methodID")]
    pub method_id: IntegrationMethodID,
    pub refresh: String,
    pub access: String,
    pub expires: NonNegativeInt,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, JsonValue>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Key {
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, JsonValue>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub configuration: Option<form::Answer>,
}

/// References a credential source whose secrets and renewal are managed outside the credential store.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct External {
    #[serde(rename = "methodID")]
    pub method_id: IntegrationMethodID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, JsonValue>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Value {
    Oauth(OAuth),
    Key(Key),
    External(External),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: ID,
    #[serde(rename = "integrationID")]
    pub integration_id: IntegrationID,
    pub label: String,
    pub active: bool,
    pub value: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CreateInput {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<ID>,
    #[serde(rename = "integrationID")]
    pub integration_id: IntegrationID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub value: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activate: Option<bool>,
}
