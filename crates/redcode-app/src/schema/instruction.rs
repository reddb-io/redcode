//! 1:1 port of `packages/schema/src/instruction.ts`.

use anyhow::{Result, bail};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::LazyLock;

static KEY_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z0-9][a-z0-9._-]*/[a-z0-9][a-z0-9._/-]*$").unwrap());
static HASH_PATTERN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-f0-9]{64}$").unwrap());

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Key(String);

impl Key {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let s = value.into();
        if !KEY_PATTERN.is_match(&s) {
            bail!("Invalid Instruction.Key: {s:?}");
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

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Hash(String);

impl Hash {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let s = value.into();
        if !HASH_PATTERN.is_match(&s) {
            bail!("Invalid Instruction.Hash: {s:?}");
        }
        Ok(Self(s))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Hash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

pub type Values = BTreeMap<String, Hash>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Removed {
    #[serde(rename = "removed")]
    Removed,
}

pub const REMOVED: Removed = Removed::Removed;

pub fn removed() -> Removed {
    Removed::Removed
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DeltaValue {
    Removed(Removed),
    Hash(Hash),
}

pub type Delta = BTreeMap<String, DeltaValue>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_instruction_keys_hashes_and_removed_delta() {
        assert!(Key::parse("api/rules").is_ok());
        assert!(Key::parse("no-slash").is_err());
        assert!(Hash::parse("a".repeat(64)).is_ok());
        assert!(Hash::parse("short").is_err());
        assert_eq!(serde_json::to_string(&removed()).unwrap(), r#""removed""#);
    }
}
