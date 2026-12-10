//! 1:1 port of `packages/schema/src/session-revert.ts`.

use crate::schema::file_diff;
use crate::schema::schema::NonNegativeInt;
use crate::schema::session_message;
use crate::schema::snapshot;
use serde::{Deserialize, Deserializer, Serialize, de};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Revert {
    #[serde(rename = "messageID")]
    pub message_id: session_message::ID,
    /// Legacy V1 compatibility state.
    #[serde(rename = "partID", skip_serializing_if = "Option::is_none")]
    pub part_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<snapshot::ID>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<file_diff::Info>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FileDiffV1 {
    pub path: String,
    pub status: file_diff::FileDiffStatus,
    pub additions: f64,
    pub deletions: f64,
    pub patch: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RevertV1 {
    #[serde(rename = "messageID")]
    pub message_id: session_message::ID,
    #[serde(rename = "partID", skip_serializing_if = "Option::is_none")]
    pub part_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<FileDiffV1>>,
}

/// Storage decoder for revert state written before `FileDiff` became canonical.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct PersistedRevert(pub Revert);

impl<'de> Deserialize<'de> for PersistedRevert {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        if let Ok(current) = serde_json::from_value::<Revert>(value.clone()) {
            return Ok(Self(current));
        }
        let legacy: RevertV1 = serde_json::from_value(value).map_err(de::Error::custom)?;
        let files = match legacy.files {
            None => None,
            Some(list) => {
                let mut converted = Vec::with_capacity(list.len());
                for file in list {
                    let additions =
                        NonNegativeInt::new(file.additions as i64).map_err(de::Error::custom)?;
                    let deletions =
                        NonNegativeInt::new(file.deletions as i64).map_err(de::Error::custom)?;
                    converted.push(file_diff::Info {
                        file: file.path,
                        status: file.status,
                        additions,
                        deletions,
                        patch: file.patch,
                    });
                }
                Some(converted)
            }
        };
        Ok(Self(Revert {
            message_id: legacy.message_id,
            part_id: legacy.part_id,
            snapshot: legacy.snapshot.map(snapshot::ID),
            files,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn persisted_revert_upgrades_legacy_v1_files_to_canonical_file_diff() {
        let legacy = json!({
            "messageID": "msg_1",
            "snapshot": "snap_abc",
            "diff": "ignored",
            "files": [{
                "path": "src/lib.rs",
                "status": "modified",
                "additions": 3,
                "deletions": 1,
                "patch": "@@ -1 +1,3 @@"
            }]
        });
        let PersistedRevert(decoded) = serde_json::from_value(legacy).unwrap();
        assert_eq!(decoded.message_id.as_str(), "msg_1");
        assert_eq!(decoded.snapshot.as_ref().map(|s| s.0.as_str()), Some("snap_abc"));
        let files = decoded.files.unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].file, "src/lib.rs");
        assert_eq!(files[0].additions.value(), 3);
        assert_eq!(files[0].deletions.value(), 1);
    }
}
