//! 1:1 port of `packages/schema/src/file-diff.ts`.

use crate::schema::schema::NonNegativeInt;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileDiffStatus {
    Added,
    Deleted,
    Modified,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Info {
    pub file: String,
    pub patch: String,
    pub additions: NonNegativeInt,
    pub deletions: NonNegativeInt,
    pub status: FileDiffStatus,
}

/// V1 snapshot and persisted session diff shape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LegacyInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patch: Option<String>,
    pub additions: f64,
    pub deletions: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<FileDiffStatus>,
}
