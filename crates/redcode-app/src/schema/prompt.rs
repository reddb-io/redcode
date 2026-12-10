//! 1:1 port of `packages/schema/src/prompt.ts`.

use crate::schema::skill;
use anyhow::{Result, bail};
use regex::Regex;
use serde::{Deserialize, Deserializer, Serialize, de};
use std::fmt;
use std::sync::LazyLock;

pub const BASE64_PATTERN: &str =
    r"^(?:[A-Za-z0-9+/]{4})*(?:[A-Za-z0-9+/]{2}==|[A-Za-z0-9+/]{3}=)?$";

static MEDIA_REF_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^media:[0-9a-f]{64}$").unwrap());

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PromptMention {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FileSource {
    Inline,
    Uri { uri: String },
}

/// Validates standard RFC 4648 base64 in strict linear time (matching `Prompt.Base64`).
pub fn is_valid_base64(value: &str) -> bool {
    let bytes = value.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return false;
    }
    let mut pad_start: Option<usize> = None;
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'=' {
            if pad_start.is_none() {
                pad_start = Some(i);
            }
        } else if pad_start.is_some()
            || !(b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
        {
            return false;
        }
    }
    match pad_start {
        None => true,
        Some(start) => {
            let pad_len = bytes.len() - start;
            pad_len <= 2 && start >= 2
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct Base64(String);

impl Base64 {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let s = value.into();
        if !is_valid_base64(&s) {
            bail!("Invalid Prompt.Base64");
        }
        Ok(Self(s))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for Base64 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Self::parse(s).map_err(de::Error::custom)
    }
}

impl fmt::Display for Base64 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FileAttachment {
    pub data: Base64,
    pub mime: String,
    pub source: FileSource,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mention: Option<PromptMention>,
}

impl FileAttachment {
    pub fn create(input: Self) -> Self {
        input
    }
}

/// A content-addressed attachment stored by the server.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct MediaRef(String);

impl MediaRef {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let s = value.into();
        if !MEDIA_REF_PATTERN.is_match(&s) {
            bail!("Invalid Prompt.MediaRef: {s:?}");
        }
        Ok(Self(s))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for MediaRef {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Self::parse(s).map_err(de::Error::custom)
    }
}

impl fmt::Display for MediaRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MediaFileAttachment {
    pub uri: MediaRef,
    pub mime: String,
    pub source: FileSource,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mention: Option<PromptMention>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bytes: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Attachment {
    File(FileAttachment),
    MediaFile(MediaFileAttachment),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentAttachment {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mention: Option<PromptMention>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkillAttachment {
    pub id: skill::ID,
    pub name: skill::Name,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mention: Option<PromptMention>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Prompt {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<FileAttachment>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agents: Option<Vec<AgentAttachment>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skills: Option<Vec<SkillAttachment>>,
}

impl Prompt {
    pub fn from_user_message(input: Self) -> Self {
        input
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::base64::bytes_to_base64;

    #[test]
    fn base64_keeps_its_wire_pattern_and_accepts_every_padding_form() {
        for input in ["", "AAAA", "AA==", "AAA=", "+/8=", "YWJjZA=="] {
            let parsed: Base64 = serde_json::from_value(serde_json::json!(input)).unwrap();
            assert_eq!(parsed.as_str(), input);
        }
        assert_eq!(
            BASE64_PATTERN,
            "^(?:[A-Za-z0-9+/]{4})*(?:[A-Za-z0-9+/]{2}==|[A-Za-z0-9+/]{3}=)?$"
        );
    }

    #[test]
    fn base64_rejects_truncated_misplaced_padding_and_whitespace_inputs() {
        for input in [
            "A",
            "AA",
            "AAA",
            "A===",
            "AAA==",
            "AA=A",
            "=AAA",
            "AAAA=",
            "AA-_",
            "AAAA\n",
            "AAA\n",
            "AA=\r",
            "AAA\u{2028}",
            "AAA\u{2029}",
            "AA==\r\n",
            "AA AA",
        ] {
            assert!(!is_valid_base64(input), "expected invalid base64: {input:?}");
        }
    }

    #[test]
    fn base64_validates_a_multi_megabyte_attachment_and_rejects_invalid_tails() {
        let raw = vec![255u8; 5 * 1024 * 1024];
        let encoded = bytes_to_base64(&raw);
        assert!(is_valid_base64(&encoded));
        let bad_tail = format!("{}!", &encoded[..encoded.len() - 1]);
        assert!(!is_valid_base64(&bad_tail));
        assert!(!is_valid_base64(&encoded[..encoded.len() - 1]));
    }
}
