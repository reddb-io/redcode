//! 1:1 port of `packages/app/src/composer/request.ts`.

use crate::composer::comment_note::{
    PromptAttachmentReference, PromptComment, PromptFileComment, format_attachment_reference,
    format_comment_note, format_note_comment,
};
use crate::composer::schema::{
    ContentPart, ContextEntry, ContextItem, NoteComment, NoteContextItem, Prompt,
};
use crate::schema::skill;
use crate::util::path::{encode_file_path, get_filename};
use crate::workspaces::files::types::FileSelection;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::LazyLock;

static WINDOWS_DRIVE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z]:(?:[\\/]|$)").unwrap());
static MENTION_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?:^|[\s(\[{"'])@(\S+)"#).unwrap());
static TRAILING_PUNCT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"[.,!?;:)\]"']+$"#).unwrap());

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MentionSpan {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PromptRequestFile {
    pub uri: String,
    pub mime: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mention: Option<MentionSpan>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PromptRequestAgent {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mention: Option<MentionSpan>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PromptRequestSkill {
    pub id: skill::ID,
    pub name: skill::Name,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mention: Option<MentionSpan>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PromptRequest {
    pub text: String,
    pub display_text: String,
    pub files: Vec<PromptRequestFile>,
    pub agents: Vec<PromptRequestAgent>,
    pub skills: Vec<PromptRequestSkill>,
    pub comments: Vec<PromptComment>,
    pub attachments: Vec<PromptAttachmentReference>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineImageInput {
    pub id: String,
    pub filename: String,
    pub source_path: Option<String>,
    pub mime: String,
    pub data_url: String,
}

pub struct BuildPromptRequestInput<'a> {
    pub prompt: &'a Prompt,
    pub context: &'a [ContextEntry],
    pub images: &'a [InlineImageInput],
    pub text: &'a str,
    pub session_directory: &'a str,
    /// Comment mentions that resolve to existing files. Other `@words` remain plain text.
    pub existing_mentions: Option<&'a HashSet<String>>,
}

fn absolute(directory: &str, path: &str) -> String {
    if path.starts_with('/')
        || WINDOWS_DRIVE_RE.is_match(path)
        || path.starts_with("\\\\")
        || path.starts_with("//")
    {
        return path.to_string();
    }
    let dir = directory.trim_end_matches(['\\', '/']);
    format!("{dir}/{path}")
}

fn format_js_number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

fn file_query(selection: Option<FileSelection>) -> String {
    match selection {
        Some(sel) => format!(
            "?start={}&end={}",
            format_js_number(sel.start_line),
            format_js_number(sel.end_line)
        ),
        None => String::new(),
    }
}

fn parse_comment_mentions(comment: &str) -> Vec<String> {
    MENTION_RE
        .captures_iter(comment)
        .filter_map(|cap| {
            let raw = cap.get(1)?.as_str();
            let cleaned = TRAILING_PUNCT_RE.replace(raw, "");
            if cleaned.is_empty() {
                None
            } else {
                Some(cleaned.into_owned())
            }
        })
        .collect()
}

/// Paths named with `@` inside comments, before checking whether they exist.
pub fn comment_mentions(context: &[ContextItem]) -> Vec<String> {
    context
        .iter()
        .flat_map(|item| match item {
            ContextItem::File(f) => f
                .comment
                .as_deref()
                .map(parse_comment_mentions)
                .unwrap_or_default(),
            ContextItem::Note(n) => {
                if n.comment.is_empty() {
                    Vec::new()
                } else {
                    parse_comment_mentions(&n.comment)
                }
            }
        })
        .collect()
}

/// The sent form of a note: its optional link and live subject travel only when present.
pub fn note_comment(item: &NoteContextItem, comment: &str) -> NoteComment {
    NoteComment {
        origin: item.origin.clone(),
        label: item.label.clone(),
        icon: item.icon.clone(),
        subject: item.subject.clone(),
        href: item.href.as_ref().filter(|s| !s.is_empty()).cloned(),
        live: item.live.clone(),
        comment: comment.to_string(),
    }
}

pub fn build_prompt_request(input: BuildPromptRequestInput<'_>) -> PromptRequest {
    let skills: Vec<PromptRequestSkill> = input
        .prompt
        .iter()
        .filter_map(|part| match part {
            ContentPart::Skill(att) => Some(PromptRequestSkill {
                id: att.id.clone(),
                name: att.name.clone(),
                mention: Some(MentionSpan {
                    start: att.start,
                    end: att.end,
                    text: att.content.clone(),
                }),
            }),
            _ => None,
        })
        .collect();

    let mut files: Vec<PromptRequestFile> = input
        .prompt
        .iter()
        .filter_map(|part| match part {
            ContentPart::File(att) => {
                let path = absolute(input.session_directory, &att.path);
                let uri = att.url.clone().unwrap_or_else(|| {
                    format!(
                        "file://{}{}",
                        encode_file_path(&path),
                        file_query(att.selection)
                    )
                });
                Some(PromptRequestFile {
                    uri,
                    mime: att.mime.clone().unwrap_or_else(|| "text/plain".to_string()),
                    name: Some(
                        att.filename
                            .clone()
                            .unwrap_or_else(|| get_filename(Some(&att.path))),
                    ),
                    description: att.description.clone(),
                    mention: Some(MentionSpan {
                        start: att.start,
                        end: att.end,
                        text: att.content.clone(),
                    }),
                })
            }
            _ => None,
        })
        .collect();

    let agents: Vec<PromptRequestAgent> = input
        .prompt
        .iter()
        .filter_map(|part| match part {
            ContentPart::Agent(att) => Some(PromptRequestAgent {
                name: att.name.clone(),
                mention: Some(MentionSpan {
                    start: att.start,
                    end: att.end,
                    text: att.content.clone(),
                }),
            }),
            _ => None,
        })
        .collect();

    let mut used: HashSet<String> = files.iter().map(|f| f.uri.clone()).collect();
    let mut comments: Vec<PromptComment> = Vec::new();
    let mut context_files: Vec<PromptRequestFile> = Vec::new();

    let push_mentioned =
        |comment: &str, used: &mut HashSet<String>, out: &mut Vec<PromptRequestFile>| {
            for path in parse_comment_mentions(comment) {
                if let Some(existing) = input.existing_mentions
                    && !existing.contains(&path)
                {
                    continue;
                }
                let uri = format!(
                    "file://{}",
                    encode_file_path(&absolute(input.session_directory, &path))
                );
                if used.contains(&uri) {
                    continue;
                }
                used.insert(uri.clone());
                out.push(PromptRequestFile {
                    uri,
                    mime: "text/plain".to_string(),
                    name: Some(get_filename(Some(&path))),
                    description: None,
                    mention: None,
                });
            }
        };

    for entry in input.context {
        match entry {
            ContextEntry::Note { item, .. } => {
                let comment = item.comment.trim();
                if comment.is_empty() {
                    continue;
                }
                comments.push(PromptComment::Note(note_comment(item, comment)));
                push_mentioned(comment, &mut used, &mut context_files);
            }
            ContextEntry::File { item, .. } => {
                let path = absolute(input.session_directory, &item.path);
                let uri = format!(
                    "file://{}{}",
                    encode_file_path(&path),
                    file_query(item.selection)
                );
                let comment = item
                    .comment
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty());

                if comment.is_none() && used.contains(&uri) {
                    continue;
                }
                used.insert(uri.clone());

                context_files.push(PromptRequestFile {
                    uri,
                    mime: "text/plain".to_string(),
                    name: Some(
                        item.name
                            .clone()
                            .unwrap_or_else(|| get_filename(Some(&item.path))),
                    ),
                    description: item.description.clone(),
                    mention: None,
                });

                if let Some(comment_text) = comment {
                    comments.push(PromptComment::File(PromptFileComment {
                        kind: None,
                        path: item.path.clone(),
                        selection: item.selection,
                        comment: comment_text.to_string(),
                        preview: item.preview.clone(),
                        origin: item.comment_origin,
                    }));
                    push_mentioned(comment_text, &mut used, &mut context_files);
                }
            }
        }
    }

    let inline_files: Vec<PromptRequestFile> = input
        .images
        .iter()
        .map(|att| PromptRequestFile {
            uri: att.data_url.clone(),
            mime: att.mime.clone(),
            name: Some(
                att.source_path
                    .clone()
                    .unwrap_or_else(|| att.filename.clone()),
            ),
            description: None,
            mention: None,
        })
        .collect();

    let attachments: Vec<PromptAttachmentReference> = input
        .prompt
        .iter()
        .filter_map(|part| match part {
            ContentPart::Path(part) => Some(PromptAttachmentReference {
                name: part.filename.clone(),
                mime: part.mime.clone(),
                path: part.path.clone(),
            }),
            _ => None,
        })
        .collect();

    let mut lines = Vec::new();
    if !input.text.trim().is_empty() {
        lines.push(input.text.to_string());
    }
    for att in &attachments {
        lines.push(format_attachment_reference(att));
    }
    for comment in &comments {
        match comment {
            PromptComment::Note(n) => lines.push(format_note_comment(n)),
            PromptComment::File(f) => {
                lines.push(format_comment_note(&f.path, f.selection, &f.comment));
            }
        }
    }

    files.extend(context_files);
    files.extend(inline_files);

    PromptRequest {
        text: lines.join("\n"),
        display_text: input.text.to_string(),
        files,
        agents,
        skills,
        comments,
        attachments,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::schema::{
        AgentPart, FileAttachmentPart, FileContextItem, LiveNote, SkillPart, TextPart,
    };

    fn inline(filename: &str, mime: &str, source_path: Option<&str>) -> InlineImageInput {
        InlineImageInput {
            id: format!("img_{filename}"),
            filename: filename.to_string(),
            source_path: source_path.map(str::to_string),
            mime: mime.to_string(),
            data_url: format!("data:{mime};base64,AAA"),
        }
    }

    #[test]
    fn builds_text_files_and_agents_from_prompt() {
        let prompt = vec![
            ContentPart::Text(TextPart {
                content: "hello".to_string(),
                start: 0.0,
                end: 5.0,
            }),
            ContentPart::File(Box::new(FileAttachmentPart {
                content: "@src/foo.ts".to_string(),
                start: 5.0,
                end: 16.0,
                path: "src/foo.ts".to_string(),
                selection: Some(FileSelection {
                    start_line: 4.0,
                    start_char: 1.0,
                    end_line: 6.0,
                    end_char: 1.0,
                }),
                mime: None,
                filename: None,
                description: None,
                url: None,
                source: None,
            })),
            ContentPart::Agent(AgentPart {
                content: "@planner".to_string(),
                start: 16.0,
                end: 24.0,
                name: "planner".to_string(),
            }),
        ];
        let context = vec![ContextEntry::File {
            item: FileContextItem {
                path: "src/bar.ts".to_string(),
                selection: None,
                comment: Some("check this".to_string()),
                comment_id: None,
                comment_origin: None,
                preview: None,
                name: None,
                description: None,
            },
            key: "ctx:1".to_string(),
        }];
        let images = vec![
            inline("a.png", "image/png", None),
            inline("b.pdf", "application/pdf", Some("C:\\x\\b.pdf")),
        ];

        let result = build_prompt_request(BuildPromptRequestInput {
            prompt: &prompt,
            context: &context,
            images: &images,
            text: "hello @src/foo.ts @planner",
            session_directory: "/repo",
            existing_mentions: None,
        });

        assert!(result.text.contains("hello @src/foo.ts @planner"));
        assert!(result.text.contains("check this"));
        assert_eq!(result.display_text, "hello @src/foo.ts @planner");
        assert_eq!(result.agents.len(), 1);
        assert_eq!(
            result.agents[0],
            PromptRequestAgent {
                name: "planner".to_string(),
                mention: Some(MentionSpan {
                    start: 16.0,
                    end: 24.0,
                    text: "@planner".to_string(),
                }),
            }
        );
        assert_eq!(
            result.files,
            vec![
                PromptRequestFile {
                    uri: "file:///repo/src/foo.ts?start=4&end=6".to_string(),
                    mime: "text/plain".to_string(),
                    name: Some("foo.ts".to_string()),
                    description: None,
                    mention: Some(MentionSpan {
                        start: 5.0,
                        end: 16.0,
                        text: "@src/foo.ts".to_string(),
                    }),
                },
                PromptRequestFile {
                    uri: "file:///repo/src/bar.ts".to_string(),
                    mime: "text/plain".to_string(),
                    name: Some("bar.ts".to_string()),
                    description: None,
                    mention: None,
                },
                PromptRequestFile {
                    uri: "data:image/png;base64,AAA".to_string(),
                    mime: "image/png".to_string(),
                    name: Some("a.png".to_string()),
                    description: None,
                    mention: None,
                },
                PromptRequestFile {
                    uri: "data:application/pdf;base64,AAA".to_string(),
                    mime: "application/pdf".to_string(),
                    name: Some("C:\\x\\b.pdf".to_string()),
                    description: None,
                    mention: None,
                },
            ]
        );
    }

    #[test]
    fn preserves_reference_aliases_as_directory_files() {
        let prompt = vec![ContentPart::File(Box::new(FileAttachmentPart {
            path: "/repo/../docs".to_string(),
            content: "@docs".to_string(),
            start: 0.0,
            end: 5.0,
            mime: Some("application/x-directory".to_string()),
            filename: Some("docs".to_string()),
            selection: None,
            description: None,
            url: None,
            source: None,
        }))];
        let result = build_prompt_request(BuildPromptRequestInput {
            prompt: &prompt,
            context: &[],
            images: &[],
            text: "@docs",
            session_directory: "/repo/app",
            existing_mentions: None,
        });
        assert_eq!(
            result.files[0],
            PromptRequestFile {
                uri: "file:///repo/../docs".to_string(),
                mime: "application/x-directory".to_string(),
                name: Some("docs".to_string()),
                description: None,
                mention: Some(MentionSpan {
                    start: 0.0,
                    end: 5.0,
                    text: "@docs".to_string(),
                }),
            }
        );
    }

    #[test]
    fn deduplicates_context_files_and_adds_files_for_at_mentions_inside_comment_text() {
        let prompt = vec![ContentPart::File(Box::new(FileAttachmentPart {
            path: "src/foo.ts".to_string(),
            content: "@src/foo.ts".to_string(),
            start: 0.0,
            end: 11.0,
            selection: None,
            mime: None,
            filename: None,
            description: None,
            url: None,
            source: None,
        }))];
        let context = vec![
            ContextEntry::File {
                item: FileContextItem {
                    path: "src/foo.ts".to_string(),
                    selection: None,
                    comment: None,
                    comment_id: None,
                    comment_origin: None,
                    preview: None,
                    name: None,
                    description: None,
                },
                key: "ctx:dup".to_string(),
            },
            ContextEntry::File {
                item: FileContextItem {
                    path: "src/foo.ts".to_string(),
                    selection: None,
                    comment: Some("focus here".to_string()),
                    comment_id: None,
                    comment_origin: None,
                    preview: None,
                    name: None,
                    description: None,
                },
                key: "ctx:comment".to_string(),
            },
            ContextEntry::File {
                item: FileContextItem {
                    path: "src/review.ts".to_string(),
                    selection: None,
                    comment: Some("Compare with @src/shared.ts and @src/review.ts.".to_string()),
                    comment_id: None,
                    comment_origin: None,
                    preview: None,
                    name: None,
                    description: None,
                },
                key: "ctx:comment-mention".to_string(),
            },
        ];

        let result = build_prompt_request(BuildPromptRequestInput {
            prompt: &prompt,
            context: &context,
            images: &[],
            text: "@src/foo.ts",
            session_directory: "/repo",
            existing_mentions: None,
        });
        let uris: Vec<&str> = result.files.iter().map(|f| f.uri.as_str()).collect();
        assert_eq!(
            uris,
            vec![
                "file:///repo/src/foo.ts",
                "file:///repo/src/foo.ts",
                "file:///repo/src/review.ts",
                "file:///repo/src/shared.ts",
            ]
        );
        assert!(result.text.contains("focus here"));
    }

    #[test]
    fn sends_extension_note_with_live_subject_and_attaches_only_existing_mentions() {
        let note_item = NoteContextItem {
            origin: "example".to_string(),
            label: "button.primary".to_string(),
            icon: "select-element".to_string(),
            subject: r##"the "button.primary" element in browser tab tab_00000000-0000-4000-8000-000000000000 at http://localhost:5173/settings (role button; accessible name "Save"; selector "#settings > button.primary")"##.to_string(),
            href: Some("tab_00000000-0000-4000-8000-000000000000".to_string()),
            live: Some(LiveNote {
                subject: r##"the "button.primary" element in browser tab tab_00000000-0000-4000-8000-000000000000 at http://localhost:5173/settings (role button; accessible name "Save"; selector "#settings > button.primary"; browser ref @e42, usable as ref in any browser tool including browser.evaluate until the page navigates)"##.to_string(),
                href: Some("tab_00000000-0000-4000-8000-000000000000#e42".to_string()),
            }),
            comment: "Match @src/button.css and notify @here".to_string(),
            comment_id: "1".to_string(),
        };
        let prompt = vec![ContentPart::Text(TextPart {
            content: "tidy up".to_string(),
            start: 0.0,
            end: 7.0,
        })];
        let context = vec![ContextEntry::Note {
            item: note_item.clone(),
            key: "note:example:c=1".to_string(),
        }];
        let mut existing = HashSet::new();
        existing.insert("src/button.css".to_string());

        let result = build_prompt_request(BuildPromptRequestInput {
            prompt: &prompt,
            context: &context,
            images: &[],
            text: "tidy up",
            session_directory: "/repo",
            existing_mentions: Some(&existing),
        });

        assert_eq!(
            result.text,
            r##"tidy up
The user made the following comment regarding the "button.primary" element in browser tab tab_00000000-0000-4000-8000-000000000000 at http://localhost:5173/settings (role button; accessible name "Save"; selector "#settings > button.primary"; browser ref @e42, usable as ref in any browser tool including browser.evaluate until the page navigates): Match @src/button.css and notify @here"##
        );
        assert_eq!(
            result.files,
            vec![PromptRequestFile {
                uri: "file:///repo/src/button.css".to_string(),
                mime: "text/plain".to_string(),
                name: Some("button.css".to_string()),
                description: None,
                mention: None,
            }]
        );
    }

    #[test]
    fn keeps_skill_mentions_out_of_file_attachments() {
        let prompt = vec![ContentPart::Skill(SkillPart {
            id: skill::ID("skill-review".to_string()),
            name: skill::Name("review".to_string()),
            content: "@review".to_string(),
            start: 0.0,
            end: 7.0,
        })];
        let result = build_prompt_request(BuildPromptRequestInput {
            prompt: &prompt,
            context: &[],
            images: &[],
            text: "@review",
            session_directory: "/repo",
            existing_mentions: None,
        });
        assert!(result.files.is_empty());
        assert_eq!(
            result.skills,
            vec![PromptRequestSkill {
                id: skill::ID("skill-review".to_string()),
                name: skill::Name("review".to_string()),
                mention: Some(MentionSpan {
                    start: 0.0,
                    end: 7.0,
                    text: "@review".to_string(),
                }),
            }]
        );
    }

    #[test]
    fn resolves_windows_and_posix_paths_to_file_uris() {
        let cases = [
            ("D:\\projects\\myapp", "src\\foo.ts", None, false, "file:///D:/projects/myapp/src/foo.ts"),
            (
                "C:\\Users\\test\\Documents",
                "file#name.txt",
                None,
                false,
                "file:///C:/Users/test/Documents/file%23name.txt",
            ),
            ("/home/user/project", "src/app.ts", None, false, "file:///home/user/project/src/app.ts"),
            (
                "C:\\current\\project",
                "D:\\other\\project\\file.ts",
                None,
                false,
                "file:///D:/other/project/file.ts",
            ),
            (
                "C:\\project",
                "src\\App.tsx",
                Some(FileSelection {
                    start_line: 10.0,
                    start_char: 0.0,
                    end_line: 20.0,
                    end_char: 5.0,
                }),
                false,
                "file:///C:/project/src/App.tsx?start=10&end=20",
            ),
            (
                "C:\\projects\\myapp\\src",
                "..\\..\\shared\\util.ts",
                None,
                false,
                "file:///C:/projects/myapp/src/../../shared/util.ts",
            ),
            (
                "D:\\workspace\\app",
                "src\\utils\\helper.ts",
                None,
                true,
                "file:///D:/workspace/app/src/utils/helper.ts",
            ),
        ];

        for (dir, path, selection, is_context, expected_uri) in cases {
            let prompt = if is_context {
                Vec::new()
            } else {
                vec![ContentPart::File(Box::new(FileAttachmentPart {
                    path: path.to_string(),
                    content: format!("@{path}"),
                    start: 0.0,
                    end: (path.len() + 1) as f64,
                    selection,
                    mime: None,
                    filename: None,
                    description: None,
                    url: None,
                    source: None,
                }))]
            };
            let context = if is_context {
                vec![ContextEntry::File {
                    item: FileContextItem {
                        path: path.to_string(),
                        selection: None,
                        comment: None,
                        comment_id: None,
                        comment_origin: None,
                        preview: None,
                        name: None,
                        description: None,
                    },
                    key: "ctx".to_string(),
                }]
            } else {
                Vec::new()
            };
            let text = if is_context {
                String::new()
            } else {
                format!("@{path}")
            };
            let result = build_prompt_request(BuildPromptRequestInput {
                prompt: &prompt,
                context: &context,
                images: &[],
                text: &text,
                session_directory: dir,
                existing_mentions: None,
            });
            let uris: Vec<&str> = result.files.iter().map(|f| f.uri.as_str()).collect();
            assert_eq!(uris, vec![expected_uri], "failed for {path} in {dir}");
        }
    }
}
