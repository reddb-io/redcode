//! 1:1 port of `packages/app/src/composer/schema.ts`.

use crate::runtime::persistence::schema::{
    array, de_optional_lossy, de_optional_nullable_lossy, optional,
};
use crate::schema::connection;
use crate::schema::session_message;
use crate::schema::skill;
use crate::util::encode::checksum;
use crate::workspaces::files::types::{FileSelection, SelectedLineRange};
use serde::{Deserialize, Deserializer, Serialize, de};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceText {
    pub value: String,
    pub start: f64,
    pub end: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub line: f64,
    pub character: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SymbolRange {
    pub start: Position,
    pub end: Position,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FilePartSource {
    File {
        text: SourceText,
        path: String,
    },
    Symbol {
        text: SourceText,
        path: String,
        range: SymbolRange,
        name: String,
        kind: f64,
    },
    Resource {
        text: SourceText,
        #[serde(rename = "clientName")]
        client_name: String,
        uri: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextPart {
    pub content: String,
    pub start: f64,
    pub end: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FileAttachmentPart {
    pub content: String,
    pub start: f64,
    pub end: f64,
    pub path: String,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub selection: Option<FileSelection>,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub mime: Option<String>,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub filename: Option<String>,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub description: Option<String>,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub url: Option<String>,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub source: Option<FilePartSource>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentPart {
    pub content: String,
    pub start: f64,
    pub end: f64,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkillPart {
    pub content: String,
    pub start: f64,
    pub end: f64,
    pub id: skill::ID,
    pub name: skill::Name,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageBlob {
    pub id: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageAttachmentPart {
    pub id: String,
    pub filename: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_path: Option<String>,
    pub mime: String,
    pub blob: ImageBlob,
}

#[derive(Deserialize)]
struct RawImageBlob {
    #[serde(default, deserialize_with = "de_optional_lossy")]
    id: Option<String>,
    #[serde(default, deserialize_with = "de_optional_lossy")]
    url: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawImageAttachmentPart {
    id: String,
    filename: String,
    #[serde(default, deserialize_with = "de_optional_lossy")]
    source_path: Option<String>,
    mime: String,
    #[serde(default, deserialize_with = "de_optional_lossy")]
    blob: Option<RawImageBlob>,
    #[serde(default, deserialize_with = "de_optional_lossy")]
    data_url: Option<String>,
}

impl<'de> Deserialize<'de> for ImageAttachmentPart {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = RawImageAttachmentPart::deserialize(deserializer)?;
        let blob_id = raw
            .blob
            .as_ref()
            .and_then(|b| b.id.clone())
            .or(raw.data_url)
            .unwrap_or_default();
        if blob_id.is_empty() {
            return Err(de::Error::custom("image blob id must be non-empty"));
        }
        let raw_url = raw.blob.and_then(|b| b.url);
        let url = match raw_url {
            Some(u) if u.starts_with("blob:") || u.starts_with("data:") => u,
            _ if blob_id.starts_with("data:") => blob_id.clone(),
            _ => String::new(),
        };
        Ok(Self {
            id: raw.id,
            filename: raw.filename,
            source_path: raw.source_path,
            mime: raw.mime,
            blob: ImageBlob { id: blob_id, url },
        })
    }
}

/// A file the model receives as a path on the server: its bytes never enter the draft store.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathAttachmentPart {
    pub id: String,
    pub filename: String,
    pub mime: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentPart {
    Text(TextPart),
    File(Box<FileAttachmentPart>),
    Agent(AgentPart),
    Skill(SkillPart),
    Image(ImageAttachmentPart),
    Path(PathAttachmentPart),
}

pub type Prompt = Vec<ContentPart>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptModel {
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(rename = "modelID")]
    pub model_id: String,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub connection: Option<connection::Ref>,
    #[serde(
        default,
        deserialize_with = "de_optional_nullable_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub variant: Option<Option<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommentOrigin {
    Review,
    File,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileContextItem {
    pub path: String,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub selection: Option<FileSelection>,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub comment: Option<String>,
    #[serde(
        rename = "commentID",
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub comment_id: Option<String>,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub comment_origin: Option<CommentOrigin>,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub preview: Option<String>,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub name: Option<String>,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveNote {
    pub subject: String,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub href: Option<String>,
}

/// An extension's comment on something other than workspace lines, as sent in message metadata.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteComment {
    pub origin: String,
    pub label: String,
    pub icon: String,
    pub subject: String,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub href: Option<String>,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub live: Option<LiveNote>,
    pub comment: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteContextItem {
    pub origin: String,
    pub label: String,
    pub icon: String,
    pub subject: String,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub href: Option<String>,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub live: Option<LiveNote>,
    pub comment: String,
    #[serde(rename = "commentID")]
    pub comment_id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContextItem {
    File(FileContextItem),
    Note(NoteContextItem),
}

/// A note's live part names state inside the app process that attached it; anything that may outlive it drops it.
pub fn durable_note(note: &NoteComment) -> NoteComment {
    NoteComment {
        live: None,
        ..note.clone()
    }
}

pub fn durable_note_context(note: &NoteContextItem) -> NoteContextItem {
    NoteContextItem {
        live: None,
        ..note.clone()
    }
}

#[derive(Deserialize)]
struct LegacyBrowserElement {
    #[serde(default, rename = "ref", deserialize_with = "de_optional_lossy")]
    _ref: Option<String>,
    selector: String,
    label: String,
    #[serde(default, deserialize_with = "de_optional_lossy")]
    role: Option<String>,
    #[serde(default, deserialize_with = "de_optional_lossy")]
    name: Option<String>,
    #[serde(default, deserialize_with = "de_optional_lossy")]
    text: Option<String>,
}

#[derive(Deserialize)]
struct LegacyBrowserCommentRaw {
    #[serde(rename = "type")]
    kind: String,
    #[serde(rename = "tabID")]
    tab_id: String,
    url: String,
    #[serde(default, deserialize_with = "de_optional_lossy")]
    _title: Option<String>,
    element: LegacyBrowserElement,
    comment: String,
}

/// Decodes a legacy `{ type: "browser", ... }` comment into a canonical `NoteComment`.
pub struct LegacyBrowserNote;

impl LegacyBrowserNote {
    pub fn decode(value: &Value) -> Option<NoteComment> {
        let raw: LegacyBrowserCommentRaw = serde_json::from_value(value.clone()).ok()?;
        if raw.kind != "browser" {
            return None;
        }
        Some(legacy_browser_to_note(&raw))
    }
}

fn legacy_browser_to_note(item: &LegacyBrowserCommentRaw) -> NoteComment {
    let element = &item.element;
    let mut details = Vec::new();
    if let Some(ref role) = element.role
        && !role.is_empty()
    {
        details.push(format!("role {role}"));
    }
    if let Some(ref name) = element.name
        && !name.is_empty()
    {
        details.push(format!(
            "accessible name {}",
            serde_json::to_string(name).unwrap_or_default()
        ));
    }
    if let Some(ref text) = element.text
        && !text.is_empty()
        && element.name.as_deref() != Some(text.as_str())
    {
        let clipped: String = text.chars().take(80).collect();
        details.push(format!(
            "text {}",
            serde_json::to_string(&clipped).unwrap_or_default()
        ));
    }
    if !element.selector.is_empty() {
        let shadow = if element.selector.contains(" >>> ") {
            " (\">>>\" enters a shadow root)"
        } else {
            ""
        };
        details.push(format!(
            "selector {}{shadow}",
            serde_json::to_string(&element.selector).unwrap_or_default()
        ));
    }

    let suffix = if details.is_empty() {
        String::new()
    } else {
        format!(" ({})", details.join("; "))
    };
    let label_json = serde_json::to_string(&element.label).unwrap_or_default();

    NoteComment {
        origin: "browser".to_string(),
        label: element.label.clone(),
        icon: "select-element".to_string(),
        subject: format!(
            "the {label_json} element in browser tab {} at {}{suffix}",
            item.tab_id, item.url
        ),
        href: Some(item.tab_id.clone()),
        live: None,
        comment: item.comment.clone(),
    }
}

fn format_js_number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

pub fn context_item_key(item: &ContextItem) -> String {
    match item {
        ContextItem::Note(note) => format!("note:{}:c={}", note.origin, note.comment_id),
        ContextItem::File(file) => {
            let start = file
                .selection
                .map(|s| format_js_number(s.start_line))
                .unwrap_or_else(|| "undefined".to_string());
            let end = file
                .selection
                .map(|s| format_js_number(s.end_line))
                .unwrap_or_else(|| "undefined".to_string());
            let key = format!("file:{}:{start}:{end}", file.path);
            if let Some(ref id) = file.comment_id
                && !id.is_empty()
            {
                return format!("{key}:c={id}");
            }
            let trimmed = file.comment.as_deref().map(str::trim).unwrap_or("");
            if trimmed.is_empty() {
                return key;
            }
            let digest = checksum(trimmed).unwrap_or_else(|| trimmed.to_string());
            let short: String = digest.chars().take(8).collect();
            format!("{key}:c={short}")
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContextEntry {
    File {
        #[serde(flatten)]
        item: FileContextItem,
        key: String,
    },
    Note {
        #[serde(flatten)]
        item: NoteContextItem,
        key: String,
    },
}

impl<'de> Deserialize<'de> for ContextEntry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let kind = value
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| de::Error::custom("context entry requires string type"))?;

        match kind {
            "file" => {
                let item: FileContextItem =
                    serde_json::from_value(value).map_err(de::Error::custom)?;
                let key = context_item_key(&ContextItem::File(item.clone()));
                Ok(Self::File { item, key })
            }
            "note" => {
                let item: NoteContextItem =
                    serde_json::from_value(value).map_err(de::Error::custom)?;
                let durable = durable_note_context(&item);
                let key = context_item_key(&ContextItem::Note(durable.clone()));
                Ok(Self::Note { item: durable, key })
            }
            "browser" => {
                let comment_id = value
                    .get("commentID")
                    .and_then(Value::as_str)
                    .ok_or_else(|| de::Error::custom("legacy browser entry missing commentID"))?
                    .to_string();
                let note = LegacyBrowserNote::decode(&value)
                    .ok_or_else(|| de::Error::custom("invalid legacy browser context entry"))?;
                let item = NoteContextItem {
                    origin: note.origin,
                    label: note.label,
                    icon: note.icon,
                    subject: note.subject,
                    href: note.href,
                    live: None,
                    comment: note.comment,
                    comment_id,
                };
                let key = context_item_key(&ContextItem::Note(item.clone()));
                Ok(Self::Note { item, key })
            }
            other => Err(de::Error::custom(format!("unknown context entry type: {other}"))),
        }
    }
}

pub fn default_prompt() -> Prompt {
    vec![ContentPart::Text(TextPart {
        content: String::new(),
        start: 0.0,
        end: 0.0,
    })]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComposerMode {
    Normal,
    Shell,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetryState {
    pub id: session_message::ID,
    pub agent: String,
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(rename = "modelID")]
    pub model_id: String,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub variant: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ComposerContext {
    pub items: Vec<ContextEntry>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ComposerStore {
    pub prompt: Prompt,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<PromptModel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<ComposerMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry: Option<RetryState>,
    pub context: ComposerContext,
}

impl Default for ComposerStore {
    fn default() -> Self {
        Self {
            prompt: default_prompt(),
            cursor: None,
            model: None,
            mode: None,
            retry: None,
            context: ComposerContext::default(),
        }
    }
}

impl ComposerStore {
    /// Decodes a persisted composer store with full per-field fault tolerance, matching
    /// `Persistence.withInitial(ComposerStore, { prompt: DEFAULT_PROMPT, context: { items: [] } })`.
    pub fn decode_persisted(raw: &Value) -> Self {
        let Some(obj) = raw.as_object() else {
            return Self::default();
        };

        let decoded_parts = array(obj.get("prompt"), |v| {
            serde_json::from_value::<ContentPart>(v.clone()).ok()
        });
        let prompt = if decoded_parts.is_empty() {
            default_prompt()
        } else {
            decoded_parts
        };

        let cursor = optional(obj.get("cursor"), |v| {
            v.as_f64().filter(|n| n.is_finite()).map(|n| n.max(0.0))
        });

        let model = optional(obj.get("model"), |v| {
            serde_json::from_value::<PromptModel>(v.clone()).ok()
        });

        let mode = optional(obj.get("mode"), |v| {
            serde_json::from_value::<ComposerMode>(v.clone()).ok()
        });

        let retry = optional(obj.get("retry"), |v| {
            serde_json::from_value::<RetryState>(v.clone()).ok()
        });

        let items = obj
            .get("context")
            .and_then(Value::as_object)
            .map(|ctx| {
                array(ctx.get("items"), |v| {
                    serde_json::from_value::<ContextEntry>(v.clone()).ok()
                })
            })
            .unwrap_or_default();

        Self {
            prompt,
            cursor,
            model,
            mode,
            retry,
            context: ComposerContext { items },
        }
    }
}

impl<'de> Deserialize<'de> for ComposerStore {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        Ok(Self::decode_persisted(&value))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LineComment {
    pub id: String,
    pub file: String,
    pub selection: SelectedLineRange,
    pub comment: String,
    pub time: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct CommentStore {
    pub comments: BTreeMap<String, Vec<LineComment>>,
}

impl CommentStore {
    pub fn decode_persisted(raw: &Value) -> Self {
        let Some(map) = raw.as_object().and_then(|o| o.get("comments")).and_then(Value::as_object)
        else {
            return Self::default();
        };
        let mut comments = BTreeMap::new();
        for (file, entries) in map {
            let decoded = array(Some(entries), |v| {
                serde_json::from_value::<LineComment>(v.clone()).ok()
            });
            comments.insert(file.clone(), decoded);
        }
        Self { comments }
    }
}

impl<'de> Deserialize<'de> for CommentStore {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        Ok(Self::decode_persisted(&value))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PromptHistoryComment {
    pub id: String,
    pub path: String,
    pub selection: SelectedLineRange,
    pub comment: String,
    pub time: f64,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub origin: Option<CommentOrigin>,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub preview: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PromptHistoryEntry {
    pub prompt: Prompt,
    pub comments: Vec<PromptHistoryComment>,
}

impl<'de> Deserialize<'de> for PromptHistoryEntry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        match value {
            Value::Array(items) => {
                let prompt = items
                    .into_iter()
                    .filter_map(|v| serde_json::from_value::<ContentPart>(v).ok())
                    .collect();
                Ok(Self {
                    prompt,
                    comments: Vec::new(),
                })
            }
            Value::Object(map) => {
                let Some(Value::Array(raw_prompt)) = map.get("prompt") else {
                    return Err(de::Error::custom("history entry requires prompt array"));
                };
                let prompt = raw_prompt
                    .iter()
                    .filter_map(|v| serde_json::from_value::<ContentPart>(v.clone()).ok())
                    .collect();
                let comments = array(map.get("comments"), |v| {
                    serde_json::from_value::<PromptHistoryComment>(v.clone()).ok()
                });
                Ok(Self { prompt, comments })
            }
            _ => Err(de::Error::custom("history entry must be object or array")),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct PromptHistoryState {
    pub entries: Vec<PromptHistoryEntry>,
}

impl PromptHistoryState {
    pub fn decode_persisted(raw: &Value) -> Self {
        let entries = raw
            .as_object()
            .map(|o| {
                array(o.get("entries"), |v| {
                    serde_json::from_value::<PromptHistoryEntry>(v.clone()).ok()
                })
            })
            .unwrap_or_default();
        Self { entries }
    }
}

impl<'de> Deserialize<'de> for PromptHistoryState {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        Ok(Self::decode_persisted(&value))
    }
}

/// Helper to build a JSON object from key-value pairs cleanly.
pub fn json_map(pairs: impl IntoIterator<Item = (String, Value)>) -> Map<String, Value> {
    pairs.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspaces::files::types::LineSide;
    use serde_json::json;

    fn sample_text() -> Value {
        json!({ "type": "text", "content": "hello", "start": 0, "end": 5 })
    }

    fn sample_image_base() -> Map<String, Value> {
        json!({
            "type": "image",
            "id": "image",
            "filename": "image.png",
            "mime": "image/png"
        })
        .as_object()
        .unwrap()
        .clone()
    }

    fn sample_comment() -> Value {
        json!({
            "id": "comment",
            "path": "src/app.ts",
            "selection": { "start": 1, "end": 2 },
            "comment": "note",
            "time": 1
        })
    }

    #[test]
    fn defaults_missing_or_invalid_fields_independently_and_normalizes_cursor() {
        assert_eq!(ComposerStore::decode_persisted(&json!({})), ComposerStore::default());

        let selection = json!({ "startLine": 1, "startChar": 0, "endLine": 2, "endChar": 3 });
        let value = ComposerStore::decode_persisted(&json!({
            "prompt": [null, { "type": "unknown" }],
            "cursor": -1,
            "mode": "unknown",
            "model": { "providerID": 42, "modelID": "model" },
            "retry": { "id": "bad", "agent": "build", "providerID": "provider", "modelID": "model" },
            "context": {
                "items": [
                    { "type": "file", "path": "src/app.ts", "commentID": "note", "key": "stale" },
                    null,
                    { "type": "file", "path": "src/app.ts", "selection": selection, "comment": "Check this", "key": "untrusted" },
                    { "type": "file", "path": 42 }
                ]
            }
        }));

        assert_eq!(value.prompt, default_prompt());
        assert_eq!(value.cursor, Some(0.0));
        assert_eq!(value.mode, None);
        assert_eq!(value.model, None);
        assert_eq!(value.retry, None);
        assert_eq!(value.context.items.len(), 2);
        match &value.context.items[0] {
            ContextEntry::File { item, key } => {
                assert_eq!(item.path, "src/app.ts");
                assert_eq!(item.comment_id.as_deref(), Some("note"));
                assert_eq!(key, "file:src/app.ts:undefined:undefined:c=note");
            }
            _ => panic!("expected file entry"),
        }
        match &value.context.items[1] {
            ContextEntry::File { key, .. } => {
                assert!(key.starts_with("file:src/app.ts:1:2:c="));
            }
            _ => panic!("expected file entry"),
        }

        assert_eq!(
            ComposerStore::decode_persisted(&json!({ "prompt": false, "cursor": null, "context": null })),
            ComposerStore::default()
        );
    }

    #[test]
    fn restores_extension_notes_and_legacy_browser_comments_without_process_bound_refs() {
        let durable = json!({
            "type": "note",
            "origin": "example",
            "label": "button#save",
            "icon": "select-element",
            "subject": r#"the "button#save" element"#,
            "href": "tab_00000000-0000-4000-8000-000000000000",
            "comment": "Rename this",
            "commentID": "note"
        });
        let mut note = durable.clone();
        note["live"] = json!({
            "subject": r#"the "button#save" element (browser ref @e42)"#,
            "href": "tab_00000000-0000-4000-8000-000000000000#e42"
        });

        let browser = json!({
            "type": "browser",
            "tabID": "tab_00000000-0000-4000-8000-000000000000",
            "url": "http://localhost:5173/",
            "element": { "ref": "e42", "selector": "#save", "label": "button#save", "role": 42 },
            "comment": "Rename this",
            "commentID": "picked",
            "key": "browser:tab_00000000-0000-4000-8000-000000000000:c=picked"
        });

        let mut bad_note = note.clone();
        bad_note["subject"] = Value::Null;
        let mut bad_browser = browser.clone();
        bad_browser["url"] = Value::Null;

        let value = ComposerStore::decode_persisted(&json!({
            "context": { "items": [note, bad_note, browser, bad_browser] }
        }));

        assert_eq!(value.context.items.len(), 2);
        assert_eq!(
            serde_json::to_value(&value.context.items[0]).unwrap(),
            json!({
                "type": "note",
                "origin": "example",
                "label": "button#save",
                "icon": "select-element",
                "subject": r#"the "button#save" element"#,
                "href": "tab_00000000-0000-4000-8000-000000000000",
                "comment": "Rename this",
                "commentID": "note",
                "key": "note:example:c=note"
            })
        );
        assert_eq!(
            serde_json::to_value(&value.context.items[1]).unwrap(),
            json!({
                "type": "note",
                "origin": "browser",
                "label": "button#save",
                "icon": "select-element",
                "subject": r##"the "button#save" element in browser tab tab_00000000-0000-4000-8000-000000000000 at http://localhost:5173/ (selector "#save")"##,
                "href": "tab_00000000-0000-4000-8000-000000000000",
                "comment": "Rename this",
                "commentID": "picked",
                "key": "note:browser:c=picked"
            })
        );
    }

    #[test]
    fn drops_invalid_parts_without_losing_valid_mentions_or_optional_field_recovery() {
        let value = ComposerStore::decode_persisted(&json!({
            "prompt": [
                sample_text(),
                { "type": "agent", "content": "@build", "start": 5, "end": 11, "name": "build" },
                { "type": "skill", "content": "@effect", "start": 11, "end": 18, "id": "effect", "name": "Effect" },
                { "type": "agent", "content": "@broken", "start": 18, "end": 25, "name": 42 },
                {
                    "type": "file",
                    "path": "src/app.ts",
                    "content": "@src/app.ts",
                    "start": 18,
                    "end": 29,
                    "selection": { "startLine": "broken" },
                    "mime": 42,
                    "filename": "app.ts",
                    "source": { "type": "invalid" }
                }
            ],
            "model": { "providerID": "provider", "modelID": "model", "variant": null },
            "retry": { "id": "msg_retry", "agent": "build", "providerID": "provider", "modelID": "model", "variant": false }
        }));

        assert_eq!(value.prompt.len(), 4);
        assert!(matches!(value.prompt[0], ContentPart::Text(_)));
        assert!(matches!(value.prompt[1], ContentPart::Agent(_)));
        assert!(matches!(value.prompt[2], ContentPart::Skill(_)));
        assert_eq!(
            serde_json::to_value(&value.prompt[3]).unwrap(),
            json!({
                "type": "file",
                "path": "src/app.ts",
                "content": "@src/app.ts",
                "start": 18.0,
                "end": 29.0,
                "filename": "app.ts"
            })
        );
        assert_eq!(value.model.as_ref().unwrap().variant, Some(None));
        assert_eq!(
            value.retry,
            Some(RetryState {
                id: session_message::ID::make("msg_retry"),
                agent: "build".to_string(),
                provider_id: "provider".to_string(),
                model_id: "model".to_string(),
                variant: None,
            })
        );
        let round_tripped = ComposerStore::decode_persisted(&serde_json::to_value(&value).unwrap());
        assert_eq!(round_tripped, value);
    }

    #[test]
    fn preserves_file_source_variants_through_canonical_round_trips() {
        let source_text = json!({ "value": "@source", "start": 0, "end": 7 });
        let sources = [
            json!({ "type": "file", "path": "src/app.ts", "text": source_text }),
            json!({ "type": "resource", "clientName": "docs", "uri": "docs://example", "text": source_text }),
            json!({
                "type": "symbol",
                "path": "src/app.ts",
                "name": "App",
                "kind": 1,
                "range": { "start": { "line": 1, "character": 0 }, "end": { "line": 2, "character": 1 } },
                "text": source_text
            }),
        ];
        let prompt: Vec<Value> = sources
            .iter()
            .map(|source| {
                json!({
                    "type": "file",
                    "path": "src/app.ts",
                    "content": "@source",
                    "start": 0,
                    "end": 7,
                    "source": source,
                    "selection": { "startLine": 1, "startChar": 0, "endLine": 2, "endChar": 1 }
                })
            })
            .collect();

        let value = ComposerStore::decode_persisted(&json!({ "prompt": prompt }));
        assert_eq!(value.prompt.len(), 3);
        let round_tripped = ComposerStore::decode_persisted(&serde_json::to_value(&value).unwrap());
        assert_eq!(round_tripped, value);
    }

    #[test]
    fn migrates_inline_images_keeps_store_references_without_url_and_never_encodes_data_url() {
        let img = |extra: Value| {
            let mut obj = sample_image_base();
            for (k, v) in extra.as_object().unwrap() {
                obj.insert(k.clone(), v.clone());
            }
            Value::Object(obj)
        };

        let value = ComposerStore::decode_persisted(&json!({
            "prompt": [
                img(json!({ "dataUrl": "data:image/png;base64,YQ==", "sourcePath": "/image.png" })),
                img(json!({ "blob": { "id": "data:image/png;base64,Yg==" } })),
                img(json!({ "blob": { "id": "hash", "url": "blob:hydrated" } })),
                img(json!({ "blob": { "id": "missing" } })),
                img(json!({ "blob": { "id": "bad", "url": "https://example.com/image.png" } })),
                img(json!({ "blob": { "id": "missing" }, "dataUrl": "data:image/png;base64,YQ==" })),
                img(json!({ "blob": { "id": 42 } }))
            ]
        }));

        assert_eq!(value.prompt.len(), 6);
        assert_eq!(
            value.prompt[0],
            ContentPart::Image(ImageAttachmentPart {
                id: "image".to_string(),
                filename: "image.png".to_string(),
                source_path: Some("/image.png".to_string()),
                mime: "image/png".to_string(),
                blob: ImageBlob {
                    id: "data:image/png;base64,YQ==".to_string(),
                    url: "data:image/png;base64,YQ==".to_string(),
                },
            })
        );
        for (idx, expected_id) in [(3, "missing"), (4, "bad"), (5, "missing")] {
            match &value.prompt[idx] {
                ContentPart::Image(part) => {
                    assert_eq!(part.blob.id, expected_id);
                    assert_eq!(part.blob.url, "");
                }
                _ => panic!("expected image at {idx}"),
            }
        }
        let encoded = serde_json::to_value(&value).unwrap();
        assert!(!encoded.to_string().contains("dataUrl"));
        assert_eq!(ComposerStore::decode_persisted(&encoded), value);
    }

    #[test]
    fn migrates_legacy_history_arrays_and_recovers_entries_parts_and_comments_independently() {
        let mut legacy_img = sample_image_base();
        legacy_img.insert("dataUrl".to_string(), json!("data:image/png;base64,YQ=="));

        let mut bad_comment = sample_comment();
        bad_comment["selection"] = Value::Null;

        let value = PromptHistoryState::decode_persisted(&json!({
            "entries": [
                [sample_text(), null, Value::Object(legacy_img)],
                null,
                {},
                { "prompt": false, "comments": [] },
                { "prompt": [sample_text(), { "type": "invalid" }], "comments": [sample_comment(), bad_comment, false] },
                { "prompt": [sample_text()], "comments": false }
            ]
        }));

        assert_eq!(value.entries.len(), 3);
        assert_eq!(value.entries[0].prompt.len(), 2);
        assert!(value.entries[0].comments.is_empty());
        assert_eq!(value.entries[1].prompt.len(), 1);
        assert_eq!(value.entries[1].comments.len(), 1);
        assert_eq!(value.entries[2].prompt.len(), 1);
        assert!(value.entries[2].comments.is_empty());

        let encoded = serde_json::to_value(&value).unwrap();
        assert!(!encoded.to_string().contains("dataUrl"));
        assert_eq!(PromptHistoryState::decode_persisted(&encoded), value);
        assert_eq!(
            PromptHistoryState::decode_persisted(&json!({ "entries": "invalid" })),
            PromptHistoryState::default()
        );
    }

    #[test]
    fn recovers_comments_per_file_and_entry_without_discarding_healthy_siblings() {
        let line = LineComment {
            id: "comment".to_string(),
            file: "src/app.ts".to_string(),
            selection: SelectedLineRange {
                start: 1.0,
                end: 2.0,
                side: Some(LineSide::Additions),
                end_side: Some(LineSide::Deletions),
            },
            comment: "note".to_string(),
            time: 1.0,
        };
        let line_json = serde_json::to_value(&line).unwrap();
        let mut bad_time = line_json.clone();
        bad_time["time"] = json!("bad");
        let mut bad_side = line_json.clone();
        bad_side["selection"] = json!({ "start": 2, "end": 4, "side": "bad" });
        let mut healthy = line_json.clone();
        healthy["file"] = json!("healthy.ts");

        let value = CommentStore::decode_persisted(&json!({
            "comments": {
                "src/app.ts": [line_json, null, bad_time, bad_side],
                "broken.ts": { "invalid": true },
                "healthy.ts": [healthy]
            }
        }));

        assert_eq!(
            value.comments.get("src/app.ts").unwrap(),
            &vec![
                line.clone(),
                LineComment {
                    selection: SelectedLineRange {
                        start: 2.0,
                        end: 4.0,
                        side: None,
                        end_side: None,
                    },
                    ..line.clone()
                }
            ]
        );
        assert!(value.comments.get("broken.ts").unwrap().is_empty());
        assert_eq!(value.comments.get("healthy.ts").unwrap().len(), 1);

        let encoded = serde_json::to_value(&value).unwrap();
        assert_eq!(CommentStore::decode_persisted(&encoded), value);
        assert_eq!(CommentStore::decode_persisted(&json!({})), CommentStore::default());
        assert_eq!(
            CommentStore::decode_persisted(&json!({ "comments": [] })),
            CommentStore::default()
        );
    }
}
