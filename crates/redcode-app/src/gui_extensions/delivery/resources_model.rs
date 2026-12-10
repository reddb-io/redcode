//! 1:1 port of `packages/gui-extensions/src/delivery/resources-model.ts`.

use crate::schema::harness;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::sync::LazyLock;
use url::Url;

pub const RESOURCE_KEY: &str = "redcode.delivery";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeliverySection {
    Overview,
    Resources,
    Skills,
    Monitors,
    Hooks,
    Automations,
    Artifacts,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarnessRunRef {
    #[serde(rename = "runID")]
    pub run_id: String,
    pub driver: harness::Driver,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryResourcesValue {
    pub version: u8,
    pub pull_requests: Vec<String>,
    pub harnesses: Vec<HarnessRunRef>,
}

impl Default for DeliveryResourcesValue {
    fn default() -> Self {
        Self {
            version: 1,
            pull_requests: Vec::new(),
            harnesses: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliveryResourcesResult {
    pub invalid: bool,
    pub value: DeliveryResourcesValue,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum ResourceChange {
    AddPr {
        url: String,
    },
    RemovePr {
        url: String,
    },
    AddHarness {
        #[serde(rename = "runID")]
        run_id: String,
        driver: harness::Driver,
    },
    RemoveHarness {
        #[serde(rename = "runID")]
        run_id: String,
        driver: harness::Driver,
    },
}

static PR_PATH_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^/[\w.-]+/[\w.-]+/pull/[1-9]\d*/?$").unwrap());

fn decode_resources(value: &Value) -> Option<DeliveryResourcesValue> {
    let obj = value.as_object()?;
    if obj.get("version").and_then(Value::as_u64) != Some(1) {
        return None;
    }

    let raw_prs = obj.get("pullRequests")?.as_array()?;
    let mut pull_requests = Vec::with_capacity(raw_prs.len());
    for item in raw_prs {
        let s = item.as_str()?;
        pull_request_url(s)?;
        pull_requests.push(s.to_string());
    }

    let raw_harnesses = obj.get("harnesses")?.as_array()?;
    let mut harnesses = Vec::with_capacity(raw_harnesses.len());
    for item in raw_harnesses {
        let entry = item.as_object()?;
        let run_id = entry.get("runID")?.as_str()?;
        if run_id.is_empty() {
            return None;
        }
        let driver: harness::Driver = serde_json::from_value(entry.get("driver")?.clone()).ok()?;
        harnesses.push(HarnessRunRef {
            run_id: run_id.to_string(),
            driver,
        });
    }

    Some(DeliveryResourcesValue {
        version: 1,
        pull_requests,
        harnesses,
    })
}

/// Decode the extension's opaque annotation once; unknown versions remain read-only.
pub fn delivery_resources(metadata: Option<&Map<String, Value>>) -> DeliveryResourcesResult {
    let value = metadata.and_then(|m| m.get(RESOURCE_KEY));
    let parsed = value.and_then(decode_resources);
    DeliveryResourcesResult {
        invalid: value.is_some() && parsed.is_none(),
        value: parsed.unwrap_or_default(),
    }
}

pub fn change_resources(
    resources: &DeliveryResourcesValue,
    change: ResourceChange,
) -> DeliveryResourcesValue {
    match change {
        ResourceChange::AddPr { url } => {
            let mut seen = HashSet::new();
            let mut pull_requests = Vec::with_capacity(resources.pull_requests.len() + 1);
            for existing in &resources.pull_requests {
                if seen.insert(existing.clone()) {
                    pull_requests.push(existing.clone());
                }
            }
            if seen.insert(url.clone()) {
                pull_requests.push(url);
            }
            DeliveryResourcesValue {
                pull_requests,
                ..resources.clone()
            }
        }
        ResourceChange::RemovePr { url } => DeliveryResourcesValue {
            pull_requests: resources
                .pull_requests
                .iter()
                .filter(|existing| **existing != url)
                .cloned()
                .collect(),
            ..resources.clone()
        },
        ResourceChange::RemoveHarness { run_id, .. } => DeliveryResourcesValue {
            harnesses: resources
                .harnesses
                .iter()
                .filter(|run| run.run_id != run_id)
                .cloned()
                .collect(),
            ..resources.clone()
        },
        ResourceChange::AddHarness { run_id, driver } => {
            if resources.harnesses.iter().any(|run| run.run_id == run_id) {
                return resources.clone();
            }
            let mut harnesses = resources.harnesses.clone();
            harnesses.push(HarnessRunRef { run_id, driver });
            DeliveryResourcesValue {
                harnesses,
                ..resources.clone()
            }
        }
    }
}

/// Canonical links retain repository and PR identity, dropping view-specific query/fragment data.
pub fn pull_request_url(value: &str) -> Option<String> {
    let url = Url::parse(value.trim()).ok()?;
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    if !PR_PATH_RE.is_match(url.path()) {
        return None;
    }
    let path = url.path().strip_suffix('/').unwrap_or(url.path());
    Some(format!("{}{path}", url.origin().ascii_serialization()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalizes_repository_pr_identities_and_rejects_non_pr_and_executable_links() {
        assert_eq!(
            pull_request_url(" https://github.com/reddb-io/redcode/pull/42/?tab=files#diff ")
                .as_deref(),
            Some("https://github.com/reddb-io/redcode/pull/42")
        );
        assert_eq!(
            pull_request_url("https://git.example.com/team/project/pull/7").as_deref(),
            Some("https://git.example.com/team/project/pull/7")
        );
        for value in [
            "javascript:alert(1)",
            "file:///repo/pull/42",
            "http://github.com/a/b/pull/1",
            "https://user:secret@github.com/a/b/pull/1",
            "https://github.com/a/b/issues/1",
            "https://github.com/a/b/pull/0",
            "not a URL",
        ] {
            assert_eq!(pull_request_url(value), None, "value={value}");
        }
    }

    #[test]
    fn unsupported_annotations_stay_distinguishable_from_empty_resource_list() {
        assert!(!delivery_resources(None).invalid);

        let v2 = json!({ "redcode.delivery": { "version": 2, "pullRequests": [], "harnesses": [] } });
        assert!(delivery_resources(v2.as_object()).invalid);

        let bad_pr = json!({ "redcode.delivery": { "version": 1, "pullRequests": ["javascript:alert(1)"], "harnesses": [] } });
        assert!(delivery_resources(bad_pr.as_object()).invalid);

        let valid = json!({
            "redcode.delivery": {
                "version": 1,
                "pullRequests": ["https://github.com/a/b/pull/7"],
                "harnesses": [{ "driver": "codex", "runID": "run-one" }]
            }
        });
        assert!(!delivery_resources(valid.as_object()).invalid);
    }
}
