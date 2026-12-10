//! 1:1 port of `packages/schema/src/creator-plugin.ts`.

use crate::schema::design;
use crate::schema::event::{Definition, ephemeral, inventory};
use crate::schema::schema::{NonNegativeInt, PositiveInt};
use crate::schema::session;
use anyhow::{Result, bail};
use regex::Regex;
use serde::{Deserialize, Deserializer, Serialize, de};
use serde_json::{Map, Value, json};
use std::fmt;
use std::sync::LazyLock;

static PLUGIN_ID_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^cplugin_[a-f0-9-]{36}$").unwrap());

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct ID(String);

impl ID {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let s = value.into();
        if !PLUGIN_ID_RE.is_match(&s) {
            bail!("Invalid CreatorPlugin.ID: {s:?}");
        }
        Ok(Self(s))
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

fn deserialize_non_empty<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<String, D::Error> {
    let s = String::deserialize(deserializer)?;
    if s.is_empty() {
        Err(de::Error::custom("expected non-empty string"))
    } else {
        Ok(s)
    }
}

fn deserialize_label<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<String, D::Error> {
    let s = String::deserialize(deserializer)?;
    let len = s.encode_utf16().count();
    if (1..=80).contains(&len) {
        Ok(s)
    } else {
        Err(de::Error::custom(format!(
            "label length must be in 1..=80, got {len}"
        )))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    #[serde(rename = "sessionID")]
    pub session_id: session::ID,
    #[serde(rename = "designID")]
    pub design_id: design::ID,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub revision: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Project,
    Server,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Install {
    #[serde(rename = "sessionID")]
    pub session_id: session::ID,
    #[serde(rename = "designID")]
    pub design_id: design::ID,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub revision: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<Scope>,
}

pub const SHORTCUTS: [&str; 4] = ["text", "icon", "both", "hidden"];
pub const ICONS: [&str; 5] = ["grid-plus", "search", "folder", "terminal", "globe"];
pub const COLORS: [&str; 5] = ["neutral", "accent", "red", "green", "amber"];
pub const PLACEMENTS: [&str; 3] = ["right", "center", "workspace"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShortcutMode {
    Text,
    Icon,
    Both,
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IconName {
    GridPlus,
    Search,
    Folder,
    Terminal,
    Globe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorToken {
    Neutral,
    Accent,
    Red,
    Green,
    Amber,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Placement {
    Right,
    Center,
    Workspace,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Presentation {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shortcut: Option<ShortcutMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<IconName>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<ColorToken>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placement: Option<Placement>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PanelActionRow {
    pub from: NonNegativeInt,
    #[serde(deserialize_with = "deserialize_label")]
    pub list: String,
    #[serde(deserialize_with = "deserialize_label")]
    pub key: String,
    #[serde(deserialize_with = "deserialize_label")]
    pub parameter: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PanelAction {
    #[serde(deserialize_with = "deserialize_label")]
    pub label: String,
    pub input: Map<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row: Option<PanelActionRow>,
}

fn deserialize_panel_actions<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<PanelAction>, D::Error> {
    let items = Vec::<PanelAction>::deserialize(deserializer)?;
    if (1..=24).contains(&items.len()) {
        Ok(items)
    } else {
        Err(de::Error::custom("panel actions must have 1..=24 entries"))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Panel {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presentation: Option<Presentation>,
    #[serde(deserialize_with = "deserialize_label")]
    pub title: String,
    #[serde(deserialize_with = "deserialize_panel_actions")]
    pub actions: Vec<PanelAction>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidate {
    #[serde(rename = "sessionID")]
    pub session_id: session::ID,
    #[serde(rename = "designID")]
    pub design_id: design::ID,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub revision: String,
    pub name: String,
    pub entry: String,
    pub capabilities: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub passed: bool,
    pub time: f64,
    pub message: String,
    #[serde(rename = "pluginID", skip_serializing_if = "Option::is_none")]
    pub plugin_id: Option<String>,
    pub tools: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    #[serde(rename = "sessionID")]
    pub session_id: session::ID,
    #[serde(rename = "designID")]
    pub design_id: design::ID,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub revision: String,
    pub name: String,
    pub entry: String,
    pub capabilities: Vec<String>,
    pub id: ID,
    pub package_name: String,
    pub package_version: String,
    pub enabled: bool,
    pub version: PositiveInt,
    pub created: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<Report>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<Scope>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panel: Option<Panel>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeState {
    Disabled,
    Pending,
    Active,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    #[serde(flatten)]
    pub info: Info,
    pub runtime: RuntimeState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    #[serde(rename = "sessionID")]
    pub session_id: session::ID,
    #[serde(rename = "designID")]
    pub design_id: design::ID,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub revision: String,
    pub name: String,
    pub entry: String,
    pub capabilities: Vec<String>,
    pub package_name: String,
    pub package_version: String,
    pub files: Vec<String>,
    pub bytes: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panel: Option<Panel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supports_server_scope: Option<bool>,
    pub dependencies: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Control {
    pub expected_version: PositiveInt,
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Expected {
    pub expected_version: PositiveInt,
}

pub struct Event;

impl Event {
    pub fn updated() -> Definition {
        ephemeral(
            "creator.plugin.updated",
            None,
            json!({ "pluginID": "CreatorPlugin.ID" }),
        )
    }

    pub fn definitions() -> Vec<Definition> {
        inventory(vec![Self::updated()])
    }
}
