//! 1:1 port of `packages/schema/src/form.ts`.

use crate::schema::event::{Definition, ephemeral, inventory};
use crate::schema::identifier::ascending;
use crate::schema::schema::NonNegativeInt;
use anyhow::{Result, bail};
use serde::{Deserialize, Deserializer, Serialize, de};
use serde_json::{Map, Value as JsonValue, json};
use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct ID(String);

impl ID {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let s = value.into();
        if !s.starts_with("frm_") {
            bail!("Form.ID must start with 'frm_', got {s:?}");
        }
        Ok(Self(s))
    }

    pub fn create(id: std::option::Option<&str>) -> Result<Self> {
        match id {
            Some(existing) => Self::parse(existing),
            None => Ok(Self(format!("frm_{}", ascending()))),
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

pub type Metadata = Map<String, JsonValue>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OptionItem {
    pub value: String,
    pub label: String,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub description: std::option::Option<String>,
}

pub type Option = OptionItem;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WhenOp {
    Eq,
    Neq,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum WhenValue {
    Bool(bool),
    Number(f64),
    String(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct When {
    pub key: String,
    pub op: WhenOp,
    pub value: WhenValue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StringFormat {
    Email,
    Uri,
    Date,
    DateTime,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StringField {
    pub key: String,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub title: std::option::Option<String>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub description: std::option::Option<String>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub required: std::option::Option<bool>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub hidden: std::option::Option<bool>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub when: std::option::Option<Vec<When>>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub format: std::option::Option<StringFormat>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub min_length: std::option::Option<NonNegativeInt>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub max_length: std::option::Option<NonNegativeInt>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub pattern: std::option::Option<String>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub placeholder: std::option::Option<String>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub default: std::option::Option<String>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub options: std::option::Option<Vec<OptionItem>>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub custom: std::option::Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NumberField {
    pub key: String,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub title: std::option::Option<String>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub description: std::option::Option<String>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub required: std::option::Option<bool>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub hidden: std::option::Option<bool>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub when: std::option::Option<Vec<When>>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub minimum: std::option::Option<f64>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub maximum: std::option::Option<f64>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub default: std::option::Option<f64>,
}

pub type IntegerField = NumberField;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BooleanField {
    pub key: String,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub title: std::option::Option<String>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub description: std::option::Option<String>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub required: std::option::Option<bool>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub hidden: std::option::Option<bool>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub when: std::option::Option<Vec<When>>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub default: std::option::Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MultiselectField {
    pub key: String,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub title: std::option::Option<String>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub description: std::option::Option<String>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub required: std::option::Option<bool>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub hidden: std::option::Option<bool>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub when: std::option::Option<Vec<When>>,
    pub options: Vec<OptionItem>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub min_items: std::option::Option<NonNegativeInt>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub max_items: std::option::Option<NonNegativeInt>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub custom: std::option::Option<bool>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub default: std::option::Option<Vec<String>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalField {
    pub key: String,
    pub url: String,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub title: std::option::Option<String>,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub description: std::option::Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Field {
    String(StringField),
    Number(NumberField),
    Integer(IntegerField),
    Boolean(BooleanField),
    Multiselect(MultiselectField),
    External(ExternalField),
}

pub type Fields = Vec<Field>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Info {
    pub id: ID,
    #[serde(rename = "sessionID")]
    pub session_id: String,
    pub title: String,
    #[serde(skip_serializing_if = "std::option::Option::is_none")]
    pub metadata: std::option::Option<Metadata>,
    pub fields: Fields,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Bool(bool),
    Number(f64),
    String(String),
    List(Vec<String>),
}

pub type Answer = BTreeMap<String, Value>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum State {
    Pending,
    Answered {
        answer: Answer,
    },
    Cancelled {
        #[serde(skip_serializing_if = "std::option::Option::is_none")]
        message: std::option::Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Detail {
    #[serde(flatten)]
    pub info: Info,
    pub state: State,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    pub answer: Answer,
}

pub struct Event;

impl Event {
    pub fn created() -> Definition {
        ephemeral("form.created", None, json!({ "form": "Form.Info" }))
    }

    pub fn replied() -> Definition {
        ephemeral(
            "form.replied",
            None,
            json!({ "id": "Form.ID", "sessionID": "string", "answer": "Form.Answer" }),
        )
    }

    pub fn cancelled() -> Definition {
        ephemeral(
            "form.cancelled",
            None,
            json!({ "id": "Form.ID", "sessionID": "string" }),
        )
    }

    pub fn definitions() -> Vec<Definition> {
        inventory(vec![Self::created(), Self::replied(), Self::cancelled()])
    }
}
