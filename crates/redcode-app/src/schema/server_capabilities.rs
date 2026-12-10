//! 1:1 port of `packages/schema/src/server-capabilities.ts`.

use crate::schema::capability;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Stable wire names. Add a version instead of inventing a new boolean when a contract evolves compatibly.
pub struct Feature;

impl Feature {
    pub const EVENT_ACKNOWLEDGEMENT: &'static str = "event.ack";
    pub const EVENT_RESUME: &'static str = "event.resume";
    pub const EXECUTION_GRAPH: &'static str = "session.execution-graph";
    pub const SESSION_OBSERVATION: &'static str = "session.observation";
    pub const WORKER_LEASE: &'static str = "worker.lease";
    pub const MEMORY_CAPTURES: &'static str = "diagnostics.memory-captures";
    pub const DELEGATION_ACTIVITY: &'static str = "harness.delegation-activity";
    pub const COMPUTER_USE_HARNESS_BINDING: &'static str = "harness.computer-use-binding";
    pub const AUTOMATION_OVERVIEW: &'static str = "automation.overview";
}

pub type Protocol = capability::Protocol;
pub type Version = capability::Version;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protocol: Option<Protocol>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub features: Option<capability::Features>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_observation: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worker_lease: Option<bool>,
}

/// Reads the versioned map first and bridges the two capabilities advertised by older Redcode
/// servers. Unknown features are unsupported rather than inferred from release versions or
/// endpoint presence.
pub fn supports(info: Option<&Info>, feature: &str, minimum: i64) -> bool {
    let Some(info) = info else {
        return false;
    };
    if let Some(features) = info.features.as_ref()
        && features.contains_key(feature)
    {
        let raw: BTreeMap<String, i64> = features
            .iter()
            .map(|(k, v)| (k.clone(), v.0.value()))
            .collect();
        return capability::supports(Some(&raw), feature, minimum);
    }
    if feature == Feature::SESSION_OBSERVATION {
        return minimum <= 1 && info.session_observation == Some(true);
    }
    if feature == Feature::WORKER_LEASE {
        return minimum <= 1 && info.worker_lease == Some(true);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn decodes_unknown_versioned_features_for_forward_compatible_negotiation() {
        let info: Info = serde_json::from_value(json!({
            "protocol": 1,
            "features": { "event.resume": 2, "future.transport": 3 }
        }))
        .unwrap();

        assert!(supports(Some(&info), Feature::EVENT_RESUME, 1));
        assert!(supports(Some(&info), Feature::EVENT_RESUME, 2));
        assert!(!supports(Some(&info), Feature::EVENT_RESUME, 3));
        assert!(supports(Some(&info), "future.transport", 3));
    }

    #[test]
    fn bridges_old_boolean_capabilities_without_inferring_unknown_features() {
        let info: Info = serde_json::from_value(json!({
            "sessionObservation": true,
            "workerLease": false
        }))
        .unwrap();

        assert!(supports(Some(&info), Feature::SESSION_OBSERVATION, 1));
        assert!(!supports(Some(&info), Feature::SESSION_OBSERVATION, 2));
        assert!(!supports(Some(&info), Feature::WORKER_LEASE, 1));
        assert!(!supports(Some(&info), "event.resume", 1));
    }

    #[test]
    fn prefers_an_explicit_versioned_feature_over_its_legacy_boolean() {
        let info: Info = serde_json::from_value(json!({
            "features": { "worker.lease": 2 },
            "workerLease": false
        }))
        .unwrap();

        assert!(supports(Some(&info), Feature::WORKER_LEASE, 2));
    }
}
