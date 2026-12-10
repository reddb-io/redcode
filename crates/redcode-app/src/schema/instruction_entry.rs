//! 1:1 port of `packages/schema/src/instruction-entry.ts`.

use anyhow::{Result, bail};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;
use std::sync::LazyLock;

static ENTRY_KEY_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z0-9][a-z0-9._-]*$").unwrap());

/// Slash-free client-facing key for one API-managed instruction entry.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Key(String);

impl Key {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let s = value.into();
        if !ENTRY_KEY_PATTERN.is_match(&s) {
            bail!("Invalid InstructionEntry.Key: {s:?}");
        }
        Ok(Self(s))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Info {
    pub key: Key,
    pub value: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SnapshotEntry {
    pub key: Key,
    pub value: Value,
    pub removed: bool,
}

pub type Snapshot = Vec<SnapshotEntry>;

pub const MAX_VALUE_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValueTooLargeError {
    pub actual_bytes: i64,
    pub max_bytes: i64,
    pub message: String,
}

impl ValueTooLargeError {
    pub const TAG: &'static str = "InstructionEntryValueTooLargeError";
    pub const HTTP_STATUS: u16 = 413;
}

impl fmt::Display for ValueTooLargeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ValueTooLargeError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_slash_free_entry_key_and_size_limit() {
        assert!(Key::parse("my-policy_v1.2").is_ok());
        assert!(Key::parse("api/policy").is_err());
        assert_eq!(MAX_VALUE_BYTES, 262_144);
        assert_eq!(ValueTooLargeError::HTTP_STATUS, 413);
    }
}
