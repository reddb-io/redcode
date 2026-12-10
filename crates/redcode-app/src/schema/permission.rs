//! 1:1 port of `packages/schema/src/permission.ts`.

use crate::schema::event::{Definition, ephemeral, inventory};
use crate::schema::identifier::ascending;
use crate::schema::session_id::SessionID;
use anyhow::{Result, bail};
use serde::{Deserialize, Deserializer, Serialize, de};
use serde_json::{Map, Value, json};
use std::fmt;

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct ID(String);

impl ID {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let s = value.into();
        if !s.starts_with("per") {
            bail!("Permission.ID must start with 'per', got {s:?}");
        }
        Ok(Self(s))
    }

    pub fn create(id: Option<&str>) -> Result<Self> {
        match id {
            Some(existing) => Self::parse(existing),
            None => Ok(Self(format!("per_{}", ascending()))),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for ID {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Self::parse(s).map_err(de::Error::custom)
    }
}

impl fmt::Display for ID {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Source {
    Tool {
        #[serde(rename = "messageID")]
        message_id: String,
        id: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub id: ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created: Option<f64>,
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub action: String,
    pub resources: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub save: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reply {
    Once,
    Always,
    Reject,
}

pub struct Event;

impl Event {
    pub fn asked() -> Definition {
        ephemeral("permission.asked", None, json!({}))
    }

    pub fn replied() -> Definition {
        ephemeral(
            "permission.replied",
            None,
            json!({
                "sessionID": "SessionID",
                "requestID": "Permission.ID",
                "reply": "Permission.Reply"
            }),
        )
    }

    pub fn definitions() -> Vec<Definition> {
        inventory(vec![Self::asked(), Self::replied()])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    Allow,
    Deny,
    Ask,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub action: String,
    pub resource: String,
    pub effect: Effect,
}

pub type Ruleset = Vec<Rule>;
