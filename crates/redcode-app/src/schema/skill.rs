//! 1:1 port of `packages/schema/src/skill.ts`.

use crate::schema::event::{Definition, ephemeral, inventory};
use crate::schema::schema::AbsolutePath;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fmt;

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ID(pub String);

impl fmt::Display for ID {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Name(pub String);

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectorySource {
    pub path: AbsolutePath,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UrlSource {
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Info {
    pub id: ID,
    pub name: Name,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autoinvoke: Option<bool>,
    pub path: AbsolutePath,
    pub content: String,
}

pub struct Event;

impl Event {
    pub fn updated() -> Definition {
        ephemeral("skill.updated", None, json!({}))
    }

    pub fn definitions() -> Vec<Definition> {
        inventory(vec![Self::updated()])
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmbeddedSource {
    pub skill: Info,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Source {
    Directory(DirectorySource),
    Url(UrlSource),
    Embedded(Box<EmbeddedSource>),
}

impl Source {
    pub fn equals(a: &Self, b: &Self) -> bool {
        match (a, b) {
            (Self::Directory(x), Self::Directory(y)) => x.path == y.path,
            (Self::Url(x), Self::Url(y)) => x.url == y.url,
            (Self::Embedded(x), Self::Embedded(y)) => x.skill.id == y.skill.id,
            _ => false,
        }
    }

    pub fn key(&self) -> String {
        match self {
            Self::Directory(d) => format!("directory:{}", d.path),
            Self::Url(u) => format!("url:{}", u.url),
            Self::Embedded(e) => format!("embedded:{}", e.skill.id),
        }
    }
}
