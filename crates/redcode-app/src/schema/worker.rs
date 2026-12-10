//! 1:1 port of `packages/schema/src/worker.ts`.

use crate::schema::attention;
use crate::schema::file_diff;
use crate::schema::form;
use crate::schema::permission;
use crate::schema::schema::PositiveInt;
use crate::schema::server_capabilities;
use crate::schema::session_message;
use crate::schema::worker_lease;
use anyhow::{Result, bail};
use regex::Regex;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::fmt;
use std::sync::LazyLock;

static WORKER_NAME_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9_-]+$").unwrap());
static ABS_DIR_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(/|[a-zA-Z]:[\\/])").unwrap());

const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct Name(String);

impl Name {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let s = value.into();
        if s.is_empty() || !WORKER_NAME_RE.is_match(&s) {
            bail!("Invalid Worker.Name: {s:?}");
        }
        Ok(Self(s))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for Name {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Self::parse(s).map_err(de::Error::custom)
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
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

fn deserialize_optional_non_empty<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<String>, D::Error> {
    let val = Option::<String>::deserialize(deserializer)?;
    if let Some(ref s) = val
        && s.is_empty()
    {
        return Err(de::Error::custom("expected non-empty string"));
    }
    Ok(val)
}

fn deserialize_directories<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<String>, D::Error> {
    let dirs = Vec::<String>::deserialize(deserializer)?;
    if dirs.is_empty() || dirs.iter().any(|d| !ABS_DIR_RE.is_match(d)) {
        return Err(de::Error::custom(
            "directories must be non-empty list of absolute paths",
        ));
    }
    Ok(dirs)
}

fn deserialize_tags<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<String>, D::Error> {
    let tags = Vec::<String>::deserialize(deserializer)?;
    if tags.iter().any(String::is_empty) {
        return Err(de::Error::custom("tags must be non-empty strings"));
    }
    Ok(tags)
}

fn deserialize_optional_tags<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<Vec<String>>, D::Error> {
    let tags = Option::<Vec<String>>::deserialize(deserializer)?;
    if let Some(ref list) = tags
        && list.iter().any(String::is_empty)
    {
        return Err(de::Error::custom("tags must be non-empty strings"));
    }
    Ok(tags)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct RemoteKind;

impl Serialize for RemoteKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str("remote")
    }
}

impl<'de> Deserialize<'de> for RemoteKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        if s == "remote" {
            Ok(Self)
        } else {
            Err(de::Error::custom(format!("expected 'remote', got {s:?}")))
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct LocalKind;

impl Serialize for LocalKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str("local")
    }
}

impl<'de> Deserialize<'de> for LocalKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        if s == "local" {
            Ok(Self)
        } else {
            Err(de::Error::custom(format!("expected 'local', got {s:?}")))
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TunnelKind;

impl Serialize for TunnelKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str("tunnel")
    }
}

impl<'de> Deserialize<'de> for TunnelKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        if s == "tunnel" {
            Ok(Self)
        } else {
            Err(de::Error::custom(format!("expected 'tunnel', got {s:?}")))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteRegistration {
    // Field order preserves the fingerprint of existing durable batch journals.
    pub id: Name,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub url: String,
    pub password_env: Name,
    #[serde(deserialize_with = "deserialize_directories")]
    pub directories: Vec<String>,
    #[serde(deserialize_with = "deserialize_tags")]
    pub tags: Vec<String>,
    #[serde(
        rename = "resourceID",
        default,
        deserialize_with = "deserialize_optional_non_empty",
        skip_serializing_if = "Option::is_none"
    )]
    pub resource_id: Option<String>,
    #[serde(rename = "environmentID", skip_serializing_if = "Option::is_none")]
    pub environment_id: Option<Name>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub environment_proxy: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<RemoteKind>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalRegistration {
    pub id: Name,
    #[serde(deserialize_with = "deserialize_directories")]
    pub directories: Vec<String>,
    #[serde(deserialize_with = "deserialize_tags")]
    pub tags: Vec<String>,
    #[serde(
        rename = "resourceID",
        default,
        deserialize_with = "deserialize_optional_non_empty",
        skip_serializing_if = "Option::is_none"
    )]
    pub resource_id: Option<String>,
    pub kind: LocalKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TunnelRegistration {
    pub id: Name,
    #[serde(deserialize_with = "deserialize_directories")]
    pub directories: Vec<String>,
    #[serde(deserialize_with = "deserialize_tags")]
    pub tags: Vec<String>,
    #[serde(
        rename = "resourceID",
        default,
        deserialize_with = "deserialize_optional_non_empty",
        skip_serializing_if = "Option::is_none"
    )]
    pub resource_id: Option<String>,
    pub token_env: Name,
    pub kind: TunnelKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Registration {
    Local(LocalRegistration),
    Tunnel(TunnelRegistration),
    Remote(RemoteRegistration),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    pub workers: Vec<Registration>,
}

fn deserialize_memory_bytes<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<i64, D::Error> {
    let v = i64::deserialize(deserializer)?;
    if (1..=MAX_SAFE_INTEGER).contains(&v) {
        Ok(v)
    } else {
        Err(de::Error::custom(format!("memoryBytes out of range: {v}")))
    }
}

fn deserialize_optional_utilization<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<f64>, D::Error> {
    let val = Option::<f64>::deserialize(deserializer)?;
    if let Some(v) = val
        && (!v.is_finite() || v <= 0.0 || v > 1.0)
    {
        return Err(de::Error::custom(format!(
            "maxCpuUtilization must be in (0, 1], got {v}"
        )));
    }
    Ok(val)
}

/// Admission budgets owned by one coordinator; they do not enforce OS quotas.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resources {
    pub cpu: PositiveInt,
    #[serde(deserialize_with = "deserialize_memory_bytes")]
    pub memory_bytes: i64,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_utilization",
        skip_serializing_if = "Option::is_none"
    )]
    pub max_cpu_utilization: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskModel {
    #[serde(rename = "providerID", deserialize_with = "deserialize_non_empty")]
    pub provider_id: String,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub id: Name,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub prompt: String,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_tags",
        skip_serializing_if = "Option::is_none"
    )]
    pub tags: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worker: Option<Name>,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_non_empty",
        skip_serializing_if = "Option::is_none"
    )]
    pub agent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<TaskModel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resources: Option<Resources>,
}

fn deserialize_manifest_tasks<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<Task>, D::Error> {
    let tasks = Vec::<Task>::deserialize(deserializer)?;
    if tasks.is_empty() {
        Err(de::Error::custom("manifest must have at least 1 task"))
    } else {
        Ok(tasks)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    #[serde(deserialize_with = "deserialize_manifest_tasks")]
    pub tasks: Vec<Task>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Queued,
    Dispatching,
    Running,
    Waiting,
    Unknown,
    Succeeded,
    Failed,
    Interrupted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QueueReason {
    Offline,
    CheckoutBusy,
    LeaseUnsupported,
    LeaseBusy,
    ResourcesUnavailable,
    ResourcesStale,
    CpuUnavailable,
    CpuCapacity,
    CpuLoadUnavailable,
    CpuLoad,
    MemoryUnavailable,
    MemoryCapacity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RecoveryReason {
    Unreachable,
    AdmissionMissing,
    ExecutionIdle,
    ExecutionSuspended,
    PlacementChanged,
    LeaseLost,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: Name,
    pub state: State,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worker: Option<Name>,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_non_empty",
        skip_serializing_if = "Option::is_none"
    )]
    pub url: Option<String>,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_non_empty",
        skip_serializing_if = "Option::is_none"
    )]
    pub directory: Option<String>,
    #[serde(
        rename = "sessionID",
        default,
        deserialize_with = "deserialize_optional_non_empty",
        skip_serializing_if = "Option::is_none"
    )]
    pub session_id: Option<String>,
    #[serde(
        rename = "messageID",
        default,
        deserialize_with = "deserialize_optional_non_empty",
        skip_serializing_if = "Option::is_none"
    )]
    pub message_id: Option<String>,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_non_empty",
        skip_serializing_if = "Option::is_none"
    )]
    pub lease_owner: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lease: Option<worker_lease::Info>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lease_renew_at: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lease_released: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub queue_reason: Option<QueueReason>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recovery_reason: Option<RecoveryReason>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub fingerprint: String,
    pub tasks: Vec<Entry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Register {
    pub id: Name,
    #[serde(deserialize_with = "deserialize_directories")]
    pub directories: Vec<String>,
    #[serde(deserialize_with = "deserialize_tags")]
    pub tags: Vec<String>,
    #[serde(
        rename = "resourceID",
        default,
        deserialize_with = "deserialize_optional_non_empty",
        skip_serializing_if = "Option::is_none"
    )]
    pub resource_id: Option<String>,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub url: String,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub password: String,
    #[serde(rename = "environmentID", skip_serializing_if = "Option::is_none")]
    pub environment_id: Option<Name>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub environment_proxy: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvitationRequest {
    pub id: Name,
    #[serde(deserialize_with = "deserialize_tags")]
    pub tags: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Invitation {
    pub id: Name,
    #[serde(deserialize_with = "deserialize_tags")]
    pub tags: Vec<String>,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub code: String,
    pub expires_at: f64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Enrollment {
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub code: String,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub url: String,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub password: String,
    #[serde(deserialize_with = "deserialize_directories")]
    pub directories: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionState {
    Unchecked,
    Online,
    Offline,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub worker: Registration,
    pub connection: ConnectionState,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_non_empty",
        skip_serializing_if = "Option::is_none"
    )]
    pub platform: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<server_capabilities::Info>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Batch {
    pub id: Name,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub created_at: String,
    pub manifest: Manifest,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<Report>,
    pub observing: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(
        rename = "accountID",
        default,
        deserialize_with = "deserialize_optional_non_empty",
        skip_serializing_if = "Option::is_none"
    )]
    pub account_id: Option<String>,
    #[serde(
        rename = "workspaceID",
        default,
        deserialize_with = "deserialize_optional_non_empty",
        skip_serializing_if = "Option::is_none"
    )]
    pub workspace_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalExecutionStatus {
    pub available: bool,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_non_empty",
        skip_serializing_if = "Option::is_none"
    )]
    pub reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_execution: Option<LocalExecutionStatus>,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_non_empty",
        skip_serializing_if = "Option::is_none"
    )]
    pub reason: Option<String>,
    pub workers: Vec<Status>,
    pub batches: Vec<Batch>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Artifact {
    pub task: Entry,
    pub files: Vec<file_diff::Info>,
    pub patch: String,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub patch_sha256: String,
    #[serde(deserialize_with = "deserialize_non_empty")]
    pub collected_at: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pending {
    pub task: Entry,
    pub attention: attention::Entry,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Inbox {
    pub data: Vec<Pending>,
    pub unavailable: Vec<Name>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Answer {
    Permission {
        task: Name,
        #[serde(rename = "requestID")]
        request_id: permission::ID,
        decision: permission::Reply,
    },
    Question {
        task: Name,
        #[serde(rename = "formID")]
        form_id: form::ID,
        answer: form::Answer,
    },
    Cancel {
        task: Name,
        #[serde(rename = "formID")]
        form_id: form::ID,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptDelivery {
    Steer,
    Queue,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Control {
    Cancel {
        task: Name,
    },
    Interrupt {
        task: Name,
    },
    Prompt {
        task: Name,
        id: session_message::ID,
        #[serde(deserialize_with = "deserialize_non_empty")]
        text: String,
        delivery: PromptDelivery,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn registration_union_and_resources_validate_wire_variants() {
        let local: Registration = serde_json::from_value(json!({
            "id": "pi-1",
            "directories": ["/srv/repo"],
            "tags": ["arm64"],
            "kind": "local"
        }))
        .unwrap();
        assert!(matches!(local, Registration::Local(_)));

        let remote: Registration = serde_json::from_value(json!({
            "id": "pi-2",
            "url": "http://pi-2:4096",
            "passwordEnv": "REDCODE_WORKER_PW",
            "directories": ["C:\\work\\redcode"],
            "tags": ["gpu"]
        }))
        .unwrap();
        assert!(matches!(remote, Registration::Remote(_)));

        assert!(
            serde_json::from_value::<Resources>(json!({
                "cpu": 4,
                "memoryBytes": 1024,
                "maxCpuUtilization": 1.5
            }))
            .is_err()
        );
    }
}
