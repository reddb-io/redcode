//! 1:1 port of `packages/schema/src/project-environment.ts`.

use crate::schema::schema::AbsolutePath;
use anyhow::{Result, bail};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::LazyLock;

static ENV_ID_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9_-]{1,64}$").unwrap());

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ID(String);

impl ID {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let s = value.into();
        if !ENV_ID_PATTERN.is_match(&s) {
            bail!("Invalid ProjectEnvironment.ID: {s:?}");
        }
        Ok(Self(s))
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Prepare,
    Start,
    Stop,
    Recreate,
    Validate,
    Reconcile,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Backend {
    Compose,
    Commands,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnvironmentState {
    Stopped,
    Prepared,
    Ready,
    Working,
    Failed,
    Reconcile,
    Reconciled,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Definition {
    pub id: ID,
    pub name: String,
    pub backend: Backend,
    pub compose_file: String,
    pub prepare: String,
    pub start: String,
    pub stop: String,
    pub validate: String,
    pub timeout_seconds: u16,
    /// Environment variable -> project Vault name. Values are never stored here.
    pub secrets: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recipe {
    #[serde(flatten)]
    pub definition: Definition,
    #[serde(rename = "projectID")]
    pub project_id: String,
    pub revision: i64,
    pub updated_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub validated_revision: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub validated_at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Save {
    pub directory: AbsolutePath,
    pub expected_revision: i64,
    pub definition: Definition,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub directory: AbsolutePath,
    #[serde(rename = "recipeID")]
    pub recipe_id: ID,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub directory: AbsolutePath,
    #[serde(rename = "recipeID")]
    pub recipe_id: ID,
    pub action: Action,
    pub revision: i64,
    #[serde(rename = "requestID")]
    pub request_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm_reconciled: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub directory: AbsolutePath,
    #[serde(rename = "recipeID")]
    pub recipe_id: ID,
    pub id: String,
    #[serde(rename = "projectID")]
    pub project_id: String,
    pub compose_project: String,
    pub revision: i64,
    pub state: EnvironmentState,
    pub action: Action,
    #[serde(rename = "requestID")]
    pub request_id: String,
    pub updated_at: String,
    pub output: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub validated_at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub directory: AbsolutePath,
    #[serde(rename = "projectID")]
    pub project_id: String,
    pub recipes: Vec<Recipe>,
    pub environments: Vec<Info>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_environment_ids() {
        assert!(ID::parse("dev_db-1").is_ok());
        assert!(ID::parse("").is_err());
        assert!(ID::parse("bad/id").is_err());
    }
}
