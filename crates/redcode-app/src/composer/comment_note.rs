//! 1:1 port of `packages/app/src/composer/comment-note.ts`.

use crate::composer::schema::{
    CommentOrigin, ContextItem, FileContextItem, LegacyBrowserNote, NoteComment, NoteContextItem,
    durable_note,
};
use crate::runtime::persistence::schema::{array, de_optional_lossy};
use crate::runtime::persistence::uuid::uuid;
use crate::workspaces::files::types::FileSelection;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::sync::LazyLock;

static COMMENT_NOTE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^The user made the following comment regarding (this file|line (\d+)|lines (\d+) through (\d+)) of (.+?): ([\s\S]+)$",
    )
    .unwrap()
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PromptFileComment {
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    pub path: String,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub selection: Option<FileSelection>,
    pub comment: String,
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
    pub origin: Option<CommentOrigin>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum PromptComment {
    Note(NoteComment),
    File(PromptFileComment),
}

impl PromptComment {
    pub fn decode(value: &Value) -> Option<Self> {
        if value.get("type").and_then(Value::as_str) == Some("note") {
            return serde_json::from_value::<NoteComment>(value.clone())
                .ok()
                .map(Self::Note);
        }
        if value.get("type").and_then(Value::as_str) == Some("browser") {
            return LegacyBrowserNote::decode(value).map(Self::Note);
        }
        let kind_ok = match value.get("type") {
            None => true,
            Some(Value::String(s)) if s == "file" => true,
            _ => false,
        };
        if !kind_ok {
            return None;
        }
        serde_json::from_value::<PromptFileComment>(value.clone())
            .ok()
            .map(Self::File)
    }
}

/// An attachment the model receives as a path on the server rather than inline bytes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptAttachmentReference {
    pub name: String,
    pub mime: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PromptPresentation {
    pub display_text: String,
    pub attachments: Vec<PromptAttachmentReference>,
    pub comments: Vec<PromptComment>,
}

pub fn read_prompt_presentation(metadata: Option<&Map<String, Value>>) -> Option<PromptPresentation> {
    let meta = metadata?;
    let display_text = meta.get("displayText")?.as_str()?.to_string();
    let raw_comments = meta.get("comments")?.as_array()?;
    let attachments = array(meta.get("attachments"), |v| {
        serde_json::from_value::<PromptAttachmentReference>(v.clone()).ok()
    });
    let comments = raw_comments
        .iter()
        .filter_map(PromptComment::decode)
        .collect();
    Some(PromptPresentation {
        display_text,
        attachments,
        comments,
    })
}

pub fn format_attachment_reference(input: &PromptAttachmentReference) -> String {
    format!("Attached file: `{}`", input.path)
}

/// A note reads with its live subject while it stays in the app process that attached it.
pub fn format_note_comment(input: &NoteComment) -> String {
    let subject = input
        .live
        .as_ref()
        .map(|l| l.subject.as_str())
        .unwrap_or(input.subject.as_str());
    format!(
        "The user made the following comment regarding {subject}: {}",
        input.comment
    )
}

/// Restores a sent comment to the composer, for example after a revert or fork.
pub fn comment_context_item(comment: &PromptComment) -> ContextItem {
    match comment {
        PromptComment::Note(note) => {
            let durable = durable_note(note);
            ContextItem::Note(NoteContextItem {
                origin: durable.origin,
                label: durable.label,
                icon: durable.icon,
                subject: durable.subject,
                href: durable.href,
                live: None,
                comment: durable.comment,
                comment_id: uuid(),
            })
        }
        PromptComment::File(file) => ContextItem::File(FileContextItem {
            path: file.path.clone(),
            selection: file.selection,
            comment: Some(file.comment.clone()),
            comment_id: None,
            comment_origin: file.origin,
            preview: file.preview.clone(),
            name: None,
            description: None,
        }),
    }
}

fn format_js_number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

pub fn format_comment_note(path: &str, selection: Option<FileSelection>, comment: &str) -> String {
    let range = match selection {
        Some(sel) => {
            let start = sel.start_line.min(sel.end_line);
            let end = sel.start_line.max(sel.end_line);
            if start == end {
                format!("line {}", format_js_number(start))
            } else {
                format!(
                    "lines {} through {}",
                    format_js_number(start),
                    format_js_number(end)
                )
            }
        }
        None => "this file".to_string(),
    };
    format!("The user made the following comment regarding {range} of {path}: {comment}")
}

pub fn parse_comment_note(text: &str) -> Option<PromptFileComment> {
    let caps = COMMENT_NOTE_RE.captures(text)?;
    let start = caps
        .get(2)
        .or_else(|| caps.get(3))
        .and_then(|m| m.as_str().parse::<f64>().ok());
    let end = caps
        .get(2)
        .or_else(|| caps.get(4))
        .and_then(|m| m.as_str().parse::<f64>().ok());
    let selection = match (start, end) {
        (Some(start_line), Some(end_line)) => Some(FileSelection {
            start_line,
            start_char: 0.0,
            end_line,
            end_char: 0.0,
        }),
        _ => None,
    };
    Some(PromptFileComment {
        kind: None,
        path: caps[5].to_string(),
        selection,
        comment: caps[6].to_string(),
        preview: None,
        origin: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::schema::LiveNote;
    use serde_json::json;

    #[test]
    fn read_from_message_metadata_beside_file_comments_and_skip_malformed_entries() {
        let durable = json!({
            "type": "note",
            "origin": "example",
            "label": "button#save",
            "icon": "select-element",
            "subject": r#"the "button#save" element"#,
            "href": "tab_00000000-0000-4000-8000-000000000000",
            "comment": "Rename this"
        });
        let mut note = durable.clone();
        note["live"] = json!({ "subject": r#"the "button#save" element (browser ref @e42)"# });

        let mut bad_note = note.clone();
        bad_note["label"] = json!(42);

        let browser = json!({
            "type": "browser",
            "tabID": "tab_00000000-0000-4000-8000-000000000000",
            "url": "http://localhost:5173/settings",
            "title": "Settings",
            "element": {
                "ref": "e42",
                "selector": "#settings > button.primary",
                "label": "button.primary",
                "role": "button",
                "name": "Save",
                "text": "Save"
            },
            "comment": "Match @src/button.css"
        });
        let mut bad_browser = browser.clone();
        bad_browser["element"] = json!({ "label": "button" });

        let meta = json!({
            "displayText": "hi",
            "comments": [
                note,
                bad_note,
                browser,
                bad_browser,
                { "path": "src/app.ts", "comment": "Keep" }
            ]
        });

        let value = read_prompt_presentation(meta.as_object()).unwrap();
        assert_eq!(value.comments.len(), 3);
        assert_eq!(
            value.comments[0],
            PromptComment::Note(NoteComment {
                origin: "example".to_string(),
                label: "button#save".to_string(),
                icon: "select-element".to_string(),
                subject: r#"the "button#save" element"#.to_string(),
                href: Some("tab_00000000-0000-4000-8000-000000000000".to_string()),
                live: Some(LiveNote {
                    subject: r#"the "button#save" element (browser ref @e42)"#.to_string(),
                    href: None,
                }),
                comment: "Rename this".to_string(),
            })
        );
        assert_eq!(
            value.comments[1],
            PromptComment::Note(NoteComment {
                origin: "browser".to_string(),
                label: "button.primary".to_string(),
                icon: "select-element".to_string(),
                subject: r##"the "button.primary" element in browser tab tab_00000000-0000-4000-8000-000000000000 at http://localhost:5173/settings (role button; accessible name "Save"; selector "#settings > button.primary")"##.to_string(),
                href: Some("tab_00000000-0000-4000-8000-000000000000".to_string()),
                live: None,
                comment: "Match @src/button.css".to_string(),
            })
        );
        assert_eq!(
            value.comments[2],
            PromptComment::File(PromptFileComment {
                kind: None,
                path: "src/app.ts".to_string(),
                selection: None,
                comment: "Keep".to_string(),
                preview: None,
                origin: None,
            })
        );
    }

    #[test]
    fn notes_return_to_composer_without_their_live_part_and_round_trip_comment_notes() {
        let note = PromptComment::Note(NoteComment {
            origin: "example".to_string(),
            label: "button#save".to_string(),
            icon: "select-element".to_string(),
            subject: r#"the "button#save" element"#.to_string(),
            href: Some("tab_1".to_string()),
            live: Some(LiveNote {
                subject: "live".to_string(),
                href: None,
            }),
            comment: "Rename this".to_string(),
        });
        match comment_context_item(&note) {
            ContextItem::Note(item) => {
                assert_eq!(item.live, None);
                assert!(!item.comment_id.is_empty());
                assert_eq!(item.origin, "example");
            }
            _ => panic!("expected note context item"),
        }

        let formatted = format_comment_note(
            "src/app.ts",
            Some(FileSelection {
                start_line: 10.0,
                start_char: 0.0,
                end_line: 12.0,
                end_char: 0.0,
            }),
            "check bounds",
        );
        let parsed = parse_comment_note(&formatted).unwrap();
        assert_eq!(parsed.path, "src/app.ts");
        assert_eq!(parsed.selection.unwrap().start_line, 10.0);
        assert_eq!(parsed.selection.unwrap().end_line, 12.0);
        assert_eq!(parsed.comment, "check bounds");
    }
}
