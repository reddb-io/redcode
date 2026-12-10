//! 1:1 port of `packages/schema/src/worktree.ts`.

use crate::schema::event::{Definition, DurableSpec, durable, ephemeral, inventory};
use crate::schema::project;
use crate::schema::schema::AbsolutePath;
use anyhow::{Result, bail};
use regex::Regex;
use serde::{Deserialize, Deserializer, Serialize, de};
use serde_json::json;
use std::fmt;
use std::sync::LazyLock;

static COMMIT_ID_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:[0-9a-f]{40}|[0-9a-f]{64})$").unwrap());

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct StrategyID(String);

impl StrategyID {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let trimmed = value.into().trim().to_owned();
        if trimmed.is_empty() {
            bail!("Worktree.StrategyID must not be empty");
        }
        Ok(Self(trimmed))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for StrategyID {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Self::parse(s).map_err(de::Error::custom)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct CommitID(String);

impl CommitID {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let s = value.into();
        if !COMMIT_ID_PATTERN.is_match(&s) {
            bail!("Invalid Git CommitID: {s:?}");
        }
        Ok(Self(s))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for CommitID {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Self::parse(s).map_err(de::Error::custom)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateInput {
    #[serde(rename = "projectID")]
    pub project_id: project::ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<AbsolutePath>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directory: Option<AbsolutePath>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoveInput {
    #[serde(rename = "projectID")]
    pub project_id: project::ID,
    pub directory: AbsolutePath,
    pub force: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Info {
    pub directory: AbsolutePath,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Directory {
    pub directory: AbsolutePath,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strategy: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListEntryType {
    Root,
    Worktree,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListEntry {
    pub directory: AbsolutePath,
    pub r#type: ListEntryType,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InspectInput {
    #[serde(rename = "projectID")]
    pub project_id: project::ID,
    pub directory: AbsolutePath,
    pub target: AbsolutePath,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub directory: AbsolutePath,
    pub target: AbsolutePath,
    pub branch: Option<String>,
    pub head: String,
    pub target_head: String,
    pub dirty: bool,
    pub target_dirty: bool,
    pub status: String,
    pub diff: String,
    pub truncated: bool,
    pub managed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrateInput {
    #[serde(rename = "projectID")]
    pub project_id: project::ID,
    pub directory: AbsolutePath,
    pub target: AbsolutePath,
    pub head: String,
    pub target_head: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntegrationSource {
    pub directory: AbsolutePath,
    pub head: CommitID,
}

fn deserialize_bounded_sources<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<IntegrationSource>, D::Error> {
    let sources = Vec::<IntegrationSource>::deserialize(deserializer)?;
    if sources.is_empty() || sources.len() > 32 {
        return Err(de::Error::custom(
            "Worktree integration sources must contain between 1 and 32 entries",
        ));
    }
    Ok(sources)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepareIntegrationInput {
    #[serde(rename = "projectID")]
    pub project_id: project::ID,
    pub target: AbsolutePath,
    pub target_head: CommitID,
    #[serde(deserialize_with = "deserialize_bounded_sources")]
    pub sources: Vec<IntegrationSource>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntegrationStatus {
    Ready,
    Conflicted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntegrationStepStatus {
    Included,
    FastForward,
    Merged,
    Conflicted,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntegrationStep {
    pub directory: AbsolutePath,
    pub head: CommitID,
    pub status: IntegrationStepStatus,
    pub conflicts: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationCandidate {
    #[serde(rename = "projectID")]
    pub project_id: project::ID,
    pub target: AbsolutePath,
    pub target_head: CommitID,
    #[serde(deserialize_with = "deserialize_bounded_sources")]
    pub sources: Vec<IntegrationSource>,
    pub status: IntegrationStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head: Option<CommitID>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tree: Option<CommitID>,
    pub steps: Vec<IntegrationStep>,
    pub diff: String,
    pub truncated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyIntegrationInput {
    #[serde(rename = "projectID")]
    pub project_id: project::ID,
    pub target: AbsolutePath,
    pub target_head: CommitID,
    #[serde(deserialize_with = "deserialize_bounded_sources")]
    pub sources: Vec<IntegrationSource>,
    pub candidate_head: CommitID,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckpointInput {
    #[serde(rename = "projectID")]
    pub project_id: project::ID,
    pub directory: AbsolutePath,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveInput {
    #[serde(rename = "projectID")]
    pub project_id: project::ID,
    pub directory: AbsolutePath,
    pub head: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Archive {
    pub reference: String,
    pub head: String,
    pub created_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationError {
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub force_required: Option<bool>,
}

impl OperationError {
    pub const TAG: &'static str = "Worktree.OperationError";
}

impl fmt::Display for OperationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for OperationError {}

pub type List = Vec<Directory>;

pub struct Event;

impl Event {
    pub fn updated() -> Definition {
        ephemeral("worktree.updated", None, json!({ "projectID": "Project.ID" }))
    }

    pub fn resolved() -> Definition {
        durable(
            "worktree.resolved",
            None,
            DurableSpec {
                aggregate: "projectID".into(),
                version: 1,
            },
            json!({
                "projectID": "Project.ID",
                "directory": "AbsolutePath",
                "previous": "Project.ID",
                "adopted": "Project.ID[]?"
            }),
        )
    }

    pub fn definitions() -> Vec<Definition> {
        inventory(vec![Self::updated(), Self::resolved()])
    }
}

#[derive(Clone, Debug)]
pub struct AdoptSession<'a> {
    pub project_id: &'a str,
    pub directory: &'a str,
    pub workspace_id: Option<&'a str>,
}

#[derive(Clone, Debug)]
pub struct AdoptEvent<'a> {
    pub project_id: &'a str,
    pub directory: &'a str,
    pub previous: &'a str,
    pub adopted: &'a [String],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdoptedProject {
    pub project_id: String,
    pub subpath: Option<String>,
}

fn normalize_path(value: &str) -> String {
    let mut result = String::new();
    for segment in value.replace('\\', "/").split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            if let Some(pos) = result.rfind('/') {
                result.truncate(pos);
            } else {
                result.clear();
            }
            continue;
        }
        result.push('/');
        result.push_str(segment);
    }
    result
}

pub fn adopt(session: &AdoptSession<'_>, event: &AdoptEvent<'_>) -> Option<AdoptedProject> {
    if session.workspace_id.is_some_and(|w| !w.is_empty()) {
        return None;
    }
    if session.project_id != event.previous
        && session.project_id != project::ID::global().as_str()
        && !event.adopted.iter().any(|id| id == session.project_id)
    {
        return None;
    }
    if session.project_id == event.project_id {
        return None;
    }
    let directory = normalize_path(session.directory);
    let root = normalize_path(event.directory);
    let root_bytes = root.as_bytes();
    let windows = root_bytes.len() >= 3
        && root_bytes[0] == b'/'
        && root_bytes[1].is_ascii_alphabetic()
        && root_bytes[2] == b':';
    let (key, parent) = if windows {
        (directory.to_ascii_lowercase(), root.to_ascii_lowercase())
    } else {
        (directory.clone(), root.clone())
    };
    if key != parent && !key.starts_with(&format!("{parent}/")) {
        return None;
    }
    let subpath = if key == parent {
        None
    } else {
        Some(directory[root.len() + 1..].to_owned())
    };
    Some(AdoptedProject {
        project_id: event.project_id.to_owned(),
        subpath,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn create_input_allows_server_destination_or_preserves_explicit_destination() {
        let input: CreateInput = serde_json::from_value(json!({ "projectID": "project" })).unwrap();
        assert_eq!(input.directory, None);
        assert_eq!(
            serde_json::to_value(&input).unwrap(),
            json!({ "projectID": "project" })
        );

        let explicit = json!({ "projectID": "project", "directory": "/custom/worktrees" });
        let parsed: CreateInput = serde_json::from_value(explicit.clone()).unwrap();
        assert_eq!(serde_json::to_value(&parsed).unwrap(), explicit);
    }

    #[test]
    fn worktree_mutations_require_a_project_and_inventory_tracks_strategy() {
        let value: CreateInput =
            serde_json::from_value(json!({ "projectID": "project", "name": "task" })).unwrap();
        assert_eq!(
            serde_json::to_value(&value).unwrap(),
            json!({ "projectID": "project", "name": "task" })
        );
        assert!(serde_json::from_value::<CreateInput>(json!({})).is_err());
        assert!(
            serde_json::from_value::<RemoveInput>(json!({
                "directory": "/repo/task",
                "force": false
            }))
            .is_err()
        );

        let dir: Directory =
            serde_json::from_value(json!({ "directory": "/repo/task", "strategy": "git" }))
                .unwrap();
        assert_eq!(
            serde_json::to_value(&dir).unwrap(),
            json!({ "directory": "/repo/task", "strategy": "git" })
        );
    }

    #[test]
    fn operation_error_omits_force_required_when_absent() {
        let err = OperationError {
            message: "Dirty worktree".into(),
            force_required: Some(true),
        };
        assert_eq!(err.force_required, Some(true));
        let plain = OperationError {
            message: "Failed".into(),
            force_required: None,
        };
        assert!(
            serde_json::to_value(&plain)
                .unwrap()
                .get("forceRequired")
                .is_none()
        );
    }

    #[test]
    fn integration_pins_commit_ids_and_bounds_the_ordered_source_set() {
        let sha_a = "a".repeat(40);
        let sha_b = "b".repeat(40);
        let input = json!({
            "projectID": "project",
            "target": "/repo",
            "targetHead": sha_a,
            "sources": [{ "directory": "/repo/agent", "head": sha_b }]
        });
        let decoded: PrepareIntegrationInput = serde_json::from_value(input.clone()).unwrap();
        assert_eq!(serde_json::to_value(&decoded).unwrap(), input);

        assert!(
            serde_json::from_value::<PrepareIntegrationInput>(json!({
                "projectID": "project",
                "target": "/repo",
                "targetHead": "main",
                "sources": [{ "directory": "/repo/agent", "head": sha_b }]
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<PrepareIntegrationInput>(json!({
                "projectID": "project",
                "target": "/repo",
                "targetHead": sha_a,
                "sources": [{ "directory": "/repo/agent", "head": "HEAD" }]
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<PrepareIntegrationInput>(json!({
                "projectID": "project",
                "target": "/repo",
                "targetHead": sha_a,
                "sources": []
            }))
            .is_err()
        );
        let too_many: Vec<_> = (0..33)
            .map(|_| json!({ "directory": "/repo/agent", "head": sha_b }))
            .collect();
        assert!(
            serde_json::from_value::<PrepareIntegrationInput>(json!({
                "projectID": "project",
                "target": "/repo",
                "targetHead": sha_a,
                "sources": too_many
            }))
            .is_err()
        );
        assert!(serde_json::from_value::<ApplyIntegrationInput>(input).is_err());

        let sha256 = "a".repeat(64);
        let with_sha256: PrepareIntegrationInput = serde_json::from_value(json!({
            "projectID": "project",
            "target": "/repo",
            "targetHead": sha256,
            "sources": [{ "directory": "/repo/agent", "head": sha_b }]
        }))
        .unwrap();
        assert_eq!(with_sha256.target_head.as_str().len(), 64);
    }

    #[test]
    fn conflict_candidates_omit_unavailable_commit_and_tree_fields() {
        let sha_a = "a".repeat(40);
        let sha_b = "b".repeat(40);
        let candidate: IntegrationCandidate = serde_json::from_value(json!({
            "projectID": "project",
            "target": "/repo",
            "targetHead": sha_a,
            "sources": [{ "directory": "/repo/agent", "head": sha_b }],
            "status": "conflicted",
            "steps": [{
                "directory": "/repo/agent",
                "head": sha_b,
                "status": "conflicted",
                "conflicts": ["shared.ts"]
            }],
            "diff": "",
            "truncated": false
        }))
        .unwrap();
        let encoded = serde_json::to_value(&candidate).unwrap();
        assert!(encoded.get("head").is_none());
        assert!(encoded.get("tree").is_none());
    }
}
