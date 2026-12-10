//! 1:1 port of `packages/schema/src/project.ts`.

use crate::schema::event::{Definition, ephemeral, inventory};
use crate::schema::project_id::ProjectID;
use crate::schema::schema::{AbsolutePath, NonNegativeInt};
use anyhow::{Result, bail};
use regex::Regex;
use serde::{Deserialize, Deserializer, Serialize, de};
use serde_json::json;
use std::fmt;
use std::sync::LazyLock;

pub type ID = ProjectID;

static VCS_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9._-]*$").unwrap());

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct Vcs(String);

impl Vcs {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let s = value.into();
        if !VCS_PATTERN.is_match(&s) {
            bail!("Invalid Project.Vcs: {s:?}");
        }
        Ok(Self(s))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for Vcs {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Self::parse(s).map_err(de::Error::custom)
    }
}

impl fmt::Display for Vcs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Current {
    pub id: ID,
    pub directory: AbsolutePath,
    pub canonical: AbsolutePath,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Icon {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#override: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Commands {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Time {
    pub created: NonNegativeInt,
    pub updated: NonNegativeInt,
    pub active: NonNegativeInt,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub archived: Option<NonNegativeInt>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Info {
    pub id: ID,
    pub canonical: AbsolutePath,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vcs: Option<Vcs>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<Icon>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commands: Option<Commands>,
    pub time: Time,
    pub sandboxes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateInput {
    #[serde(rename = "projectID")]
    pub project_id: ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub canonical: Option<AbsolutePath>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<Icon>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commands: Option<Commands>,
}

pub struct Event;

impl Event {
    pub fn updated() -> Definition {
        ephemeral("project.updated", None, json!({}))
    }

    pub fn removed() -> Definition {
        ephemeral("project.removed", None, json!({ "projectID": "Project.ID" }))
    }

    pub fn definitions() -> Vec<Definition> {
        inventory(vec![Self::updated(), Self::removed()])
    }
}
