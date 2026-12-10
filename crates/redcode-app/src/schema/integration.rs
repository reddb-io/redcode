//! 1:1 port of `packages/schema/src/integration.ts`.

use crate::schema::connection;
use crate::schema::event::{Definition, ephemeral, inventory};
use crate::schema::form;
use crate::schema::identifier::ascending;
use crate::schema::integration_id::{IntegrationID, IntegrationMethodID};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::fmt;

pub type ID = IntegrationID;
pub type MethodID = IntegrationMethodID;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OAuthMethod {
    pub id: MethodID,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form: Option<form::Fields>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandMethod {
    pub id: MethodID,
    pub label: String,
    pub command: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeyMethod {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form: Option<form::Fields>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExternalMethod {
    pub id: MethodID,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form: Option<form::Fields>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvMethod {
    pub names: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Method {
    Oauth(OAuthMethod),
    Command(CommandMethod),
    Key(KeyMethod),
    External(ExternalMethod),
    Env(EnvMethod),
}

pub struct Event;

impl Event {
    pub fn updated() -> Definition {
        ephemeral(
            "integration.updated",
            None,
            json!({ "integrationID": "Integration.ID?" }),
        )
    }

    pub fn definitions() -> Vec<Definition> {
        inventory(vec![Self::updated()])
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ref {
    pub id: ID,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Info {
    pub id: ID,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    pub methods: Vec<Method>,
    pub connections: Vec<connection::Info>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AttemptID(pub String);

impl AttemptID {
    pub fn create() -> Self {
        Self(format!("con_{}", ascending()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for AttemptID {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AttemptTime {
    pub created: f64,
    pub expires: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttemptMode {
    Auto,
    Code,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Attempt {
    #[serde(rename = "attemptID")]
    pub attempt_id: AttemptID,
    pub url: String,
    pub instructions: String,
    pub mode: AttemptMode,
    pub time: AttemptTime,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum AttemptStatus {
    Pending { time: AttemptTime },
    Complete { time: AttemptTime },
    Failed { message: String, time: AttemptTime },
    Expired { time: AttemptTime },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommandAttempt {
    #[serde(rename = "attemptID")]
    pub attempt_id: AttemptID,
    pub time: AttemptTime,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum CommandAttemptStatus {
    Pending {
        #[serde(skip_serializing_if = "Option::is_none")]
        message: Option<String>,
        time: AttemptTime,
    },
    Complete {
        time: AttemptTime,
    },
    Failed {
        message: String,
        time: AttemptTime,
    },
    Expired {
        time: AttemptTime,
    },
}
