//! 1:1 port of `packages/schema/src/design.ts`.

use crate::schema::intelligence;
use crate::schema::schema::{NonNegativeInt, PositiveInt};
use crate::schema::session;
use crate::schema::session_message;
use crate::schema::voice;
use anyhow::{Result, bail};
use regex::Regex;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::sync::LazyLock;

static DESIGN_ID_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^design_[a-zA-Z0-9_-]+$").unwrap());
static PARAM_ID_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-zA-Z][a-zA-Z0-9_-]{0,63}$").unwrap());
static CLOCK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(:\d{2})?$").unwrap());
static TWEAK_KEY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^--[a-zA-Z][a-zA-Z0-9-]*$").unwrap());
static TWEAK_VAL_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[^;{}<>]*$").unwrap());
static LIVE_ORIGIN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(https|wss)://([a-z0-9-]+\.)+[a-z][a-z0-9-]*(:\d{1,5})?$").unwrap()
});
static LIVE_QUESTION_KEY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9_]{0,39}$").unwrap());
static VARIANT_ID_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9_-]{1,64}$").unwrap());
static VARIANT_MARKER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^variant:[a-zA-Z0-9_-]{1,64}$").unwrap());

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct ID(String);

impl ID {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let s = value.into();
        if !DESIGN_ID_RE.is_match(&s) {
            bail!("Invalid Design.ID: {s:?}");
        }
        Ok(Self(s))
    }

    pub fn make(value: impl Into<String>) -> Self {
        Self(value.into())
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
pub enum Kind {
    Screen,
    Flow,
    Comparison,
    Deck,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Journey {
    New,
    Existing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Engine {
    Html,
    React,
    Solid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CreativeRole {
    Design,
    Creator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ArtifactKind {
    #[serde(rename = "3d")]
    ThreeD,
    Visualization,
    Simulation,
    Media,
    InteractiveTool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactOutput {
    Preview,
    Component,
    Files,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExtensionTarget {
    ServerPlugin,
    TuiPlugin,
    RpcPlugin,
    Skill,
    McpServer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtensionOutput {
    Source,
    Package,
    Instructions,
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

fn deserialize_acceptance<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<String>, D::Error> {
    let list = Vec::<String>::deserialize(deserializer)?;
    if !(1..=20).contains(&list.len()) || list.iter().any(String::is_empty) {
        return Err(de::Error::custom(
            "acceptance must have 1..=20 non-empty strings",
        ));
    }
    Ok(list)
}

fn deserialize_max_20_non_empty<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<String>, D::Error> {
    let list = Vec::<String>::deserialize(deserializer)?;
    if list.len() > 20 || list.iter().any(String::is_empty) {
        return Err(de::Error::custom("expected 0..=20 non-empty strings"));
    }
    Ok(list)
}

fn deserialize_param_id<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<String, D::Error> {
    let s = String::deserialize(deserializer)?;
    if PARAM_ID_RE.is_match(&s) {
        Ok(s)
    } else {
        Err(de::Error::custom(format!("invalid ParamID: {s:?}")))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DeliveryContract {
    Interface {
        #[serde(deserialize_with = "deserialize_non_empty")]
        objective: String,
        #[serde(deserialize_with = "deserialize_acceptance")]
        acceptance: Vec<String>,
        #[serde(deserialize_with = "deserialize_max_20_non_empty")]
        states: Vec<String>,
    },
    Artifact {
        #[serde(deserialize_with = "deserialize_non_empty")]
        objective: String,
        #[serde(deserialize_with = "deserialize_acceptance")]
        acceptance: Vec<String>,
        artifact: ArtifactKind,
        outputs: Vec<ArtifactOutput>,
    },
    Extension {
        #[serde(deserialize_with = "deserialize_non_empty")]
        objective: String,
        #[serde(deserialize_with = "deserialize_acceptance")]
        acceptance: Vec<String>,
        target: ExtensionTarget,
        #[serde(deserialize_with = "deserialize_non_empty")]
        entry: String,
        #[serde(deserialize_with = "deserialize_max_20_non_empty")]
        capabilities: Vec<String>,
        outputs: Vec<ExtensionOutput>,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollaborationContracts {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub design: Option<DeliveryContract>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub creator: Option<DeliveryContract>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CollaborationHandoff {
    pub from: CreativeRole,
    pub to: CreativeRole,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub revision: String,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub summary: String,
    pub previous_version: NonNegativeInt,
}

/// Optional on legacy documents. Workflow metadata never grants approval or tool access.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Collaboration {
    pub version: PositiveInt,
    pub owner: CreativeRole,
    pub contracts: CollaborationContracts,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handoff: Option<CollaborationHandoff>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DefineDelivery {
    pub expected_version: NonNegativeInt,
    pub contract: DeliveryContract,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HandoffDelivery {
    pub expected_version: NonNegativeInt,
    pub to: CreativeRole,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub revision: String,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contract: Option<DeliveryContract>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Collaborate {
    Define(DefineDelivery),
    Handoff(HandoffDelivery),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    Web,
    App,
    Presentation,
    Creative,
}

fn deserialize_artboard_dim<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<i64, D::Error> {
    let v = i64::deserialize(deserializer)?;
    if (64..=4096).contains(&v) {
        Ok(v)
    } else {
        Err(de::Error::custom(format!(
            "artboard dimension must be in 64..=4096, got {v}"
        )))
    }
}

/// Fixed creative canvas in CSS pixels. Raster exports use these exact dimensions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artboard {
    #[serde(deserialize_with = "deserialize_artboard_dim")]
    pub width: i64,
    #[serde(deserialize_with = "deserialize_artboard_dim")]
    pub height: i64,
}

/// The mobile platform an app design follows; absent means both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Ios,
    Android,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decision {
    pub id: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feedback: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ParamPrimitive {
    String(String),
    Number(f64),
    Bool(bool),
}

pub type ParamValues = BTreeMap<String, BTreeMap<String, ParamPrimitive>>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ParamField {
    Text {
        #[serde(deserialize_with = "deserialize_param_id")]
        id: String,
        #[serde(deserialize_with = "deserialize_non_empty")]
        name: String,
        default: String,
    },
    Boolean {
        #[serde(deserialize_with = "deserialize_param_id")]
        id: String,
        #[serde(deserialize_with = "deserialize_non_empty")]
        name: String,
        default: bool,
    },
    Number {
        #[serde(deserialize_with = "deserialize_param_id")]
        id: String,
        #[serde(deserialize_with = "deserialize_non_empty")]
        name: String,
        default: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        min: Option<f64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        max: Option<f64>,
    },
    Select {
        #[serde(deserialize_with = "deserialize_param_id")]
        id: String,
        #[serde(deserialize_with = "deserialize_non_empty")]
        name: String,
        default: String,
        options: Vec<String>,
    },
}

fn deserialize_max_32_fields<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<ParamField>, D::Error> {
    let items = Vec::<ParamField>::deserialize(deserializer)?;
    if items.len() > 32 {
        return Err(de::Error::custom("at most 32 param fields allowed"));
    }
    Ok(items)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParamComponent {
    #[serde(deserialize_with = "deserialize_param_id")]
    pub id: String,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub name: String,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub selector: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    #[serde(deserialize_with = "deserialize_max_32_fields")]
    pub fields: Vec<ParamField>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParamPreset {
    #[serde(deserialize_with = "deserialize_param_id")]
    pub id: String,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    pub values: ParamValues,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParamContext {
    pub values: ParamValues,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
    /// The `data-design-screen` shown when the context was captured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviceBattery {
    pub level: f64,
    pub charging: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceNetwork {
    Online,
    Slow,
    Offline,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviceLocation {
    pub latitude: f64,
    pub longitude: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accuracy: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviceOrientation {
    pub alpha: f64,
    pub beta: f64,
    pub gamma: f64,
}

fn deserialize_optional_clock<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<String>, D::Error> {
    let val = Option::<String>::deserialize(deserializer)?;
    if let Some(ref s) = val
        && !CLOCK_RE.is_match(s)
    {
        return Err(de::Error::custom(format!("invalid clock format: {s:?}")));
    }
    Ok(val)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DeviceState {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub battery: Option<DeviceBattery>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub network: Option<DeviceNetwork>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<DeviceLocation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub orientation: Option<DeviceOrientation>,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_clock",
        skip_serializing_if = "Option::is_none"
    )]
    pub clock: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScenarioState {
    Loading,
    Empty,
    Error,
    Populated,
    Edge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScenarioActionKind {
    Click,
    Fill,
    Press,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioAction {
    pub selector: String,
    pub action: ScenarioActionKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scenario {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<ParamValues>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<DeviceState>,
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
    pub selector: String,
    pub state: ScenarioState,
    pub actions: Vec<ScenarioAction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub not_applicable: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub path: String,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub role: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Brief {
    pub objective: String,
    pub audience: String,
    pub content: String,
    pub constraints: String,
    pub references: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub file: String,
    pub hash: String,
    pub observed: f64,
    pub authoritative: bool,
    pub excerpt: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Component {
    pub root: String,
    pub file: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub props: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SystemFramework {
    React,
    Solid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct System {
    pub paths: Vec<String>,
    pub css: Vec<String>,
    pub tailwind: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub framework: Option<SystemFramework>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aliases: Option<BTreeMap<String, String>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Tweaks(pub BTreeMap<String, String>);

impl<'de> Deserialize<'de> for Tweaks {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let map = BTreeMap::<String, String>::deserialize(deserializer)?;
        for (k, v) in &map {
            if !TWEAK_KEY_RE.is_match(k) {
                return Err(de::Error::custom(format!("invalid tweak key: {k:?}")));
            }
            if !TWEAK_VAL_RE.is_match(v) {
                return Err(de::Error::custom(format!("invalid tweak value: {v:?}")));
            }
        }
        Ok(Self(map))
    }
}

fn deserialize_live_origins<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<Vec<String>>, D::Error> {
    let val = Option::<Vec<String>>::deserialize(deserializer)?;
    if let Some(ref list) = val {
        if list.len() > 10 {
            return Err(de::Error::custom("at most 10 live origins allowed"));
        }
        for origin in list {
            if !LIVE_ORIGIN_RE.is_match(origin) {
                return Err(de::Error::custom(format!("invalid live origin: {origin:?}")));
            }
        }
    }
    Ok(val)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Live {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub microphone: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_one: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transcription: Option<bool>,
    #[serde(
        default,
        deserialize_with = "deserialize_live_origins",
        skip_serializing_if = "Option::is_none"
    )]
    pub origins: Option<Vec<String>>,
}

fn deserialize_live_decide_text<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<String, D::Error> {
    let s = String::deserialize(deserializer)?;
    let len = s.encode_utf16().count();
    if (1..=8000).contains(&len) {
        Ok(s)
    } else {
        Err(de::Error::custom("text length must be in 1..=8000"))
    }
}

fn deserialize_live_questions<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<BTreeMap<String, intelligence::Question>, D::Error> {
    let map = BTreeMap::<String, intelligence::Question>::deserialize(deserializer)?;
    if !(1..=8).contains(&map.len()) {
        return Err(de::Error::custom("expected 1 to 8 questions"));
    }
    for key in map.keys() {
        if !LIVE_QUESTION_KEY_RE.is_match(key) {
            return Err(de::Error::custom(format!("invalid question key: {key:?}")));
        }
    }
    Ok(map)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LiveDecide {
    #[serde(deserialize_with = "deserialize_live_decide_text")]
    pub text: String,
    #[serde(deserialize_with = "deserialize_live_questions")]
    pub questions: BTreeMap<String, intelligence::Question>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveTranscribe {
    pub audio: voice::Audio,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResentRef {
    pub feedback: String,
    pub index: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackItem {
    pub target: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<ParamContext>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xpath: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resent: Option<ResentRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<Platform>,
}

/// The review notes of one feedback message, in the order the rendered message numbers them (1-based).
pub fn notes_of(items: &[FeedbackItem]) -> Vec<&FeedbackItem> {
    items
        .iter()
        .filter(|item| !VARIANT_MARKER_RE.is_match(&item.target))
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteStatus {
    Open,
    Resolved,
    Partial,
    Unresolved,
    Accepted,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteEvidence {
    pub job: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capture: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub findings: Option<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteRecorder {
    Agent,
    Reviewer,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NoteAddressed {
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub summary: String,
    pub at: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteSource {
    Message,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub feedback: String,
    pub index: PositiveInt,
    pub round: i64,
    pub item: FeedbackItem,
    pub status: NoteStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub addressed: Option<NoteAddressed>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<NoteEvidence>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<NoteRecorder>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<NoteSource>,
    pub updated: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteUpdateStatus {
    Resolved,
    Partial,
    Unresolved,
    Accepted,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteUpdateEvidence {
    pub job: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteUpdate {
    pub feedback: String,
    pub index: PositiveInt,
    pub status: NoteUpdateStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<NoteUpdateEvidence>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteClaim {
    pub feedback: String,
    pub index: PositiveInt,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub summary: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Round {
    pub number: i64,
    pub opened: f64,
    pub revision: String,
    pub feedback: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SystemDescription {
    Text(String),
    Structured(Map<String, Value>),
}

pub fn describe_system(value: &SystemDescription) -> String {
    match value {
        SystemDescription::Text(text) => text.clone(),
        SystemDescription::Structured(map) => {
            serde_json::to_string_pretty(map).unwrap_or_else(|_| "{}".to_string())
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Create {
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub name: String,
    pub journey: Journey,
    pub engine: Engine,
    pub kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub design_system: Option<SystemDescription>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub application: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<Surface>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artboard: Option<Artboard>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<Platform>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewerBy {
    Reviewer,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<Vec<NoteUpdate>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub addressed: Option<Vec<NoteClaim>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<ReviewerBy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub controls: Option<Vec<ParamComponent>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presets: Option<Vec<ParamPreset>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<Surface>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artboard: Option<Artboard>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<Platform>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brief: Option<Brief>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decisions: Option<Vec<Decision>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub questions: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scenarios: Option<Vec<Scenario>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub targets: Option<Vec<Target>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub design_system: Option<SystemDescription>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tweaks: Option<Tweaks>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateWithMaterial {
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub name: String,
    pub journey: Journey,
    pub engine: Engine,
    pub kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub design_system: Option<SystemDescription>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub application: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<Surface>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artboard: Option<Artboard>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<Platform>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<Vec<NoteUpdate>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub addressed: Option<Vec<NoteClaim>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub controls: Option<Vec<ParamComponent>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presets: Option<Vec<ParamPreset>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brief: Option<Brief>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decisions: Option<Vec<Decision>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub questions: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scenarios: Option<Vec<Scenario>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub targets: Option<Vec<Target>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tweaks: Option<Tweaks>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collaboration: Option<Collaboration>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub controls: Option<Vec<ParamComponent>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presets: Option<Vec<ParamPreset>>,
    pub id: ID,
    #[serde(rename = "sessionID")]
    pub session_id: session::ID,
    pub name: String,
    pub journey: Journey,
    pub engine: Engine,
    pub kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<Surface>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artboard: Option<Artboard>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<Platform>,
    pub root: String,
    pub application: String,
    pub entry: String,
    pub brief: Brief,
    pub decisions: Vec<Decision>,
    pub questions: Vec<String>,
    pub scenarios: Vec<Scenario>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub targets: Option<Vec<Target>>,
    pub design_system: SystemDescription,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<System>,
    pub sources: Vec<Source>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inventory: Option<Vec<Component>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manifest: Option<String>,
    pub tweaks: Tweaks,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live: Option<Live>,
    pub revision: Option<String>,
    pub approved_revision: Option<String>,
    pub ended: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_requested: Option<bool>,
    pub updated: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rounds: Option<Vec<Round>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<Vec<Note>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationDesign {
    pub id: ID,
    pub name: String,
    pub revision: Option<String>,
    pub approved_revision: Option<String>,
    pub ended: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Conversation {
    #[serde(rename = "sessionID")]
    pub session_id: session::ID,
    pub title: String,
    pub updated: f64,
    pub designs: Vec<ConversationDesign>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Revision {
    pub id: String,
    #[serde(rename = "designID")]
    pub design_id: ID,
    pub parent: Option<String>,
    pub name: String,
    pub created: f64,
    pub files: BTreeMap<String, String>,
    pub document: Box<Info>,
}

fn deserialize_variant_id<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<String, D::Error> {
    let s = String::deserialize(deserializer)?;
    if VARIANT_ID_RE.is_match(&s) {
        Ok(s)
    } else {
        Err(de::Error::custom(format!("invalid variant id: {s:?}")))
    }
}

fn deserialize_variant_ids<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<String>, D::Error> {
    let list = Vec::<String>::deserialize(deserializer)?;
    if !(1..=20).contains(&list.len()) || list.iter().any(|s| !VARIANT_ID_RE.is_match(s)) {
        return Err(de::Error::custom("variants must have 1..=20 valid ids"));
    }
    Ok(list)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Variant {
    #[serde(deserialize_with = "deserialize_variant_id")]
    pub id: String,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Approve {
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub revision: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<Variant>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screenshot: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalNotice {
    pub id: ID,
    pub name: String,
    pub revision: String,
    pub variant: Option<Variant>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VariantOperationKind {
    Delete,
    Rename,
    Reorder,
    Merge,
    Split,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VariantOperation {
    pub kind: VariantOperationKind,
    #[serde(deserialize_with = "deserialize_variant_ids")]
    pub variants: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub labels: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// The per-kind rules a decoded operation must also meet.
pub fn variant_operation_problem(operation: &VariantOperation) -> Option<String> {
    let ids = &operation.variants;
    let unique_ids: HashSet<&str> = ids.iter().map(String::as_str).collect();
    if unique_ids.len() != ids.len() {
        return Some("Variant operation ids must be unique".to_string());
    }
    if let Some(labels) = &operation.labels
        && labels.len() != ids.len()
    {
        return Some("Variant operation labels must match its variants".to_string());
    }
    if matches!(
        operation.kind,
        VariantOperationKind::Delete | VariantOperationKind::Rename | VariantOperationKind::Split
    ) && ids.len() != 1
    {
        let kind_name = match operation.kind {
            VariantOperationKind::Delete => "delete",
            VariantOperationKind::Rename => "rename",
            VariantOperationKind::Split => "split",
            _ => unreachable!(),
        };
        return Some(format!(
            "A {kind_name} operation names exactly one variant"
        ));
    }
    if operation.kind == VariantOperationKind::Merge && ids.len() < 2 {
        return Some("A merge operation names at least two variants".to_string());
    }
    let bad_name = if operation.kind == VariantOperationKind::Rename {
        operation
            .name
            .as_deref()
            .is_none_or(|n| n.trim().is_empty())
    } else {
        operation.name.is_some()
    };
    if bad_name {
        return Some("Only a rename operation carries a name, and it must not be empty".to_string());
    }
    if operation.kind == VariantOperationKind::Rename
        && operation
            .labels
            .as_ref()
            .and_then(|l| l.first())
            .map(|s| s.trim())
            == operation.name.as_deref().map(str::trim)
    {
        return Some("A rename operation must change the variant's label".to_string());
    }
    if operation.kind != VariantOperationKind::Reorder && operation.order.is_some() {
        return Some("Only a reorder operation carries an order".to_string());
    }
    if operation.kind == VariantOperationKind::Reorder {
        let order = operation.order.as_deref().unwrap_or(&[]);
        let unique_order: HashSet<&str> = order.iter().map(String::as_str).collect();
        if ids.len() < 2 || order.len() != ids.len() || unique_order.len() != order.len() {
            return Some("A reorder operation lists every current variant once".to_string());
        }
        if !order.iter().all(|id| unique_ids.contains(id.as_str())) {
            return Some(
                "A reorder operation's order is a permutation of its variants".to_string(),
            );
        }
    }
    if operation.text.is_some()
        && !matches!(
            operation.kind,
            VariantOperationKind::Merge | VariantOperationKind::Split
        )
    {
        return Some("Only merge and split operations carry guidance".to_string());
    }
    None
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Whiteboard {
    pub target: String,
    pub scene: Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackDelivery {
    Steer,
    Queue,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Feedback {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<VariantOperation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review: Option<Variant>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<ParamContext>,
    pub id: session_message::ID,
    pub revision: String,
    pub text: String,
    pub items: Vec<FeedbackItem>,
    pub assets: Vec<String>,
    pub snapshot: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub whiteboards: Option<Vec<Whiteboard>>,
    pub delivery: FeedbackDelivery,
    pub end: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedbackNoticeNote {
    pub label: String,
    pub text: String,
}

/// Compact transcript summary of admitted browser feedback; the rendered message carries the detail.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedbackNotice {
    pub id: ID,
    pub feedback: session_message::ID,
    pub revision: String,
    pub variant: Option<String>,
    pub ended: bool,
    pub text: String,
    pub notes: Vec<FeedbackNoticeNote>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sent: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub round: Option<i64>,
    pub attachments: Vec<String>,
    pub snapshot: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedStateValue {
    Working,
    Idle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedOutcome {
    Failed,
    Interrupted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedWaitKind {
    Compaction,
    Retry,
    Permission,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedToolStatus {
    Running,
    Done,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedVerifyVerdict {
    Pass,
    Warn,
    Fail,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedVerifiedNote {
    pub feedback: String,
    pub index: i64,
    pub label: String,
    pub verdict: FeedVerifyVerdict,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FeedEvent {
    State {
        seq: f64,
        at: f64,
        state: FeedStateValue,
        #[serde(skip_serializing_if = "Option::is_none")]
        outcome: Option<FeedOutcome>,
        #[serde(skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    Wait {
        seq: f64,
        at: f64,
        wait: FeedWaitKind,
        active: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        until: Option<f64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        attempt: Option<f64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    User {
        seq: f64,
        at: f64,
        id: String,
        text: String,
        notes: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        pending: Option<bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        cancelled: Option<bool>,
    },
    Reply {
        seq: f64,
        at: f64,
        id: String,
        text: String,
    },
    Tool {
        seq: f64,
        at: f64,
        id: String,
        tool: String,
        status: FeedToolStatus,
        summary: String,
    },
    Published {
        seq: f64,
        at: f64,
        design: ID,
        revision: String,
        name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        ordinal: Option<i64>,
    },
    Agent {
        seq: f64,
        at: f64,
        agent: String,
    },
    Verified {
        seq: f64,
        at: f64,
        design: ID,
        revision: String,
        round: i64,
        job: String,
        notes: Vec<FeedVerifiedNote>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptStatus {
    Pending,
    Admitted,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Receipt {
    pub id: session_message::ID,
    pub status: ReceiptStatus,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Asset {
    pub id: String,
    #[serde(rename = "designID")]
    pub design_id: ID,
    pub name: String,
    pub mime: String,
    pub bytes: f64,
    pub hash: String,
    pub source: String,
    pub parent: Option<String>,
    pub created: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ImportAssetMime {
    #[serde(rename = "image/png")]
    ImagePng,
    #[serde(rename = "image/jpeg")]
    ImageJpeg,
    #[serde(rename = "image/webp")]
    ImageWebp,
    #[serde(rename = "image/svg+xml")]
    ImageSvgXml,
    #[serde(rename = "image/gif")]
    ImageGif,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportAsset {
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub name: String,
    pub mime: ImportAssetMime,
    pub data: String,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenderFormat {
    Html,
    Gif,
    Audit,
    Compare,
    Verify,
    Pdf,
    Png,
    Analysis,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Render {
    pub revision: String,
    pub format: RenderFormat,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub round: Option<PositiveInt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub implementation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidate: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transparent: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visual: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExportFileInfo {
    pub extension: &'static str,
    pub mime: &'static str,
}

/// The file a render job writes and how it is served.
pub const fn export_file(format: RenderFormat) -> ExportFileInfo {
    match format {
        RenderFormat::Gif => ExportFileInfo {
            extension: "gif",
            mime: "image/gif",
        },
        RenderFormat::Pdf => ExportFileInfo {
            extension: "pdf",
            mime: "application/pdf",
        },
        RenderFormat::Png => ExportFileInfo {
            extension: "png",
            mime: "image/png",
        },
        RenderFormat::Html
        | RenderFormat::Audit
        | RenderFormat::Compare
        | RenderFormat::Verify
        | RenderFormat::Analysis => ExportFileInfo {
            extension: "html",
            mime: "text/html",
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditSeverity {
    Error,
    Review,
    Info,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditJudged {
    Confirmed,
    Rejected,
    Unconfirmed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AuditCheck {
    pub rule: String,
    pub severity: AuditSeverity,
    pub selector: String,
    pub evidence: String,
    pub fix: String,
    pub width: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scenario: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub judged: Option<AuditJudged>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditCapture {
    pub file: String,
    pub width: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scenario: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
    pub full_page: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AuditSignature {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    pub width: f64,
    pub signature: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AuditReuse {
    pub imported: Vec<String>,
    pub redeclared: Vec<String>,
    pub files: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ratio: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Audit {
    pub revision: String,
    pub findings: Vec<String>,
    pub scenarios: Vec<String>,
    pub widths: Vec<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checks: Option<Vec<AuditCheck>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub captures: Option<Vec<AuditCapture>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signatures: Option<Vec<AuditSignature>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reuse: Option<AuditReuse>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AssessmentBasis {
    RenderedDom,
    RenderedImages,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssessmentStatus {
    Completed,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssessmentUsage {
    pub input_tokens: i64,
    pub output_tokens: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unpriced: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssessmentJudgment {
    pub id: String,
    pub label: String,
    pub value: String,
    pub follow_up: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssessmentEvidence {
    pub width: i64,
    pub height: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capture: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Assessment {
    pub revision: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    pub basis: AssessmentBasis,
    pub status: AssessmentStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evaluation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<AssessmentUsage>,
    pub judgments: Vec<AssessmentJudgment>,
    pub evidence: Vec<AssessmentEvidence>,
    pub limitations: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyDelta {
    pub changed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pixels: Option<f64>,
    pub text: bool,
    pub markup: bool,
    pub moved: bool,
    pub resized: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub added: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub known: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_before: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_after: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VerifyNote {
    pub feedback: String,
    pub index: i64,
    pub label: String,
    pub found: bool,
    pub blocking: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    pub findings: Vec<String>,
    pub scenarios: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exercised: Option<Vec<String>>,
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<Platform>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delta: Option<VerifyDelta>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Verify {
    pub revision: String,
    pub round: i64,
    pub width: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub widths: Option<Vec<f64>>,
    pub notes: Vec<VerifyNote>,
    pub findings: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
    Interrupted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobPhase {
    Preparing,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    #[serde(rename = "designID")]
    pub design_id: ID,
    pub input: Render,
    pub status: JobStatus,
    pub progress: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase: Option<JobPhase>,
    pub result: Option<String>,
    pub error: Option<String>,
    pub created: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audit: Option<Audit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assessment: Option<Assessment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verify: Option<Verify>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ApprovalAuditEntry {
    pub id: String,
    pub result: Option<String>,
    pub audit: Audit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ApprovalVersion {
    V0,
    V1,
}

impl Serialize for ApprovalVersion {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        match self {
            Self::V0 => serializer.serialize_u8(0),
            Self::V1 => serializer.serialize_u8(1),
        }
    }
}

impl<'de> Deserialize<'de> for ApprovalVersion {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        match i64::deserialize(deserializer)? {
            0 => Ok(Self::V0),
            1 => Ok(Self::V1),
            other => Err(de::Error::custom(format!(
                "expected approval version 0 or 1, got {other}"
            ))),
        }
    }
}

/// Version 0 denotes a historical package without recorded selection or approval time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Approval {
    pub version: ApprovalVersion,
    pub approved_at: Option<f64>,
    pub variant: Option<Variant>,
    pub revision: Revision,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screenshot: Option<Asset>,
    pub assets: Vec<Asset>,
    pub feedback: Vec<Feedback>,
    pub audits: Vec<ApprovalAuditEntry>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorCode {
    NotFound,
    Conflict,
    Invalid,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ErrorTag;

impl Serialize for ErrorTag {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str("Design.Error")
    }
}

impl<'de> Deserialize<'de> for ErrorTag {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        if s == "Design.Error" {
            Ok(Self)
        } else {
            Err(de::Error::custom(format!(
                "expected tag Design.Error, got {s}"
            )))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Error {
    #[serde(rename = "_tag", default)]
    tag: ErrorTag,
    pub code: ErrorCode,
    pub message: String,
}

impl Error {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            tag: ErrorTag,
            code,
            message: message.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn notes_of_filters_legacy_variant_markers() {
        let items = vec![
            FeedbackItem {
                target: "variant:stone".to_string(),
                text: "selected".to_string(),
                params: None,
                tag: None,
                element_text: None,
                selected_text: None,
                label: None,
                xpath: None,
                context: None,
                parent: None,
                revision: None,
                resent: None,
                width: None,
                platform: None,
            },
            FeedbackItem {
                target: "h1".to_string(),
                text: "bigger".to_string(),
                params: None,
                tag: None,
                element_text: None,
                selected_text: None,
                label: None,
                xpath: None,
                context: None,
                parent: None,
                revision: None,
                resent: None,
                width: None,
                platform: None,
            },
        ];
        let notes = notes_of(&items);
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].target, "h1");
    }

    #[test]
    fn variant_operation_problem_enforces_all_per_kind_rules() {
        let ok_rename = VariantOperation {
            kind: VariantOperationKind::Rename,
            variants: vec!["a".to_string()],
            labels: Some(vec!["Old".to_string()]),
            name: Some("New".to_string()),
            order: None,
            text: None,
        };
        assert_eq!(variant_operation_problem(&ok_rename), None);

        let same_label = VariantOperation {
            name: Some("Old".to_string()),
            ..ok_rename.clone()
        };
        assert_eq!(
            variant_operation_problem(&same_label).as_deref(),
            Some("A rename operation must change the variant's label")
        );

        let bad_merge = VariantOperation {
            kind: VariantOperationKind::Merge,
            variants: vec!["only_one".to_string()],
            labels: None,
            name: None,
            order: None,
            text: None,
        };
        assert_eq!(
            variant_operation_problem(&bad_merge).as_deref(),
            Some("A merge operation names at least two variants")
        );

        let ok_reorder = VariantOperation {
            kind: VariantOperationKind::Reorder,
            variants: vec!["a".to_string(), "b".to_string()],
            labels: None,
            name: None,
            order: Some(vec!["b".to_string(), "a".to_string()]),
            text: None,
        };
        assert_eq!(variant_operation_problem(&ok_reorder), None);

        let bad_reorder = VariantOperation {
            order: Some(vec!["b".to_string(), "c".to_string()]),
            ..ok_reorder
        };
        assert_eq!(
            variant_operation_problem(&bad_reorder).as_deref(),
            Some("A reorder operation's order is a permutation of its variants")
        );
    }

    #[test]
    fn export_file_and_design_id_and_tweaks_validation() {
        assert_eq!(export_file(RenderFormat::Gif).extension, "gif");
        assert_eq!(export_file(RenderFormat::Pdf).mime, "application/pdf");
        assert_eq!(export_file(RenderFormat::Png).mime, "image/png");
        assert_eq!(export_file(RenderFormat::Audit).extension, "html");

        assert!(ID::parse("design_checkout").is_ok());
        assert!(ID::parse("checkout").is_err());

        assert!(serde_json::from_value::<Tweaks>(json!({ "--accent": "#ff0055" })).is_ok());
        assert!(serde_json::from_value::<Tweaks>(json!({ "accent": "#ff0055" })).is_err());
        assert!(serde_json::from_value::<Tweaks>(json!({ "--accent": "red; evil" })).is_err());
    }
}
