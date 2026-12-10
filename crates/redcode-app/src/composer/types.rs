//! 1:1 port of `packages/app/src/composer/types.ts`.

use crate::composer::schema::{
    AgentPart, ComposerStore, ContextEntry, FileAttachmentPart, ImageAttachmentPart,
    PathAttachmentPart, Prompt, SkillPart,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub type ComposerFilePart = FileAttachmentPart;
pub type ComposerAgentPart = AgentPart;
pub type ComposerSkillPart = SkillPart;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ComposerAttachment {
    Image(ImageAttachmentPart),
    Path(PathAttachmentPart),
}

pub type ComposerPrompt = Prompt;
pub type ComposerComment = ContextEntry;
pub type ComposerPersistedState = ComposerStore;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ComposerHistoryEntry {
    pub prompt: ComposerPrompt,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Value>,
}

pub trait ComposerHistory {
    fn entries(&self, mode: &str) -> Vec<ComposerHistoryEntry>;
    fn add(&mut self, prompt: ComposerPrompt, mode: &str);
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposerOption {
    pub id: String,
    pub label: String,
    #[serde(rename = "providerID", skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ComposerSuggestionKind {
    Agent,
    Command,
    File,
    Reference,
    Resource,
    Skill,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ComposerSuggestionMention {
    File(Box<ComposerFilePart>),
    Agent(ComposerAgentPart),
    Skill(ComposerSkillPart),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ComposerSuggestion {
    pub id: String,
    pub kind: ComposerSuggestionKind,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trigger: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keybind: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recent: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mention: Option<ComposerSuggestionMention>,
}
