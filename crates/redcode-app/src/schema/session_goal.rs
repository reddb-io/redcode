//! 1:1 port of `packages/schema/src/session-goal.ts`.

use crate::schema::agent;
use crate::schema::model;
use crate::schema::schema::{NonNegativeInt, PositiveInt};
use crate::schema::session_budget;
use crate::schema::session_id::SessionID;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Active,
    Waiting,
    Paused,
    Blocked,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Design,
    Plan,
    Build,
}

fn deserialize_objective<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let s = String::deserialize(deserializer)?;
    let len = s.encode_utf16().count();
    if (1..=16_000).contains(&len) {
        Ok(s)
    } else {
        Err(de::Error::custom(format!(
            "objective length must be in 1..=16000, got {len}"
        )))
    }
}

fn deserialize_max_turns<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<PositiveInt>, D::Error> {
    let value = Option::<PositiveInt>::deserialize(deserializer)?;
    if let Some(v) = value
        && v.value() > 1_000
    {
        return Err(de::Error::custom(format!(
            "maxTurns must be <= 1000, got {}",
            v.value()
        )));
    }
    Ok(value)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Input {
    #[serde(deserialize_with = "deserialize_objective")]
    pub objective: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub criteria: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gates: Option<Vec<String>>,
    #[serde(
        default,
        deserialize_with = "deserialize_max_turns",
        skip_serializing_if = "Option::is_none"
    )]
    pub max_turns: Option<PositiveInt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<agent::ID>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<model::Ref>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop_after: Option<Scope>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub execute_plan: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub path: String,
    pub hash: String,
    pub bytes: NonNegativeInt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turns {
    pub used: NonNegativeInt,
    pub max: PositiveInt,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    pub command: String,
    pub exit_code: f64,
    pub output: String,
    pub at: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub id: String,
    #[serde(rename = "sessionID")]
    pub session_id: SessionID,
    pub revision: NonNegativeInt,
    pub objective: String,
    pub criteria: Vec<String>,
    pub gates: Vec<String>,
    pub stop_after: Scope,
    pub execute_plan: bool,
    pub status: Status,
    pub reason: String,
    /// Historical field name retained for imported goals; V2 accounts logical Steps.
    pub turns: Turns,
    pub tokens: NonNegativeInt,
    pub reviews: NonNegativeInt,
    pub evidence: Vec<Evidence>,
    pub checks: Vec<CheckResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub budget: Option<session_budget::Limits>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spend_start: Option<session_budget::Totals>,
    pub created: f64,
    pub updated: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlAction {
    Pause,
    Resume,
    Drop,
    Budget,
}

fn deserialize_optional_nullable_positive_f64<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<f64>>, D::Error> {
    let inner = Option::<f64>::deserialize(deserializer)?;
    if let Some(v) = inner
        && (!v.is_finite() || v <= 0.0)
    {
        return Err(de::Error::custom(format!(
            "maxCostUsd must be finite and > 0, got {v}"
        )));
    }
    Ok(Some(inner))
}

fn deserialize_optional_nullable_positive_int<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<PositiveInt>>, D::Error> {
    let inner = Option::<PositiveInt>::deserialize(deserializer)?;
    Ok(Some(inner))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Control {
    pub action: ControlAction,
    #[serde(
        default,
        deserialize_with = "deserialize_max_turns",
        skip_serializing_if = "Option::is_none"
    )]
    pub max_turns: Option<PositiveInt>,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_nullable_positive_f64",
        skip_serializing_if = "Option::is_none"
    )]
    pub max_cost_usd: Option<Option<f64>>,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_nullable_positive_int",
        skip_serializing_if = "Option::is_none"
    )]
    pub max_tokens: Option<Option<PositiveInt>>,
}

/// What one `/goal` command can ask for; `set` starts a goal and `status` shows the current one.
pub const COMMAND_ACTIONS: [&str; 6] = ["set", "pause", "resume", "drop", "budget", "status"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandAction {
    Set,
    Pause,
    Resume,
    Drop,
    Budget,
    Status,
}

fn deserialize_command_text<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<String, D::Error> {
    let s = String::deserialize(deserializer)?;
    let len = s.encode_utf16().count();
    if len <= 16_000 {
        Ok(s)
    } else {
        Err(de::Error::custom(format!(
            "command text length must be <= 16000, got {len}"
        )))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandInput {
    #[serde(deserialize_with = "deserialize_command_text")]
    pub text: String,
}

fn deserialize_optional_confidence<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<f64>, D::Error> {
    let v = Option::<f64>::deserialize(deserializer)?;
    if let Some(c) = v
        && (!c.is_finite() || !(0.0..=1.0).contains(&c))
    {
        return Err(de::Error::custom(format!(
            "confidence must be in [0, 1], got {c}"
        )));
    }
    Ok(v)
}

/// How the text after `/goal` was read: an action to take, or the interpretations to ask the user about.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommandReading {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<CommandAction>,
    pub options: Vec<CommandAction>,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_confidence",
        skip_serializing_if = "Option::is_none"
    )]
    pub confidence: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ErrorTag;

impl Serialize for ErrorTag {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str("SessionGoal.Error")
    }
}

impl<'de> Deserialize<'de> for ErrorTag {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        if s == "SessionGoal.Error" {
            Ok(Self)
        } else {
            Err(de::Error::custom(format!(
                "expected tag SessionGoal.Error, got {s}"
            )))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Error {
    #[serde(rename = "_tag", default)]
    tag: ErrorTag,
    pub message: String,
}

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            tag: ErrorTag,
            message: message.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn validates_goal_input_control_and_error() {
        assert!(serde_json::from_value::<Input>(json!({ "objective": "" })).is_err());
        assert!(
            serde_json::from_value::<Input>(json!({ "objective": "ship it", "maxTurns": 1001 }))
                .is_err()
        );
        let ok: Input =
            serde_json::from_value(json!({ "objective": "ship it", "maxTurns": 10 })).unwrap();
        assert_eq!(ok.max_turns, Some(PositiveInt::new(10).unwrap()));

        let clear_budget: Control = serde_json::from_value(json!({
            "action": "budget",
            "maxCostUsd": null,
            "maxTokens": 5000
        }))
        .unwrap();
        assert_eq!(clear_budget.max_cost_usd, Some(None));
        assert_eq!(
            clear_budget.max_tokens,
            Some(Some(PositiveInt::new(5000).unwrap()))
        );
        assert!(
            serde_json::from_value::<Control>(json!({ "action": "budget", "maxCostUsd": 0 }))
                .is_err()
        );

        let err = Error::new("invalid goal");
        assert_eq!(
            serde_json::to_value(&err).unwrap(),
            json!({ "_tag": "SessionGoal.Error", "message": "invalid goal" })
        );
    }
}
