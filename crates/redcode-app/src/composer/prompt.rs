//! 1:1 port of `packages/app/src/composer/prompt.ts`.

use crate::composer::comment_note::{comment_context_item, read_prompt_presentation};
use crate::composer::request::{BuildPromptRequestInput, MentionSpan, build_prompt_request};
use crate::composer::schema::{
    AgentPart, ContentPart, ContextEntry, ContextItem, FileAttachmentPart, FileContextItem,
    ImageAttachmentPart, ImageBlob, PathAttachmentPart, Prompt, SkillPart, TextPart,
    context_item_key,
};
use crate::runtime::persistence::drafts::create_legacy_blob_reference;
use crate::schema::skill;
use crate::workspaces::files::path::{
    create_path_helpers, decode_file_path, strip_file_protocol, strip_query_and_hash,
};
use crate::workspaces::files::types::FileSelection;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashSet;
use url::form_urlencoded;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum PromptAttachmentSource {
    Inline,
    Uri { uri: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PromptAttachment {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uri: Option<String>,
    pub mime: String,
    pub source: PromptAttachmentSource,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mention: Option<MentionSpan>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PromptSourceAgent {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mention: Option<MentionSpan>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PromptSourceSkill {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mention: Option<MentionSpan>,
}

/// A user message or a pending inbox item: the materialized transcript row shares the inbox payload's shape.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PromptSource {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub files: Vec<PromptAttachment>,
    #[serde(default)]
    pub agents: Vec<PromptSourceAgent>,
    #[serde(default)]
    pub skills: Vec<PromptSourceSkill>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
}

#[derive(Clone, Debug, Default)]
pub struct ExtractPromptOptions<'a> {
    pub directory: Option<&'a str>,
    pub attachment_name: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExtractedPromptContext {
    pub comments: Vec<ContextItem>,
    pub files: Vec<FileContextItem>,
}

enum InlinePart {
    File {
        start: isize,
        end: isize,
        value: String,
        path: String,
        selection: Option<FileSelection>,
        url: Option<String>,
        mime: Option<String>,
        filename: Option<String>,
        description: Option<String>,
    },
    Agent {
        start: isize,
        end: isize,
        value: String,
        name: String,
    },
    Skill {
        start: isize,
        end: isize,
        value: String,
        id: skill::ID,
        name: skill::Name,
    },
}

impl InlinePart {
    fn start(&self) -> isize {
        match self {
            Self::File { start, .. } | Self::Agent { start, .. } | Self::Skill { start, .. } => {
                *start
            }
        }
    }

    fn end(&self) -> isize {
        match self {
            Self::File { end, .. } | Self::Agent { end, .. } | Self::Skill { end, .. } => *end,
        }
    }

    fn value(&self) -> &str {
        match self {
            Self::File { value, .. } | Self::Agent { value, .. } | Self::Skill { value, .. } => {
                value
            }
        }
    }
}

fn selection_from_file_url(url: &str) -> Option<FileSelection> {
    let query_index = url.find('?')?;
    let query = &url[query_index + 1..];
    let mut start_raw: Option<String> = None;
    let mut end_raw: Option<String> = None;
    for (k, v) in form_urlencoded::parse(query.as_bytes()) {
        match k.as_ref() {
            "start" if start_raw.is_none() => start_raw = Some(v.into_owned()),
            "end" if end_raw.is_none() => end_raw = Some(v.into_owned()),
            _ => {}
        }
    }
    let start_line = start_raw?.parse::<f64>().ok().filter(|n| n.is_finite())?;
    let end_line = end_raw?.parse::<f64>().ok().filter(|n| n.is_finite())?;
    Some(FileSelection {
        start_line,
        end_line,
        start_char: 0.0,
        end_char: 0.0,
    })
}

fn to_relative(directory: Option<&str>, path: &str) -> String {
    let Some(dir) = directory.filter(|d| !d.is_empty()) else {
        return path.to_string();
    };
    let prefix = if dir.ends_with('/') {
        dir.to_string()
    } else {
        format!("{dir}/")
    };
    path.strip_prefix(&prefix).unwrap_or(path).to_string()
}

/// Restores the composer content that produced a prompt, losing nothing it carried.
pub fn extract_prompt_from_message(
    message: &PromptSource,
    opts: Option<ExtractPromptOptions<'_>>,
) -> Prompt {
    let opts = opts.unwrap_or_default();
    let presentation = read_prompt_presentation(message.metadata.as_ref());
    let text = presentation
        .as_ref()
        .map(|p| p.display_text.as_str())
        .unwrap_or(message.text.as_str());
    let directory = opts.directory;
    let attachment_name = opts.attachment_name.unwrap_or("attachment");

    let mut inline: Vec<InlinePart> = Vec::new();
    let mut trailing: Vec<InlinePart> = Vec::new();
    let mut attachments: Vec<ContentPart> = Vec::new();

    for file in &message.files {
        let uri = match &file.source {
            PromptAttachmentSource::Uri { uri } => uri.clone(),
            PromptAttachmentSource::Inline => match &file.uri {
                Some(media_uri) => media_uri.clone(),
                None => format!(
                    "data:{};base64,{}",
                    file.mime,
                    file.data.as_deref().unwrap_or("")
                ),
            },
        };

        if let Some(ref mention) = file.mention {
            let raw_path = mention
                .text
                .strip_prefix('@')
                .unwrap_or(mention.text.as_str());
            inline.push(InlinePart::File {
                start: mention.start as isize,
                end: mention.end as isize,
                value: mention.text.clone(),
                path: to_relative(directory, raw_path),
                selection: selection_from_file_url(&uri),
                url: Some(uri),
                mime: Some(file.mime.clone()),
                filename: file.name.clone(),
                description: file.description.clone(),
            });
            continue;
        }

        if let PromptAttachmentSource::Uri { uri: ref u } = file.source
            && u.starts_with("file:")
        {
            continue;
        }

        let stored = matches!(file.source, PromptAttachmentSource::Inline)
            || file.data.as_deref().is_some_and(|d| !d.is_empty());

        let data_url = match &file.source {
            PromptAttachmentSource::Uri { uri: u } if u.starts_with("data:") => Some(u.clone()),
            _ => file.uri.clone().or_else(|| {
                stored.then(|| {
                    format!(
                        "data:{};base64,{}",
                        file.mime,
                        file.data.as_deref().unwrap_or("")
                    )
                })
            }),
        };

        let Some(data_url) = data_url else {
            continue;
        };

        let blob_ref = create_legacy_blob_reference(&data_url);
        attachments.push(ContentPart::Image(ImageAttachmentPart {
            id: format!("{}:file:{}", message.id, attachments.len()),
            filename: file
                .name
                .clone()
                .unwrap_or_else(|| attachment_name.to_string()),
            source_path: None,
            mime: file.mime.clone(),
            blob: ImageBlob {
                id: blob_ref.id,
                url: blob_ref.url,
            },
        }));
    }

    for agent in &message.agents {
        match &agent.mention {
            Some(mention) => inline.push(InlinePart::Agent {
                start: mention.start as isize,
                end: mention.end as isize,
                value: mention.text.clone(),
                name: agent.name.clone(),
            }),
            None => trailing.push(InlinePart::Agent {
                start: -1,
                end: -1,
                value: format!("@{}", agent.name),
                name: agent.name.clone(),
            }),
        }
    }

    for attached in &message.skills {
        let id = skill::ID(attached.id.clone());
        let name = skill::Name(attached.name.clone());
        match &attached.mention {
            Some(mention) => inline.push(InlinePart::Skill {
                start: mention.start as isize,
                end: mention.end as isize,
                value: mention.text.clone(),
                id,
                name,
            }),
            None => trailing.push(InlinePart::Skill {
                start: -1,
                end: -1,
                value: format!("@{}", attached.id),
                id,
                name,
            }),
        }
    }

    if let Some(ref pres) = presentation {
        for (index, file) in pres.attachments.iter().enumerate() {
            attachments.push(ContentPart::Path(PathAttachmentPart {
                id: format!("{}:path:{index}", message.id),
                filename: file.name.clone(),
                mime: file.mime.clone(),
                path: file.path.clone(),
            }));
        }
    }

    build_prompt(text, inline, trailing, attachments)
}

fn strip_leading_slash_drive(path: String) -> String {
    let b = path.as_bytes();
    if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
        path[1..].to_string()
    } else {
        path
    }
}

/// The composer context a sent prompt restores: its comments, and the files it attached without a mention.
pub fn extract_prompt_context(
    message: &PromptSource,
    directory: Option<&str>,
) -> ExtractedPromptContext {
    let comments: Vec<ContextItem> = read_prompt_presentation(message.metadata.as_ref())
        .map(|pres| {
            pres.comments
                .iter()
                .map(comment_context_item)
                .collect()
        })
        .unwrap_or_default();

    let comment_entries: Vec<ContextEntry> = comments
        .iter()
        .map(|item| {
            let key = context_item_key(item);
            match item {
                ContextItem::File(f) => ContextEntry::File {
                    item: f.clone(),
                    key,
                },
                ContextItem::Note(n) => ContextEntry::Note {
                    item: n.clone(),
                    key,
                },
            }
        })
        .collect();

    let empty_prompt = Vec::new();
    let regenerated: HashSet<String> = build_prompt_request(BuildPromptRequestInput {
        prompt: &empty_prompt,
        context: &comment_entries,
        images: &[],
        text: "",
        session_directory: directory.unwrap_or(""),
        existing_mentions: None,
    })
    .files
    .into_iter()
    .map(|f| f.uri)
    .collect();

    let helpers = directory
        .filter(|d| !d.is_empty())
        .map(|d| {
            let owned = d.to_string();
            create_path_helpers(move || owned.clone())
        });

    let mut files = Vec::new();
    for file in &message.files {
        if file.mention.is_some() {
            continue;
        }
        let PromptAttachmentSource::Uri { ref uri } = file.source else {
            continue;
        };
        if !uri.starts_with("file:") || regenerated.contains(uri) {
            continue;
        }
        let absolute = strip_leading_slash_drive(decode_file_path(strip_query_and_hash(
            strip_file_protocol(uri),
        )));
        let normalized = helpers
            .as_ref()
            .map(|h| h.normalize(uri))
            .filter(|s| !s.is_empty())
            .unwrap_or(absolute);

        files.push(FileContextItem {
            path: normalized,
            selection: selection_from_file_url(uri),
            comment: None,
            comment_id: None,
            comment_origin: None,
            preview: None,
            name: file.name.clone(),
            description: file.description.clone(),
        });
    }

    ExtractedPromptContext { comments, files }
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

fn utf16_to_byte_index(s: &str, utf16_offset: usize) -> Option<usize> {
    if utf16_offset == 0 {
        return Some(0);
    }
    let mut units = 0usize;
    for (byte_idx, ch) in s.char_indices() {
        if units == utf16_offset {
            return Some(byte_idx);
        }
        if units > utf16_offset {
            return None;
        }
        units += ch.len_utf16();
    }
    if units == utf16_offset {
        Some(s.len())
    } else {
        None
    }
}

fn utf16_slice(s: &str, start: usize, end: usize) -> Option<&str> {
    if start > end {
        return None;
    }
    let b_start = utf16_to_byte_index(s, start)?;
    let b_end = utf16_to_byte_index(s, end)?;
    Some(&s[b_start..b_end])
}

fn utf16_index_of(haystack: &str, needle: &str, from_u16: usize) -> Option<usize> {
    let start_b = utf16_to_byte_index(haystack, from_u16)?;
    let rel_b = haystack[start_b..].find(needle)?;
    Some(from_u16 + utf16_len(&haystack[start_b..start_b + rel_b]))
}

fn build_prompt(
    text: &str,
    mut inline: Vec<InlinePart>,
    trailing: Vec<InlinePart>,
    attachments: Vec<ContentPart>,
) -> Prompt {
    inline.sort_by(|a, b| a.start().cmp(&b.start()).then_with(|| a.end().cmp(&b.end())));

    let mut result: Prompt = Vec::new();
    let mut position = 0usize;
    let mut cursor = 0usize;
    let mut tail = String::new();
    let text_u16_len = utf16_len(text);

    let push_text = |content: &str, result: &mut Prompt, position: &mut usize, tail: &mut String| {
        if content.is_empty() {
            return;
        }
        let len = utf16_len(content);
        result.push(ContentPart::Text(TextPart {
            content: content.to_string(),
            start: *position as f64,
            end: (*position + len) as f64,
        }));
        *position += len;
        *tail = content.to_string();
    };

    let push_part = |item: InlinePart, result: &mut Prompt, position: &mut usize, tail: &mut String| {
        let content = item.value().to_string();
        let len = utf16_len(&content);
        let start = *position as f64;
        let end = (*position + len) as f64;
        *position += len;
        *tail = content.clone();

        match item {
            InlinePart::Agent { name, .. } => {
                result.push(ContentPart::Agent(AgentPart {
                    content,
                    start,
                    end,
                    name,
                }));
            }
            InlinePart::Skill { id, name, .. } => {
                result.push(ContentPart::Skill(SkillPart {
                    content,
                    start,
                    end,
                    id,
                    name,
                }));
            }
            InlinePart::File {
                path,
                selection,
                url,
                mime,
                filename,
                description,
                ..
            } => {
                result.push(ContentPart::File(Box::new(FileAttachmentPart {
                    content,
                    start,
                    end,
                    path,
                    selection,
                    mime,
                    filename,
                    description,
                    url,
                    source: None,
                })));
            }
        }
    };

    let mut unplaced: Vec<InlinePart> = Vec::new();
    for item in inline {
        if item.value().is_empty() {
            continue;
        }
        let item_start = item.start();
        let item_end = item.end();
        let mismatch = item_start < (cursor as isize)
            || item_end < item_start
            || (item_end as usize) > text_u16_len
            || utf16_slice(text, item_start as usize, item_end as usize) != Some(item.value());

        let found_start = if mismatch {
            utf16_index_of(text, item.value(), cursor)
        } else {
            Some(item_start as usize)
        };

        let Some(start) = found_start else {
            unplaced.push(item);
            continue;
        };

        if let Some(before) = utf16_slice(text, cursor, start) {
            push_text(before, &mut result, &mut position, &mut tail);
        }
        let val_len = utf16_len(item.value());
        push_part(item, &mut result, &mut position, &mut tail);
        cursor = start + val_len;
    }

    if let Some(rest) = utf16_slice(text, cursor, text_u16_len) {
        push_text(rest, &mut result, &mut position, &mut tail);
    }

    for item in unplaced.into_iter().chain(trailing) {
        if !tail.is_empty() && !tail.chars().last().is_some_and(char::is_whitespace) {
            push_text(" ", &mut result, &mut position, &mut tail);
        }
        push_part(item, &mut result, &mut position, &mut tail);
    }

    if result.is_empty() {
        result.push(ContentPart::Text(TextPart {
            content: String::new(),
            start: 0.0,
            end: 0.0,
        }));
    }

    result.extend(attachments);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::schema::CommentOrigin;
    use serde_json::json;

    fn meta(val: Value) -> Option<Map<String, Value>> {
        val.as_object().cloned()
    }

    #[test]
    fn restores_uploaded_attachments_in_order_optimistic_data_urls_and_review_comments() {
        let message = PromptSource {
            id: "msg_1".to_string(),
            text: "model text".to_string(),
            metadata: meta(json!({
                "displayText": "visible text",
                "comments": [
                    {
                        "path": "src/app.ts",
                        "comment": "check this",
                        "selection": { "startLine": 2, "startChar": 0, "endLine": 2, "endChar": 4 },
                        "origin": "review",
                    }
                ]
            })),
            files: vec![
                PromptAttachment {
                    data: Some("AAA".to_string()),
                    uri: None,
                    mime: "image/png".to_string(),
                    source: PromptAttachmentSource::Inline,
                    name: Some("a.png".to_string()),
                    description: None,
                    mention: None,
                },
                PromptAttachment {
                    data: Some("BBB".to_string()),
                    uri: None,
                    mime: "application/pdf".to_string(),
                    source: PromptAttachmentSource::Inline,
                    name: Some("b.pdf".to_string()),
                    description: None,
                    mention: None,
                },
                PromptAttachment {
                    data: Some(String::new()),
                    uri: None,
                    mime: "image/png".to_string(),
                    source: PromptAttachmentSource::Uri {
                        uri: "data:image/png;base64,CCC".to_string(),
                    },
                    name: Some("c.png".to_string()),
                    description: None,
                    mention: None,
                },
            ],
            ..Default::default()
        };

        assert_eq!(
            extract_prompt_from_message(&message, None),
            vec![
                ContentPart::Text(TextPart {
                    content: "visible text".to_string(),
                    start: 0.0,
                    end: 12.0,
                }),
                ContentPart::Image(ImageAttachmentPart {
                    id: "msg_1:file:0".to_string(),
                    filename: "a.png".to_string(),
                    source_path: None,
                    mime: "image/png".to_string(),
                    blob: ImageBlob {
                        id: "data:image/png;base64,AAA".to_string(),
                        url: "data:image/png;base64,AAA".to_string(),
                    },
                }),
                ContentPart::Image(ImageAttachmentPart {
                    id: "msg_1:file:1".to_string(),
                    filename: "b.pdf".to_string(),
                    source_path: None,
                    mime: "application/pdf".to_string(),
                    blob: ImageBlob {
                        id: "data:application/pdf;base64,BBB".to_string(),
                        url: "data:application/pdf;base64,BBB".to_string(),
                    },
                }),
                ContentPart::Image(ImageAttachmentPart {
                    id: "msg_1:file:2".to_string(),
                    filename: "c.png".to_string(),
                    source_path: None,
                    mime: "image/png".to_string(),
                    blob: ImageBlob {
                        id: "data:image/png;base64,CCC".to_string(),
                        url: "data:image/png;base64,CCC".to_string(),
                    },
                }),
            ]
        );

        let ctx = extract_prompt_context(&message, None);
        assert!(ctx.files.is_empty());
        assert_eq!(ctx.comments.len(), 1);
        match &ctx.comments[0] {
            ContextItem::File(f) => {
                assert_eq!(f.path, "src/app.ts");
                assert_eq!(f.comment.as_deref(), Some("check this"));
                assert_eq!(f.comment_origin, Some(CommentOrigin::Review));
            }
            _ => panic!("expected file comment"),
        }
    }

    #[test]
    fn restores_an_opted_in_media_reference_without_pretending_it_is_a_browser_url() {
        let uri = format!("media:{}", "a".repeat(64));
        let prompt = extract_prompt_from_message(
            &PromptSource {
                id: "msg_media".to_string(),
                text: "see image".to_string(),
                files: vec![PromptAttachment {
                    data: None,
                    uri: Some(uri.clone()),
                    mime: "image/png".to_string(),
                    source: PromptAttachmentSource::Inline,
                    name: Some("capture.png".to_string()),
                    description: None,
                    mention: None,
                }],
                ..Default::default()
            },
            None,
        );

        assert_eq!(prompt.len(), 2);
        assert!(matches!(&prompt[0], ContentPart::Text(t) if t.content == "see image"));
        assert!(matches!(
            &prompt[1],
            ContentPart::Image(img)
                if img.filename == "capture.png"
                && img.mime == "image/png"
                && img.blob.id == uri
                && img.blob.url.is_empty()
        ));
    }

    #[test]
    fn keeps_the_directory_of_a_file_mention_without_an_at_sign() {
        let message = PromptSource {
            id: "msg_1".to_string(),
            text: "inspect src/client.ts".to_string(),
            files: vec![PromptAttachment {
                data: Some(String::new()),
                uri: None,
                mime: "text/plain".to_string(),
                source: PromptAttachmentSource::Uri {
                    uri: "file:///repo/src/client.ts".to_string(),
                },
                name: Some("client.ts".to_string()),
                description: None,
                mention: Some(MentionSpan {
                    text: "src/client.ts".to_string(),
                    start: 8.0,
                    end: 21.0,
                }),
            }],
            ..Default::default()
        };

        let prompt = extract_prompt_from_message(&message, None);
        assert!(matches!(&prompt[0], ContentPart::Text(t) if t.content == "inspect "));
        assert!(matches!(
            &prompt[1],
            ContentPart::File(f) if f.content == "src/client.ts" && f.path == "src/client.ts"
        ));
    }

    #[test]
    fn uses_model_text_when_presentation_metadata_is_incomplete() {
        let message = PromptSource {
            id: "msg_1".to_string(),
            text: "model text".to_string(),
            metadata: meta(json!({ "displayText": "partial display text" })),
            ..Default::default()
        };

        let prompt = extract_prompt_from_message(&message, None);
        assert!(matches!(&prompt[0], ContentPart::Text(t) if t.content == "model text"));
    }

    #[test]
    fn restores_every_input_another_client_sent_without_duplicating_review_comment_files() {
        let message = PromptSource {
            id: "msg_1".to_string(),
            text: "model text".to_string(),
            metadata: meta(json!({
                "displayText": "日本 @main.ts",
                "comments": [
                    {
                        "path": "/repo/app.ts",
                        "comment": "check this",
                        "selection": { "startLine": 2, "startChar": 0, "endLine": 2, "endChar": 0 },
                    }
                ],
                "attachments": [{ "name": "report.zip", "mime": "application/zip", "path": "/repo/report.zip" }],
            })),
            files: vec![
                PromptAttachment {
                    data: Some(String::new()),
                    uri: None,
                    mime: "text/plain".to_string(),
                    source: PromptAttachmentSource::Uri {
                        uri: "file:///repo/main.ts".to_string(),
                    },
                    name: Some("main.ts".to_string()),
                    description: None,
                    mention: Some(MentionSpan {
                        text: "@main.ts".to_string(),
                        start: 5.0,
                        end: 13.0,
                    }),
                },
                PromptAttachment {
                    data: Some("aGk=".to_string()),
                    uri: None,
                    mime: "text/plain".to_string(),
                    source: PromptAttachmentSource::Uri {
                        uri: "file:///repo/app.ts?start=2&end=2".to_string(),
                    },
                    name: Some("app.ts".to_string()),
                    description: None,
                    mention: None,
                },
                PromptAttachment {
                    data: Some("bm90ZXM=".to_string()),
                    uri: None,
                    mime: "text/markdown".to_string(),
                    source: PromptAttachmentSource::Uri {
                        uri: "file:///repo/notes.md".to_string(),
                    },
                    name: Some("notes.md".to_string()),
                    description: Some("the failing version".to_string()),
                    mention: None,
                },
                PromptAttachment {
                    data: Some("c3JjLw==".to_string()),
                    uri: None,
                    mime: "application/x-directory".to_string(),
                    source: PromptAttachmentSource::Uri {
                        uri: "file:///repo/src".to_string(),
                    },
                    name: Some("src".to_string()),
                    description: None,
                    mention: None,
                },
                PromptAttachment {
                    data: Some(String::new()),
                    uri: None,
                    mime: "application/x-directory".to_string(),
                    source: PromptAttachmentSource::Uri {
                        uri: "file:///repo".to_string(),
                    },
                    name: Some("repo".to_string()),
                    description: None,
                    mention: None,
                },
                PromptAttachment {
                    data: Some(String::new()),
                    uri: None,
                    mime: "text/plain".to_string(),
                    source: PromptAttachmentSource::Inline,
                    name: Some("empty.txt".to_string()),
                    description: None,
                    mention: None,
                },
            ],
            agents: vec![PromptSourceAgent {
                name: "plan".to_string(),
                mention: None,
            }],
            skills: vec![PromptSourceSkill {
                id: "review".to_string(),
                name: "Review".to_string(),
                mention: None,
            }],
        };

        let prompt = extract_prompt_from_message(
            &message,
            Some(ExtractPromptOptions {
                directory: Some("/repo"),
                attachment_name: None,
            }),
        );
        assert_eq!(prompt.len(), 8);
        assert!(matches!(&prompt[0], ContentPart::Text(t) if t.content == "日本 "));
        assert!(matches!(
            &prompt[1],
            ContentPart::File(f) if f.content == "@main.ts" && f.url.as_deref() == Some("file:///repo/main.ts")
        ));
        assert!(matches!(&prompt[2], ContentPart::Text(t) if t.content == " "));
        assert!(matches!(
            &prompt[3],
            ContentPart::Agent(a) if a.content == "@plan" && a.name == "plan"
        ));
        assert!(matches!(&prompt[4], ContentPart::Text(t) if t.content == " "));
        assert!(matches!(
            &prompt[5],
            ContentPart::Skill(s) if s.content == "@review" && s.id.0 == "review"
        ));
        assert!(matches!(
            &prompt[6],
            ContentPart::Image(img)
                if img.filename == "empty.txt"
                && img.mime == "text/plain"
                && img.blob.url == "data:text/plain;base64,"
        ));
        assert!(matches!(
            &prompt[7],
            ContentPart::Path(p) if p.filename == "report.zip" && p.path == "/repo/report.zip"
        ));

        let context = extract_prompt_context(&message, Some("/repo"));
        assert_eq!(
            context.files,
            vec![
                FileContextItem {
                    path: "notes.md".to_string(),
                    selection: None,
                    comment: None,
                    comment_id: None,
                    comment_origin: None,
                    preview: None,
                    name: Some("notes.md".to_string()),
                    description: Some("the failing version".to_string()),
                },
                FileContextItem {
                    path: "src".to_string(),
                    selection: None,
                    comment: None,
                    comment_id: None,
                    comment_origin: None,
                    preview: None,
                    name: Some("src".to_string()),
                    description: None,
                },
                FileContextItem {
                    path: "/repo".to_string(),
                    selection: None,
                    comment: None,
                    comment_id: None,
                    comment_origin: None,
                    preview: None,
                    name: Some("repo".to_string()),
                    description: None,
                },
            ]
        );

        let all_entries: Vec<ContextEntry> = context
            .comments
            .iter()
            .cloned()
            .chain(context.files.iter().cloned().map(ContextItem::File))
            .map(|item| {
                let key = context_item_key(&item);
                match item {
                    ContextItem::File(f) => ContextEntry::File { item: f, key },
                    ContextItem::Note(n) => ContextEntry::Note { item: n, key },
                }
            })
            .collect();

        let empty_prompt = Vec::new();
        let resubmitted: Vec<(String, Option<String>, Option<String>)> =
            build_prompt_request(BuildPromptRequestInput {
                prompt: &empty_prompt,
                context: &all_entries,
                images: &[],
                text: "",
                session_directory: "/repo",
                existing_mentions: None,
            })
            .files
            .into_iter()
            .map(|f| (f.uri, f.name, f.description))
            .collect();

        assert_eq!(
            resubmitted,
            vec![
                (
                    "file:///repo/app.ts?start=2&end=2".to_string(),
                    Some("app.ts".to_string()),
                    None
                ),
                (
                    "file:///repo/notes.md".to_string(),
                    Some("notes.md".to_string()),
                    Some("the failing version".to_string())
                ),
                (
                    "file:///repo/src".to_string(),
                    Some("src".to_string()),
                    None
                ),
                (
                    "file:///repo".to_string(),
                    Some("repo".to_string()),
                    None
                ),
            ]
        );
    }

    #[test]
    fn restores_skill_mentions_as_structured_composer_parts() {
        let message = PromptSource {
            id: "msg_1".to_string(),
            text: "Use @review".to_string(),
            skills: vec![PromptSourceSkill {
                id: "review".to_string(),
                name: "Review".to_string(),
                mention: Some(MentionSpan {
                    text: "@review".to_string(),
                    start: 4.0,
                    end: 11.0,
                }),
            }],
            ..Default::default()
        };

        let prompt = extract_prompt_from_message(&message, None);
        assert!(matches!(&prompt[0], ContentPart::Text(t) if t.content == "Use "));
        assert!(matches!(
            &prompt[1],
            ContentPart::Skill(s)
                if s.id.0 == "review" && s.name.0 == "Review" && s.content == "@review"
        ));
    }
}
