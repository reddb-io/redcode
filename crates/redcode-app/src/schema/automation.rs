//! 1:1 port of `packages/schema/src/automation.ts`.

use crate::schema::monitor;
use crate::schema::session_id::SessionID;
use crate::schema::session_message;
use crate::util::uuid::uuid;
use anyhow::{Result, bail};
use regex::Regex;
use serde::{Deserialize, Deserializer, Serialize, de};
use serde_json::{Map, Value};
use std::fmt;
use std::sync::LazyLock;

static AUTO_ID_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^auto_[\w-]+$").unwrap());
static ARUN_ID_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^arun_[\w-]+$").unwrap());
static TIME_OF_DAY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([01]\d|2[0-3]):[0-5]\d$").unwrap());
static TIME_ZONE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z]").unwrap());
static CURSOR_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\d{1,16}:auto_[\w-]+$").unwrap());

const MAX_TIMESTAMP: i64 = 8_640_000_000_000_000;
const MIN_INTERVAL_MS: i64 = 60_000;
const MAX_INTERVAL_MS: i64 = 31_536_000_000;

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct ID(String);

impl ID {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let s = value.into();
        if !AUTO_ID_RE.is_match(&s) {
            bail!("Invalid AutomationID: {s:?}");
        }
        Ok(Self(s))
    }

    pub fn create() -> Self {
        Self(format!("auto_{}", uuid()))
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

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct RunID(String);

impl RunID {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let s = value.into();
        if !ARUN_ID_RE.is_match(&s) {
            bail!("Invalid AutomationRunID: {s:?}");
        }
        Ok(Self(s))
    }

    pub fn create() -> Self {
        Self(format!("arun_{}", uuid()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for RunID {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Self::parse(s).map_err(de::Error::custom)
    }
}

impl fmt::Display for RunID {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct Timestamp(pub i64);

impl<'de> Deserialize<'de> for Timestamp {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let v = i64::deserialize(deserializer)?;
        if (0..=MAX_TIMESTAMP).contains(&v) {
            Ok(Self(v))
        } else {
            Err(de::Error::custom(format!("timestamp out of range: {v}")))
        }
    }
}

fn deserialize_interval_ms<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<i64, D::Error> {
    let v = i64::deserialize(deserializer)?;
    if (MIN_INTERVAL_MS..=MAX_INTERVAL_MS).contains(&v) {
        Ok(v)
    } else {
        Err(de::Error::custom(format!("everyMs out of range: {v}")))
    }
}

fn deserialize_time_of_day<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<String, D::Error> {
    let s = String::deserialize(deserializer)?;
    if TIME_OF_DAY_RE.is_match(&s) {
        Ok(s)
    } else {
        Err(de::Error::custom(format!("invalid timeOfDay: {s:?}")))
    }
}

fn deserialize_time_zone<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<String, D::Error> {
    let s = String::deserialize(deserializer)?;
    let len = s.encode_utf16().count();
    if (1..=100).contains(&len) && TIME_ZONE_RE.is_match(&s) {
        Ok(s)
    } else {
        Err(de::Error::custom(format!("invalid timeZone: {s:?}")))
    }
}

fn deserialize_weekdays<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<i64>, D::Error> {
    let days = Vec::<i64>::deserialize(deserializer)?;
    if !(1..=7).contains(&days.len()) || days.iter().any(|&d| !(1..=7).contains(&d)) {
        return Err(de::Error::custom("weekdays must contain 1..=7 ints in 1..=7"));
    }
    Ok(days)
}

fn deserialize_bounded_text<'de, D: Deserializer<'de>>(
    deserializer: D,
    min: usize,
    max: usize,
    label: &str,
) -> std::result::Result<String, D::Error> {
    let s = String::deserialize(deserializer)?;
    let len = s.encode_utf16().count();
    if (min..=max).contains(&len) {
        Ok(s)
    } else {
        Err(de::Error::custom(format!(
            "{label} length must be in {min}..={max}, got {len}"
        )))
    }
}

fn deserialize_server<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<String, D::Error> {
    deserialize_bounded_text(deserializer, 1, 160, "server")
}

fn deserialize_event<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<String, D::Error> {
    deserialize_bounded_text(deserializer, 1, 256, "event")
}

fn deserialize_title<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<String, D::Error> {
    deserialize_bounded_text(deserializer, 1, 160, "title")
}

fn deserialize_prompt<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<String, D::Error> {
    deserialize_bounded_text(deserializer, 1, 16_000, "prompt")
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Schedule {
    Once {
        at: Timestamp,
    },
    Interval {
        #[serde(rename = "everyMs", deserialize_with = "deserialize_interval_ms")]
        every_ms: i64,
    },
    FixedTime {
        #[serde(rename = "timeOfDay", deserialize_with = "deserialize_time_of_day")]
        time_of_day: String,
        #[serde(rename = "timeZone", deserialize_with = "deserialize_time_zone")]
        time_zone: String,
        #[serde(deserialize_with = "deserialize_weekdays")]
        weekdays: Vec<i64>,
    },
    McpEvent {
        #[serde(deserialize_with = "deserialize_server")]
        server: String,
        #[serde(deserialize_with = "deserialize_event")]
        event: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        arguments: Option<Map<String, Value>>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ConditionEquals {
    String(String),
    Number(f64),
    Bool(bool),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ConditionProbe {
    Http {
        url: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        method: Option<monitor::HttpMethod>,
        #[serde(skip_serializing_if = "Option::is_none")]
        expect_status: Option<monitor::ExpectStatus>,
        #[serde(skip_serializing_if = "Option::is_none")]
        json_path: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        equals: Option<ConditionEquals>,
        #[serde(skip_serializing_if = "Option::is_none")]
        contains: Option<String>,
    },
    Process(monitor::ProcessProbe),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConditionWhen {
    Matches,
    NotMatches,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConditionMode {
    OnMatch,
    OnChange,
}

/// A bounded, read-only observation made before a scheduled prompt is admitted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Condition {
    pub probe: ConditionProbe,
    pub when: ConditionWhen,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<ConditionMode>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Input {
    pub id: ID,
    #[serde(deserialize_with = "deserialize_title")]
    pub title: String,
    #[serde(deserialize_with = "deserialize_prompt")]
    pub prompt: String,
    pub schedule: Schedule,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub condition: Option<Condition>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub id: ID,
    #[serde(deserialize_with = "deserialize_title")]
    pub title: String,
    #[serde(deserialize_with = "deserialize_prompt")]
    pub prompt: String,
    pub schedule: Schedule,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub condition: Option<Condition>,
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub enabled: bool,
    pub next_at: Option<Timestamp>,
    pub created: Timestamp,
    pub updated: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverviewTrigger {
    Once,
    Interval,
    FixedTime,
    McpEvent,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverviewEvent {
    pub server: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub id: ID,
    #[serde(deserialize_with = "deserialize_title")]
    pub title: String,
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub session_title: Option<String>,
    pub directory: String,
    pub archived: bool,
    pub trigger: OverviewTrigger,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event: Option<OverviewEvent>,
    pub conditional: bool,
    pub enabled: bool,
    pub next_at: Option<Timestamp>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct OverviewCursor(String);

impl OverviewCursor {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let s = value.into();
        if !CURSOR_RE.is_match(&s) {
            bail!("Invalid Automation.OverviewCursor: {s:?}");
        }
        Ok(Self(s))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for OverviewCursor {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Self::parse(s).map_err(de::Error::custom)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunTrigger {
    Scheduled,
    Manual,
    McpEvent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Pending,
    Admitted,
    Failed,
    Skipped,
    Missed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunDelivery {
    None,
    Confirmed,
    Partial,
    Uncertain,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: RunID,
    #[serde(rename = "automationID")]
    pub automation_id: ID,
    #[serde(rename = "inboxID")]
    pub inbox_id: session_message::ID,
    pub trigger: RunTrigger,
    pub scheduled_at: Timestamp,
    pub created: Timestamp,
    pub updated: Timestamp,
    pub status: RunStatus,
    /// What the dispatcher knows about prompt delivery. Absent on records created by older servers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery: Option<RunDelivery>,
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn validates_ids_schedules_and_cursors() {
        let id = ID::create();
        assert!(id.as_str().starts_with("auto_"));
        assert!(ID::parse("bad_1").is_err());

        let run_id = RunID::create();
        assert!(run_id.as_str().starts_with("arun_"));
        assert!(RunID::parse("auto_1").is_err());

        assert!(OverviewCursor::parse("1700000000000:auto_123").is_ok());
        assert!(OverviewCursor::parse("not-a-cursor").is_err());

        let fixed: Schedule = serde_json::from_value(json!({
            "type": "fixed_time",
            "timeOfDay": "09:30",
            "timeZone": "America/Sao_Paulo",
            "weekdays": [1, 2, 3, 4, 5]
        }))
        .unwrap();
        assert!(matches!(fixed, Schedule::FixedTime { .. }));

        assert!(
            serde_json::from_value::<Schedule>(json!({
                "type": "interval",
                "everyMs": 59999
            }))
            .is_err()
        );
    }
}
