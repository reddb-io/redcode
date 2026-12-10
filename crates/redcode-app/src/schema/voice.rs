//! 1:1 port of `packages/schema/src/voice.ts`.

use crate::schema::connection;
use crate::schema::credential;
use crate::schema::integration_id::IntegrationID;
use anyhow::{Result, bail};
use serde::{Deserialize, Deserializer, Serialize, de};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedConnection {
    pub id: credential::ID,
    pub label: String,
    #[serde(rename = "integrationID")]
    pub integration_id: IntegrationID,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectInput {
    pub label: String,
    pub key: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VoiceProvider {
    Openai,
    Openrouter,
    Elevenlabs,
    Deepgram,
    OpenaiCompatible,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceMode {
    Batch,
    Realtime,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub provider: VoiceProvider,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<VoiceMode>,
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<connection::Ref>,
    #[serde(rename = "baseURL", skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelsInput {
    pub provider: VoiceProvider,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<connection::Ref>,
    #[serde(rename = "baseURL", skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Model {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RealtimeAccess {
    pub token: String,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

/// Five minutes of 16 kHz mono PCM, plus its WAV header, encoded as base64.
pub const MAX_AUDIO_BYTES: usize = 9_600_044;
pub const MAX_AUDIO_BASE64_LEN: usize = 12_800_060;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Audio(String);

impl Audio {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let s = value.into();
        if s.len() > MAX_AUDIO_BASE64_LEN {
            bail!(
                "Voice.Audio exceeds maximum base64 length ({} > {MAX_AUDIO_BASE64_LEN})",
                s.len()
            );
        }
        Ok(Self(s))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for Audio {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Self::parse(s).map_err(de::Error::custom)
    }
}
