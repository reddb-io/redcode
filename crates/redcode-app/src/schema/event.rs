//! 1:1 port of `packages/schema/src/event.ts`.

use crate::schema::identifier::ascending;
use crate::schema::location;
use anyhow::{Result, bail};
use serde::{Deserialize, Deserializer, Serialize, de};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct ID(String);

impl ID {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let s = value.into();
        if !s.starts_with("evt_") {
            bail!("Event.ID must start with 'evt_', got {s:?}");
        }
        Ok(Self(s))
    }

    pub fn create() -> Self {
        Self(format!("evt_{}", ascending()))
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

/// Position in one aggregate's durable log.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct Seq(i64);

impl Seq {
    pub fn new(value: i64) -> Result<Self> {
        if value < 0 {
            bail!("Event.Seq must be >= 0, got {value}");
        }
        Ok(Self(value))
    }

    pub fn value(self) -> i64 {
        self.0
    }
}

impl<'de> Deserialize<'de> for Seq {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let v = i64::deserialize(deserializer)?;
        Self::new(v).map_err(de::Error::custom)
    }
}

/// Durable schema version of one event type, from the event definition that committed it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct Version(i64);

impl Version {
    pub fn new(value: i64) -> Result<Self> {
        if value < 1 {
            bail!("Event.Version must be >= 1, got {value}");
        }
        Ok(Self(value))
    }

    pub fn value(self) -> i64 {
        self.0
    }
}

impl<'de> Deserialize<'de> for Version {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let v = i64::deserialize(deserializer)?;
        Self::new(v).map_err(de::Error::custom)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DurableEnvelope {
    #[serde(rename = "aggregateID")]
    pub aggregate_id: String,
    pub seq: Seq,
    pub version: Version,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DurableSpec {
    pub version: i64,
    pub aggregate: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DurableDefinition {
    pub r#type: String,
    pub identifier: String,
    pub durable: DurableSpec,
    pub data: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EphemeralDefinition {
    pub r#type: String,
    pub identifier: String,
    pub data: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "durability", rename_all = "snake_case")]
pub enum Definition {
    Durable(DurableDefinition),
    Ephemeral(EphemeralDefinition),
}

impl Definition {
    pub fn event_type(&self) -> &str {
        match self {
            Self::Durable(d) => &d.r#type,
            Self::Ephemeral(e) => &e.r#type,
        }
    }

    pub fn durable_spec(&self) -> Option<&DurableSpec> {
        match self {
            Self::Durable(d) => Some(&d.durable),
            Self::Ephemeral(_) => None,
        }
    }
}

pub type Data = Value;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Payload<D = Data> {
    pub id: ID,
    pub r#type: String,
    pub created: f64,
    pub data: D,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub durable: Option<DurableEnvelope>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<location::Ref>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
}

pub fn durable(
    event_type: impl Into<String>,
    identifier: Option<&str>,
    spec: DurableSpec,
    schema: Value,
) -> Definition {
    let event_type = event_type.into();
    let identifier = identifier.unwrap_or(&event_type).to_owned();
    Definition::Durable(DurableDefinition {
        r#type: event_type,
        identifier,
        durable: spec,
        data: schema,
    })
}

pub fn ephemeral(
    event_type: impl Into<String>,
    identifier: Option<&str>,
    schema: Value,
) -> Definition {
    let event_type = event_type.into();
    let identifier = identifier.unwrap_or(&event_type).to_owned();
    Definition::Ephemeral(EphemeralDefinition {
        r#type: event_type,
        identifier,
        data: schema,
    })
}

pub fn inventory(definitions: Vec<Definition>) -> Vec<Definition> {
    definitions
}

pub fn latest(definitions: &[Definition]) -> Result<BTreeMap<String, Definition>> {
    let mut result: BTreeMap<String, Definition> = BTreeMap::new();
    for definition in definitions {
        let key = definition.event_type();
        match result.get(key) {
            None => {
                result.insert(key.to_owned(), definition.clone());
            }
            Some(existing) => {
                if let (Some(def_dur), Some(ex_dur)) =
                    (definition.durable_spec(), existing.durable_spec())
                    && def_dur.version != ex_dur.version
                {
                    if def_dur.version > ex_dur.version {
                        result.insert(key.to_owned(), definition.clone());
                    }
                    continue;
                }
                if definition != existing {
                    bail!("Duplicate latest event definition for {key}");
                }
            }
        }
    }
    Ok(result)
}

pub fn versioned_type(event_type: &str, version: i64) -> String {
    format!("{event_type}.{version}")
}

pub fn durable_map(definitions: &[Definition]) -> Result<BTreeMap<String, DurableDefinition>> {
    let mut result: BTreeMap<String, DurableDefinition> = BTreeMap::new();
    for definition in definitions {
        let Definition::Durable(dur) = definition else {
            continue;
        };
        let key = versioned_type(&dur.r#type, dur.durable.version);
        if result.contains_key(&key) {
            bail!("Duplicate durable event definition for {key}");
        }
        result.insert(key, dur.clone());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn resolves_latest_durable_versions_and_rejects_duplicates() {
        let v1 = durable(
            "session.created",
            None,
            DurableSpec {
                version: 1,
                aggregate: "session".into(),
            },
            json!({}),
        );
        let v2 = durable(
            "session.created",
            None,
            DurableSpec {
                version: 2,
                aggregate: "session".into(),
            },
            json!({}),
        );
        let eph = ephemeral("session.ping", None, json!({}));

        let list = inventory(vec![v1.clone(), v2.clone(), eph.clone()]);
        let map = latest(&list).unwrap();
        assert_eq!(map.get("session.created"), Some(&v2));
        assert_eq!(map.get("session.ping"), Some(&eph));

        let dmap = durable_map(&list).unwrap();
        assert!(dmap.contains_key("session.created.1"));
        assert!(dmap.contains_key("session.created.2"));
        assert!(!dmap.contains_key("session.ping.1"));

        let dup = durable_map(&[v1.clone(), v1]);
        assert!(dup.is_err());

        assert!(ID::create().as_str().starts_with("evt_"));
        assert!(Seq::new(0).is_ok());
        assert!(Seq::new(-1).is_err());
        assert!(Version::new(1).is_ok());
        assert!(Version::new(0).is_err());
    }
}
