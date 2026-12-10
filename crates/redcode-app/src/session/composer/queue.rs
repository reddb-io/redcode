//! 1:1 port of `packages/app/src/session/composer/queue.ts`.

use crate::composer::comment_note::read_prompt_presentation;
use crate::composer::prompt::{
    PromptAttachment, PromptAttachmentSource, PromptSourceAgent, PromptSourceSkill,
};
use crate::composer::request::{
    BuildPromptRequestInput, InlineImageInput, MentionSpan, build_prompt_request,
};
use crate::composer::schema::{
    ComposerMode, ContentPart, ImageAttachmentPart, ImageBlob, PathAttachmentPart, Prompt,
    RetryState,
};
use crate::runtime::persistence::drafts::{
    BlobReference, blob_data_url, create_legacy_blob_reference,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ComposerDelivery {
    #[default]
    Queue,
    Steer,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct QueuedPromptTime {
    pub created: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct QueuedPromptPayload {
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<PromptAttachment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<PromptSourceAgent>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<PromptSourceSkill>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QueuedPrompt {
    pub id: String,
    #[serde(rename = "sessionID")]
    pub session_id: String,
    pub time: QueuedPromptTime,
    #[serde(rename = "type")]
    pub r#type: String,
    pub delivery: ComposerDelivery,
    pub payload: QueuedPromptPayload,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueuedPromptReplacement {
    pub original: String,
    pub replacement: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueuedPromptRow {
    pub id: String,
    pub text: String,
    pub attachments: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EditStash {
    pub prompt: Prompt,
    pub cursor: usize,
    pub mode: ComposerMode,
    pub retry: Option<RetryState>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SessionQueueEditState {
    pub id: String,
    pub stash: EditStash,
}

#[derive(Clone, Debug, Default)]
pub struct SessionQueue {
    pub session_id: String,
    pub editing: Option<SessionQueueEditState>,
    pub busy: bool,
    pub undoing: bool,
    pub working: bool,
    pub behavior: ComposerDelivery,
}

pub type SessionQueueView = SessionQueue;

impl SessionQueue {
    pub fn delivery(&self) -> ComposerDelivery {
        if self.working {
            self.behavior
        } else {
            ComposerDelivery::Steer
        }
    }

    pub fn alternate(&self) -> Option<ComposerDelivery> {
        if self.editing.is_some() {
            return Some(ComposerDelivery::Steer);
        }
        if !self.working {
            return None;
        }
        Some(match self.behavior {
            ComposerDelivery::Queue => ComposerDelivery::Steer,
            ComposerDelivery::Steer => ComposerDelivery::Queue,
        })
    }

    pub fn editing_id(&self) -> Option<&str> {
        self.editing.as_ref().map(|e| e.id.as_str())
    }
}

pub fn create_session_queue(
    session_id: impl Into<String>,
    working: bool,
    behavior: ComposerDelivery,
) -> SessionQueue {
    SessionQueue {
        session_id: session_id.into(),
        editing: None,
        busy: false,
        undoing: false,
        working,
        behavior,
    }
}

pub fn queued_prompt_rows(
    items: &[QueuedPrompt],
    replacement: Option<&QueuedPromptReplacement>,
) -> Vec<QueuedPromptRow> {
    let replaced = replacement
        .is_some_and(|rep| items.iter().any(|item| item.id == rep.replacement));

    items
        .iter()
        .filter(|item| !(replaced && replacement.is_some_and(|rep| item.id == rep.original)))
        .map(|item| {
            let extra_attachments = read_prompt_presentation(item.payload.metadata.as_ref())
                .map_or(0, |p| p.attachments.len());
            QueuedPromptRow {
                id: item.id.clone(),
                text: queued_prompt_text(item),
                attachments: item.payload.files.len() + extra_attachments,
            }
        })
        .collect()
}

pub fn queued_prompt_text(item: &QueuedPrompt) -> String {
    if let Some(display) = item
        .payload
        .metadata
        .as_ref()
        .and_then(|meta| meta.get("displayText"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        return display.to_string();
    }
    item.payload.text.clone()
}

fn is_composer_attachment(file: &PromptAttachment) -> bool {
    file.mention.is_none() && matches!(file.source, PromptAttachmentSource::Inline)
}

fn stored_file_uri(file: &PromptAttachment) -> String {
    match &file.source {
        PromptAttachmentSource::Uri { uri } => uri.clone(),
        PromptAttachmentSource::Inline => format!(
            "data:{};base64,{}",
            file.mime,
            file.data.as_deref().unwrap_or("")
        ),
    }
}

/// Inline attachments are the files the composer added itself, so they return to it as image parts
/// that an edit can remove or extend, and path references return as path parts.
pub fn queued_prompt_attachments(item: &QueuedPrompt) -> Vec<ContentPart> {
    let mut out = Vec::new();
    for (index, file) in item
        .payload
        .files
        .iter()
        .filter(|file| is_composer_attachment(file))
        .enumerate()
    {
        let data_url = format!(
            "data:{};base64,{}",
            file.mime,
            file.data.as_deref().unwrap_or("")
        );
        let blob_ref = create_legacy_blob_reference(&data_url);
        out.push(ContentPart::Image(ImageAttachmentPart {
            id: format!("{}:file:{index}", item.id),
            filename: file
                .name
                .clone()
                .unwrap_or_else(|| "attachment".to_string()),
            source_path: None,
            mime: file.mime.clone(),
            blob: ImageBlob {
                id: blob_ref.id,
                url: blob_ref.url,
            },
        }));
    }

    if let Some(pres) = read_prompt_presentation(item.payload.metadata.as_ref()) {
        for (index, file) in pres.attachments.into_iter().enumerate() {
            out.push(ContentPart::Path(PathAttachmentPart {
                id: format!("{}:path:{index}", item.id),
                filename: file.name,
                mime: file.mime,
                path: file.path,
            }));
        }
    }

    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct EditedPromptFile {
    pub uri: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub mention: Option<MentionSpan>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EditedPromptInput {
    pub session_id: String,
    pub text: String,
    pub files: Vec<EditedPromptFile>,
    pub agents: Vec<PromptSourceAgent>,
    pub skills: Vec<PromptSourceSkill>,
    pub metadata: Map<String, Value>,
}

fn remap_mention(text: &str, value: Option<&MentionSpan>) -> Option<MentionSpan> {
    let value = value?;
    let byte_start = text.find(&value.text)?;
    let start = text[..byte_start].encode_utf16().count() as f64;
    let end = start + (value.text.encode_utf16().count() as f64);
    Some(MentionSpan {
        text: value.text.clone(),
        start,
        end,
    })
}

pub async fn edited_prompt_input(
    session_id: &str,
    directory: &str,
    item: Option<&QueuedPrompt>,
    prompt: &Prompt,
    text: &str,
) -> Result<EditedPromptInput, String> {
    let mut images = Vec::new();
    for part in prompt {
        if let ContentPart::Image(img) = part {
            let data_url = blob_data_url(
                &BlobReference {
                    id: img.blob.id.clone(),
                    url: img.blob.url.clone(),
                },
                &img.mime,
            )
            .await?;
            images.push(InlineImageInput {
                id: img.id.clone(),
                filename: img.filename.clone(),
                source_path: img.source_path.clone(),
                mime: img.mime.clone(),
                data_url,
            });
        }
    }

    let request = build_prompt_request(BuildPromptRequestInput {
        prompt,
        context: &[],
        images: &images,
        text,
        session_directory: directory,
        existing_mentions: None,
    });

    let payload = item.map(|i| &i.payload);
    let display = item.map(queued_prompt_text).unwrap_or_default();
    let notes = match payload {
        Some(p) if !display.is_empty() && p.text.starts_with(&display) => {
            &p.text[display.len()..]
        }
        _ => "",
    };

    let mut files = Vec::new();
    if let Some(p) = payload {
        for file in &p.files {
            let uri = stored_file_uri(file);
            if !is_composer_attachment(file)
                && file
                    .mention
                    .as_ref()
                    .is_none_or(|m| text.contains(&m.text))
                && !request.files.iter().any(|entry| entry.uri == uri)
            {
                files.push(EditedPromptFile {
                    uri,
                    name: file.name.clone(),
                    description: file.description.clone(),
                    mention: remap_mention(text, file.mention.as_ref()),
                });
            }
        }
    }
    for file in &request.files {
        files.push(EditedPromptFile {
            uri: file.uri.clone(),
            name: file.name.clone(),
            description: file.description.clone(),
            mention: file.mention.clone(),
        });
    }

    let mut agents = Vec::new();
    if let Some(p) = payload {
        for agent in &p.agents {
            if agent
                .mention
                .as_ref()
                .is_none_or(|m| text.contains(&m.text))
                && !request.agents.iter().any(|e| e.name == agent.name)
            {
                agents.push(PromptSourceAgent {
                    name: agent.name.clone(),
                    mention: remap_mention(text, agent.mention.as_ref()),
                });
            }
        }
    }
    for agent in &request.agents {
        agents.push(PromptSourceAgent {
            name: agent.name.clone(),
            mention: remap_mention(text, agent.mention.as_ref()),
        });
    }

    let mut skills = Vec::new();
    if let Some(p) = payload {
        for skill in &p.skills {
            if skill
                .mention
                .as_ref()
                .is_none_or(|m| text.contains(&m.text))
                && !request.skills.iter().any(|e| e.id.0 == skill.id)
            {
                skills.push(PromptSourceSkill {
                    id: skill.id.clone(),
                    name: skill.name.clone(),
                    mention: remap_mention(text, skill.mention.as_ref()),
                });
            }
        }
    }
    for skill in &request.skills {
        skills.push(PromptSourceSkill {
            id: skill.id.0.clone(),
            name: skill.name.0.clone(),
            mention: remap_mention(text, skill.mention.as_ref()),
        });
    }

    let mut metadata = payload
        .and_then(|p| p.metadata.clone())
        .unwrap_or_default();
    let comments = if !notes.is_empty() {
        payload
            .and_then(|p| p.metadata.as_ref())
            .and_then(|m| m.get("comments"))
            .cloned()
            .unwrap_or_else(|| json!([]))
    } else {
        json!([])
    };
    metadata.insert("comments".to_string(), comments);
    metadata.insert(
        "displayText".to_string(),
        Value::String(request.display_text),
    );
    metadata.insert(
        "attachments".to_string(),
        serde_json::to_value(&request.attachments).unwrap_or_else(|_| json!([])),
    );

    Ok(EditedPromptInput {
        session_id: session_id.to_string(),
        text: format!("{}{notes}", request.text),
        files,
        agents,
        skills,
        metadata,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queued_item(id: &str, text: &str) -> QueuedPrompt {
        QueuedPrompt {
            id: id.to_string(),
            session_id: "ses_1".to_string(),
            time: QueuedPromptTime { created: 1.0 },
            r#type: "user".to_string(),
            delivery: ComposerDelivery::Queue,
            payload: QueuedPromptPayload {
                text: text.to_string(),
                ..Default::default()
            },
        }
    }

    #[test]
    fn queued_prompt_rows_handles_replacements_and_unrelated_entries() {
        let original = queued_item("msg_original", "original");
        let mut replacement = queued_item("msg_replacement", "edited");
        replacement.time.created = 2.0;
        let other = queued_item("msg_other", "other");
        let edit = QueuedPromptReplacement {
            original: "msg_original".to_string(),
            replacement: "msg_replacement".to_string(),
        };

        assert_eq!(
            queued_prompt_rows(&[original.clone(), replacement.clone()], Some(&edit)),
            vec![QueuedPromptRow {
                id: "msg_replacement".to_string(),
                text: "edited".to_string(),
                attachments: 0,
            }]
        );

        assert_eq!(
            queued_prompt_rows(std::slice::from_ref(&original), Some(&edit)),
            vec![QueuedPromptRow {
                id: "msg_original".to_string(),
                text: "original".to_string(),
                attachments: 0,
            }]
        );

        assert_eq!(
            queued_prompt_rows(&[original.clone(), replacement.clone()], None),
            vec![
                QueuedPromptRow {
                    id: "msg_original".to_string(),
                    text: "original".to_string(),
                    attachments: 0,
                },
                QueuedPromptRow {
                    id: "msg_replacement".to_string(),
                    text: "edited".to_string(),
                    attachments: 0,
                },
            ]
        );

        assert_eq!(
            queued_prompt_rows(&[original, other, replacement], Some(&edit)),
            vec![
                QueuedPromptRow {
                    id: "msg_other".to_string(),
                    text: "other".to_string(),
                    attachments: 0,
                },
                QueuedPromptRow {
                    id: "msg_replacement".to_string(),
                    text: "edited".to_string(),
                    attachments: 0,
                },
            ]
        );
    }

    #[test]
    fn returns_inline_attachments_as_composer_image_parts() {
        let mut item = queued_item("msg_original", "");
        item.payload.files = vec![
            PromptAttachment {
                data: Some("aGk=".to_string()),
                uri: None,
                mime: "image/png".to_string(),
                source: PromptAttachmentSource::Inline,
                name: Some("shot.png".to_string()),
                description: None,
                mention: None,
            },
            PromptAttachment {
                data: Some("aGk=".to_string()),
                uri: None,
                mime: "application/pdf".to_string(),
                source: PromptAttachmentSource::Inline,
                name: None,
                description: None,
                mention: None,
            },
        ];

        assert_eq!(
            queued_prompt_attachments(&item),
            vec![
                ContentPart::Image(ImageAttachmentPart {
                    id: "msg_original:file:0".to_string(),
                    filename: "shot.png".to_string(),
                    source_path: None,
                    mime: "image/png".to_string(),
                    blob: ImageBlob {
                        id: "data:image/png;base64,aGk=".to_string(),
                        url: "data:image/png;base64,aGk=".to_string(),
                    },
                }),
                ContentPart::Image(ImageAttachmentPart {
                    id: "msg_original:file:1".to_string(),
                    filename: "attachment".to_string(),
                    source_path: None,
                    mime: "application/pdf".to_string(),
                    blob: ImageBlob {
                        id: "data:application/pdf;base64,aGk=".to_string(),
                        url: "data:application/pdf;base64,aGk=".to_string(),
                    },
                }),
            ]
        );
    }
}
