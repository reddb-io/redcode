//! 1:1 port of `packages/schema/src/shell.ts`.

use crate::schema::event::{Definition, ephemeral, inventory};
use crate::schema::identifier::ascending;
use crate::schema::schema::NonNegativeInt;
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
        if !s.starts_with("sh_") {
            bail!("Shell.ID must start with 'sh_', got {s:?}");
        }
        Ok(Self(s))
    }

    pub fn create() -> Self {
        Self(format!("sh_{}", ascending()))
    }

    pub fn ascending(id: Option<&str>) -> Result<Self> {
        match id {
            None => Ok(Self::create()),
            Some(existing) => Self::parse(existing),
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Running,
    Exited,
    Timeout,
    Killed,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Time {
    pub started: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed: Option<f64>,
}

pub type Metadata = Map<String, Value>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Info {
    pub id: ID,
    pub status: Status,
    pub command: String,
    pub cwd: String,
    pub shell: String,
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<NonNegativeInt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signal: Option<String>,
    pub metadata: Metadata,
    pub time: Time,
}

pub struct Event;

impl Event {
    pub fn created() -> Definition {
        ephemeral("shell.created", None, json!({ "info": "Shell.Info" }))
    }

    pub fn exited() -> Definition {
        ephemeral(
            "shell.exited",
            None,
            json!({ "id": "Shell.ID", "exit": "number?", "status": "Shell.Status" }),
        )
    }

    pub fn deleted() -> Definition {
        ephemeral("shell.deleted", None, json!({ "id": "Shell.ID" }))
    }

    pub fn definitions() -> Vec<Definition> {
        inventory(vec![Self::created(), Self::exited(), Self::deleted()])
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CreateInput {
    pub command: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<NonNegativeInt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Metadata>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputInput {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<NonNegativeInt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<NonNegativeInt>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Output {
    pub output: String,
    pub cursor: NonNegativeInt,
    pub size: NonNegativeInt,
    pub truncated: bool,
}
