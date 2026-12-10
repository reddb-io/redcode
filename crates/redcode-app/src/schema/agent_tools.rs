//! 1:1 port of `packages/schema/src/agent-tools.ts`.

use crate::schema::execution_capability;
use crate::schema::schema::{AbsolutePath, PositiveInt};
use anyhow::{Result, bail};
use regex::Regex;
use serde::{Deserialize, Deserializer, Serialize, de};
use std::fmt;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ID {
    Rift,
    BrowserControl,
    TerminalControl,
    ComputerUse,
}

pub type Command = Vec<String>;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<Command>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<PositiveInt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copy_all: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Configure {
    pub id: ID,
    pub settings: Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserExtensionAction {
    Prepare,
    Install,
}

static EXT_ID_PATTERN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-p]{32}$").unwrap());

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct BrowserExtensionID(String);

impl BrowserExtensionID {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let s = value.into();
        if !EXT_ID_PATTERN.is_match(&s) {
            bail!("Invalid BrowserExtensionID: {s:?}");
        }
        Ok(Self(s))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for BrowserExtensionID {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Self::parse(s).map_err(de::Error::custom)
    }
}

impl fmt::Display for BrowserExtensionID {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BrowserExtensionState {
    ChromeMissing,
    NotPrepared,
    AdministratorRequired,
    Registered,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserExtension {
    pub state: BrowserExtensionState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chrome: Option<AbsolutePath>,
    #[serde(rename = "extensionID", skip_serializing_if = "Option::is_none")]
    pub extension_id: Option<BrowserExtensionID>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    pub can_authorize: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub id: ID,
    pub settings: Settings,
    pub supported: bool,
    pub installed: bool,
    pub package: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<Command>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extension_directory: Option<AbsolutePath>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub browser_extension: Option<BrowserExtension>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnosis: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked_at: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostInfo {
    pub name: String,
    pub platform: String,
    pub arch: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub host: HostInfo,
    pub tools: Vec<Status>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<Vec<execution_capability::Info>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Initialize {
    pub directory: AbsolutePath,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_chrome_extension_id_pattern_and_tool_id_wire_names() {
        assert!(BrowserExtensionID::parse("a".repeat(32)).is_ok());
        assert!(BrowserExtensionID::parse("z".repeat(32)).is_err());
        assert_eq!(serde_json::to_string(&ID::BrowserControl).unwrap(), r#""browser-control""#);
    }
}
