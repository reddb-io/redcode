//! 1:1 port of `packages/schema/src/intelligence.ts`.

use crate::schema::connection_check;
use crate::schema::credential;
use crate::schema::model;
use crate::schema::router;
use crate::schema::schema::NonNegativeInt;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Non-empty string (`Schema.String.check(Schema.isMinLength(1))`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct NonEmptyText(pub String);

impl NonEmptyText {
    pub fn parse(value: impl Into<String>) -> Result<Self, String> {
        let s = value.into();
        if s.is_empty() {
            Err("expected non-empty string".to_string())
        } else {
            Ok(Self(s))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for NonEmptyText {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Self::parse(s).map_err(de::Error::custom)
    }
}

/// Finite probability in `[0, 1]`.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Probability(pub f64);

impl Probability {
    pub fn parse(value: f64) -> Result<Self, String> {
        if value.is_finite() && (0.0..=1.0).contains(&value) {
            Ok(Self(value))
        } else {
            Err(format!("expected probability in [0, 1], got {value}"))
        }
    }
}

impl Serialize for Probability {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_f64(self.0)
    }
}

impl<'de> Deserialize<'de> for Probability {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let v = f64::deserialize(deserializer)?;
        Self::parse(v).map_err(de::Error::custom)
    }
}

/// Finite non-negative number (`>= 0`).
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct NonNegativeFinite(pub f64);

impl Serialize for NonNegativeFinite {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_f64(self.0)
    }
}

impl<'de> Deserialize<'de> for NonNegativeFinite {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let v = f64::deserialize(deserializer)?;
        if v.is_finite() && v >= 0.0 {
            Ok(Self(v))
        } else {
            Err(de::Error::custom("expected finite number >= 0"))
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionEndpoint {
    Systemone,
    Decisions,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EvaluatorTransport {
    OpencodeZen,
    Openrouter,
    Typesafe,
    RedRouter,
    CloudflareAiGateway,
    Vercel,
    Vivgrid,
    NanoGpt,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluatorConnection {
    pub transport: EvaluatorTransport,
    #[serde(rename = "baseURL")]
    pub base_url: NonEmptyText,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<NonEmptyText>,
    #[serde(rename = "credentialID", skip_serializing_if = "Option::is_none")]
    pub credential_id: Option<credential::ID>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<DecisionEndpoint>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Evaluator {
    pub transport: EvaluatorTransport,
    #[serde(rename = "baseURL")]
    pub base_url: NonEmptyText,
    pub model: NonEmptyText,
    #[serde(rename = "credentialID", skip_serializing_if = "Option::is_none")]
    pub credential_id: Option<credential::ID>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<DecisionEndpoint>,
}

/// `observe` records S1 recommendations while S2 follows the single-reasoning path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reasoning {
    Single,
    Dual,
    Observe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnboardingState {
    Pending,
    Deferred,
    Completed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<Reasoning>,
    pub onboarding: OnboardingState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub principal: Option<model::Ref>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fast: Option<model::Ref>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evaluator: Option<Evaluator>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Save {
    pub settings: Settings,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key: Option<NonEmptyText>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NoulCriteria {
    #[serde(rename = "true")]
    pub when_true: Value,
    #[serde(rename = "false")]
    pub when_false: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Question {
    Noul {
        instructions: Value,
        #[serde(skip_serializing_if = "Option::is_none")]
        criteria: Option<NoulCriteria>,
        #[serde(skip_serializing_if = "Option::is_none")]
        sources: Option<BTreeMap<String, String>>,
    },
    Choice {
        instructions: Value,
        criteria: Map<String, Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        sources: Option<BTreeMap<String, String>>,
    },
    Score {
        instructions: Value,
        #[serde(deserialize_with = "deserialize_score_criteria")]
        criteria: Vec<Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        sources: Option<BTreeMap<String, String>>,
    },
}

fn deserialize_score_criteria<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Value>, D::Error> {
    let items = Vec::<Value>::deserialize(deserializer)?;
    if (2..=10).contains(&items.len()) {
        Ok(items)
    } else {
        Err(de::Error::custom(format!(
            "score criteria must have between 2 and 10 entries, got {}",
            items.len()
        )))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Answer {
    Noul {
        noul: Probability,
    },
    Choice {
        choice: NonEmptyText,
        probabilities: BTreeMap<String, Probability>,
        confidence: Probability,
    },
    Score {
        score: f64,
        legend: Map<String, Value>,
        probabilities: BTreeMap<String, Probability>,
        confidence: Probability,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResponseUsage {
    pub input_tokens: NonNegativeInt,
    pub output_tokens: NonNegativeInt,
    /// Reported USD charge, including an explicitly free response.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<NonNegativeFinite>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub model: NonEmptyText,
    pub answers: BTreeMap<String, Answer>,
    pub usage: ResponseUsage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    ContextCuration,
    PromptClassification,
    ResponseQuality,
    ToolUsage,
    TaskQuality,
    Todos,
    Plan,
    Feedback,
    DesignCompletion,
    Compaction,
    CompactNow,
    TaskCompletion,
    GoalCompletion,
    SubagentBrief,
    SessionProgress,
    SubagentResult,
    DesignTarget,
    DesignAnalysis,
    DesignSystemDetect,
    GoalCommand,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Accepted,
    NeedsRevision,
    Inconclusive,
    Unavailable,
}

/// The probability at or above which System One establishes a response issue. Below it the issue is
/// unresolved, not found: repairing on it rewrites a sound answer, and the revision reads to the
/// user as the agent replying to itself.
pub const REPAIR_CONFIDENCE: f64 = 0.75;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvaluationKind {
    Classification,
    Gate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvaluationEvaluator {
    pub transport: EvaluatorTransport,
    #[serde(rename = "baseURL")]
    pub base_url: NonEmptyText,
    pub model: NonEmptyText,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvaluationUsage {
    pub input_tokens: i64,
    pub output_tokens: i64,
    /// Sum of known USD charges; absent when no charge was reported.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<NonNegativeFinite>,
    /// Some dispatched work has unknown pricing, even if other batches reported a charge.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unpriced: Option<NonNegativeInt>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Evaluation {
    pub id: NonEmptyText,
    pub fingerprint: NonEmptyText,
    #[serde(rename = "sessionID")]
    pub session_id: String,
    pub operation: Operation,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<EvaluationKind>,
    #[serde(rename = "subjectID", skip_serializing_if = "Option::is_none")]
    pub subject_id: Option<String>,
    #[serde(rename = "candidateID", skip_serializing_if = "Option::is_none")]
    pub candidate_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attempt: Option<NonNegativeInt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<Reasoning>,
    pub policy: String,
    pub decision: Decision,
    pub model: String,
    pub answers: BTreeMap<String, Answer>,
    pub issues: Vec<String>,
    /// Per subject, the bounded workspace state the review read; absent when no snapshot was read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read: Option<Value>,
    pub created: f64,
    pub duration: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evaluator: Option<EvaluationEvaluator>,
    pub usage: EvaluationUsage,
}

/// A connected RedRouter that serves System One with the saved provider key.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DetectedRouter {
    #[serde(rename = "providerID")]
    pub provider_id: NonEmptyText,
    #[serde(rename = "baseURL")]
    pub base_url: NonEmptyText,
    pub detection: router::Detection,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evaluator: Option<Evaluator>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recommended: Option<router::Recommendations>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvaluatorOption {
    pub name: NonEmptyText,
    pub configured: bool,
    pub evaluator: EvaluatorConnection,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Observations {
    pub pending: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectiveSource {
    Session,
    Flag,
    Config,
    Default,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectiveReasoning {
    pub reasoning: Reasoning,
    pub source: EffectiveSource,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub settings: Settings,
    pub environment: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub observations: Option<Observations>,
    pub evaluators: Vec<EvaluatorOption>,
    pub effective: EffectiveReasoning,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub router: Option<DetectedRouter>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelEntry {
    pub id: NonEmptyText,
    pub name: NonEmptyText,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<DecisionEndpoint>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Models {
    pub models: Vec<ModelEntry>,
    pub manual: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Probe {
    pub evaluator: Evaluator,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key: Option<NonEmptyText>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Discovery {
    pub evaluator: EvaluatorConnection,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key: Option<NonEmptyText>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Check {
    pub ok: bool,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<DecisionEndpoint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requests: Option<Vec<connection_check::Request>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionMode {
    pub reasoning: Option<Reasoning>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OmittedEntry {
    #[serde(rename = "messageID")]
    pub message_id: NonEmptyText,
    pub hash: NonEmptyText,
    #[serde(rename = "evaluationID")]
    pub evaluation_id: NonEmptyText,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Curation {
    pub id: NonEmptyText,
    #[serde(rename = "sessionID")]
    pub session_id: String,
    #[serde(rename = "subjectID")]
    pub subject_id: NonEmptyText,
    pub policy: NonEmptyText,
    pub created: f64,
    pub omitted: Vec<OmittedEntry>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LearningCandidateStatus {
    Proposed,
    Approved,
    Rejected,
}

fn deserialize_min_two_texts<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<NonEmptyText>, D::Error> {
    let items = Vec::<NonEmptyText>::deserialize(deserializer)?;
    if items.len() >= 2 {
        Ok(items)
    } else {
        Err(de::Error::custom(format!(
            "evaluations must have at least 2 entries, got {}",
            items.len()
        )))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LearningCandidate {
    pub id: NonEmptyText,
    #[serde(rename = "sessionID")]
    pub session_id: String,
    #[serde(rename = "subjectID")]
    pub subject_id: NonEmptyText,
    pub policy: NonEmptyText,
    pub created: f64,
    pub status: LearningCandidateStatus,
    #[serde(deserialize_with = "deserialize_min_two_texts")]
    pub evaluations: Vec<NonEmptyText>,
    pub proposal: NonEmptyText,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Artifact {
    Curation(Curation),
    Learning(LearningCandidate),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LearningReviewStatus {
    Approved,
    Rejected,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearningReview {
    pub status: LearningReviewStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn validates_probability_and_score_criteria_bounds() {
        assert!(serde_json::from_value::<Probability>(json!(0.75)).is_ok());
        assert!(serde_json::from_value::<Probability>(json!(1.1)).is_err());
        assert!(serde_json::from_value::<Probability>(json!(-0.1)).is_err());

        let valid_score = json!({
            "type": "score",
            "instructions": "rate",
            "criteria": ["bad", "good"]
        });
        assert!(serde_json::from_value::<Question>(valid_score).is_ok());

        let too_short = json!({
            "type": "score",
            "instructions": "rate",
            "criteria": ["only-one"]
        });
        assert!(serde_json::from_value::<Question>(too_short).is_err());
    }

    #[test]
    fn artifact_round_trips_and_enforces_learning_min_evaluations() {
        let curation = json!({
            "type": "curation",
            "id": "art_1",
            "sessionID": "ses_1",
            "subjectID": "sub_1",
            "policy": "default",
            "created": 100.0,
            "omitted": [{ "messageID": "m1", "hash": "h1", "evaluationID": "e1" }]
        });
        let decoded: Artifact = serde_json::from_value(curation.clone()).unwrap();
        assert_eq!(serde_json::to_value(&decoded).unwrap(), curation);

        let too_few = json!({
            "type": "learning",
            "id": "art_2",
            "sessionID": "ses_1",
            "subjectID": "sub_1",
            "policy": "default",
            "created": 100.0,
            "status": "proposed",
            "evaluations": ["only_one"],
            "proposal": "improve"
        });
        assert!(serde_json::from_value::<Artifact>(too_few).is_err());
    }
}
