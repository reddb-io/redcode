//! 1:1 port of `packages/app/src/composer/editor/actions.ts`.

use crate::composer::prompt_parts::{is_attachment, prompt_length};
use crate::composer::schema::{ComposerMode, ContentPart, ContextEntry, TextPart};
use crate::composer::types::{
    ComposerAgentPart, ComposerFilePart, ComposerPersistedState, ComposerPrompt, ComposerSkillPart,
};

#[derive(Clone, Debug, PartialEq)]
pub enum ComposerMention {
    File(Box<ComposerFilePart>),
    Agent(ComposerAgentPart),
    Skill(ComposerSkillPart),
}

impl ComposerMention {
    pub fn content(&self) -> &str {
        match self {
            Self::File(p) => &p.content,
            Self::Agent(p) => &p.content,
            Self::Skill(p) => &p.content,
        }
    }

    pub fn into_content_part(self) -> ContentPart {
        match self {
            Self::File(p) => ContentPart::File(p),
            Self::Agent(p) => ContentPart::Agent(p),
            Self::Skill(p) => ContentPart::Skill(p),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MentionRange {
    pub start: usize,
    pub end: usize,
}

/// Abstract state store backing `ComposerEditorActions`, matching TS `ComposerStateStore`.
pub trait ComposerStateStore {
    fn state(&self) -> &ComposerPersistedState;
    fn update(&mut self, f: impl FnOnce(&mut ComposerPersistedState));
}

impl ComposerStateStore for ComposerPersistedState {
    fn state(&self) -> &ComposerPersistedState {
        self
    }

    fn update(&mut self, f: impl FnOnce(&mut ComposerPersistedState)) {
        f(self);
    }
}

pub type ComposerStateStoreInput = ComposerPersistedState;

pub struct ComposerEditorActions<S: ComposerStateStore = ComposerPersistedState> {
    store: S,
}

pub fn create_composer_editor_actions<S: ComposerStateStore>(
    input: S,
) -> ComposerEditorActions<S> {
    ComposerEditorActions { store: input }
}

impl<S: ComposerStateStore> ComposerEditorActions<S> {
    pub fn state(&self) -> &ComposerPersistedState {
        self.store.state()
    }

    pub fn into_inner(self) -> S {
        self.store
    }

    fn clear_retry(&mut self) {
        if self.store.state().retry.is_some() {
            self.store.update(|s| s.retry = None);
        }
    }

    pub fn set_prompt(&mut self, prompt: ComposerPrompt, cursor: Option<usize>) {
        self.store.update(|s| {
            s.prompt = prompt;
            if let Some(c) = cursor {
                s.cursor = Some(c as f64);
            }
            s.retry = None;
        });
    }

    pub fn set_cursor(&mut self, cursor: usize) {
        let next = cursor as f64;
        if self.store.state().cursor == Some(next) {
            return;
        }
        self.store.update(|s| s.cursor = Some(next));
    }

    pub fn set_mode(&mut self, mode: ComposerMode) {
        if self.store.state().mode == Some(mode) && self.store.state().retry.is_none() {
            return;
        }
        self.store.update(|s| {
            s.mode = Some(mode);
            s.retry = None;
        });
    }

    pub fn set_text(&mut self, content: &str) {
        let len = utf16_len(content);
        self.store.update(|s| {
            let mut next = Vec::with_capacity(1 + s.prompt.len());
            next.push(ContentPart::Text(TextPart {
                content: content.to_string(),
                start: 0.0,
                end: len as f64,
            }));
            for part in &s.prompt {
                if is_attachment(part) {
                    next.push(part.clone());
                }
            }
            s.prompt = next;
            s.cursor = Some(len as f64);
            s.retry = None;
        });
    }

    pub fn add_text(&mut self, content: &str) {
        let cursor = self
            .store
            .state()
            .cursor
            .map(|c| c.max(0.0) as usize)
            .unwrap_or_else(|| prompt_length(&self.store.state().prompt));
        let delta = utf16_len(content);
        self.store.update(|s| {
            s.prompt = insert_text(&s.prompt, cursor, content);
            s.cursor = Some((cursor + delta) as f64);
            s.retry = None;
        });
    }

    /// Removes `content` only when it occurs immediately before the cursor, preserving mentions and later text.
    pub fn remove_text_before(&mut self, content: &str) {
        let cursor = self
            .store
            .state()
            .cursor
            .map(|c| c.max(0.0) as usize)
            .unwrap_or_else(|| prompt_length(&self.store.state().prompt));
        let Some(prompt) = remove_text_before(&self.store.state().prompt, cursor, content) else {
            return;
        };
        let delta = utf16_len(content);
        self.store.update(|s| {
            s.prompt = prompt;
            s.cursor = Some(cursor.saturating_sub(delta) as f64);
            s.retry = None;
        });
    }

    pub fn remove_context(&mut self, key: &str) {
        self.store.update(|s| {
            s.context.items.retain(|item| context_entry_key(item) != key);
        });
        self.clear_retry();
    }

    pub fn add_mention(&mut self, mention: ComposerMention, range: Option<MentionRange>) {
        let text: String = self
            .store
            .state()
            .prompt
            .iter()
            .filter_map(part_content)
            .collect();
        let text_len = utf16_len(&text);

        let end = range
            .map(|r| r.end)
            .or_else(|| self.store.state().cursor.map(|c| c.max(0.0) as usize))
            .unwrap_or(text_len);

        let start = match range {
            Some(r) => r.start,
            None => {
                let prefix = utf16_slice(&text, 0, end);
                prefix
                    .rfind('@')
                    .map(|byte_idx| utf16_len(&prefix[..byte_idx]))
                    .unwrap_or(end)
            }
        };

        let mention_len = utf16_len(mention.content());
        let next_prompt = insert_mention(&self.store.state().prompt, start, end, mention);
        let next_cursor = start + mention_len + 1;
        self.store.update(|s| {
            s.prompt = next_prompt;
            s.cursor = Some(next_cursor as f64);
        });
        self.clear_retry();
    }

    pub fn remove_attachment(&mut self, id: &str) {
        self.store.update(|s| {
            s.prompt.retain(|part| match part {
                ContentPart::Image(img) => img.id != id,
                ContentPart::Path(path) => path.id != id,
                _ => true,
            });
        });
        self.clear_retry();
    }
}

fn context_entry_key(entry: &ContextEntry) -> &str {
    match entry {
        ContextEntry::File { key, .. } | ContextEntry::Note { key, .. } => key,
    }
}

fn part_content(part: &ContentPart) -> Option<&str> {
    match part {
        ContentPart::Text(p) => Some(&p.content),
        ContentPart::File(p) => Some(&p.content),
        ContentPart::Agent(p) => Some(&p.content),
        ContentPart::Skill(p) => Some(&p.content),
        ContentPart::Image(_) | ContentPart::Path(_) => None,
    }
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

fn utf16_to_byte_index(s: &str, utf16_offset: usize) -> usize {
    if utf16_offset == 0 {
        return 0;
    }
    let mut units = 0usize;
    for (byte_idx, ch) in s.char_indices() {
        if units >= utf16_offset {
            return byte_idx;
        }
        units += ch.len_utf16();
    }
    s.len()
}

fn utf16_slice(s: &str, start: usize, end: usize) -> &str {
    let start_b = utf16_to_byte_index(s, start);
    let end_b = utf16_to_byte_index(s, end);
    if start_b >= end_b {
        ""
    } else {
        &s[start_b..end_b]
    }
}

fn insert_text(prompt: &ComposerPrompt, cursor: usize, content: &str) -> ComposerPrompt {
    let mut position = 0usize;
    let mut inserted = false;
    let mut parts = Vec::with_capacity(prompt.len() + 1);

    for part in prompt {
        if is_attachment(part) {
            parts.push(part.clone());
            continue;
        }
        let start = position;
        let len = part_content(part).map(utf16_len).unwrap_or(0);
        position += len;

        if inserted {
            parts.push(part.clone());
            continue;
        }

        if let ContentPart::Text(text) = part
            && cursor >= start
            && cursor <= position
        {
            inserted = true;
            let offset = cursor - start;
            let byte_offset = utf16_to_byte_index(&text.content, offset);
            let mut next = String::with_capacity(text.content.len() + content.len());
            next.push_str(&text.content[..byte_offset]);
            next.push_str(content);
            next.push_str(&text.content[byte_offset..]);
            parts.push(ContentPart::Text(TextPart {
                content: next,
                start: text.start,
                end: text.end,
            }));
            continue;
        }

        if cursor > start {
            parts.push(part.clone());
            continue;
        }

        inserted = true;
        parts.push(ContentPart::Text(TextPart {
            content: content.to_string(),
            start: 0.0,
            end: 0.0,
        }));
        parts.push(part.clone());
    }

    if !inserted {
        parts.push(ContentPart::Text(TextPart {
            content: content.to_string(),
            start: 0.0,
            end: 0.0,
        }));
    }

    with_offsets(parts)
}

fn remove_text_before(
    prompt: &ComposerPrompt,
    cursor: usize,
    content: &str,
) -> Option<ComposerPrompt> {
    let parts = with_offsets(prompt.clone());
    let index = parts.iter().position(|item| {
        matches!(
            item,
            ContentPart::Text(t) if (cursor as f64) > t.start && (cursor as f64) <= t.end
        )
    })?;
    let ContentPart::Text(part) = &parts[index] else {
        return None;
    };
    let offset = cursor - (part.start as usize);
    let prefix = utf16_slice(&part.content, 0, offset);
    if !prefix.ends_with(content) {
        return None;
    }

    let content_u16 = utf16_len(content);
    let before = utf16_slice(&part.content, 0, offset - content_u16);
    let after_byte = utf16_to_byte_index(&part.content, offset);
    let after = &part.content[after_byte..];
    let next_content = format!("{before}{after}");
    let start = part.start;
    let end = part.end;

    let mut next_parts = parts;
    next_parts[index] = ContentPart::Text(TextPart {
        content: next_content,
        start,
        end,
    });
    Some(with_offsets(next_parts))
}

fn insert_mention(
    prompt: &ComposerPrompt,
    start: usize,
    end: usize,
    mention: ComposerMention,
) -> ComposerPrompt {
    if start == 0 && end == 0 {
        let mut next = Vec::with_capacity(prompt.len() + 2);
        next.push(mention.into_content_part());
        next.push(ContentPart::Text(TextPart {
            content: " ".to_string(),
            start: 0.0,
            end: 0.0,
        }));
        next.extend(prompt.iter().cloned());
        return with_offsets(next);
    }

    let mut position = 0usize;
    let mut parts = Vec::with_capacity(prompt.len() + 2);
    let mut mention_opt = Some(mention);

    for part in prompt {
        if is_attachment(part) {
            parts.push(part.clone());
            continue;
        }
        let part_start = position;
        let len = part_content(part).map(utf16_len).unwrap_or(0);
        position += len;

        let ContentPart::Text(text) = part else {
            parts.push(part.clone());
            continue;
        };
        if start < part_start || end > position {
            parts.push(part.clone());
            continue;
        }

        let Some(mention_val) = mention_opt.take() else {
            parts.push(part.clone());
            continue;
        };

        let before = utf16_slice(&text.content, 0, start - part_start);
        let after_byte = utf16_to_byte_index(&text.content, end - part_start);
        let after = &text.content[after_byte..];

        if !before.is_empty() {
            parts.push(ContentPart::Text(TextPart {
                content: before.to_string(),
                start: 0.0,
                end: 0.0,
            }));
        }
        parts.push(mention_val.into_content_part());
        parts.push(ContentPart::Text(TextPart {
            content: format!(" {after}"),
            start: 0.0,
            end: 0.0,
        }));
    }

    with_offsets(parts)
}

fn with_offsets(prompt: ComposerPrompt) -> ComposerPrompt {
    let mut offset = 0usize;
    prompt
        .into_iter()
        .map(|part| {
            if is_attachment(&part) {
                return part;
            }
            let len = part_content(&part).map(utf16_len).unwrap_or(0);
            let start = offset as f64;
            let end = (offset + len) as f64;
            offset += len;
            match part {
                ContentPart::Text(mut p) => {
                    p.start = start;
                    p.end = end;
                    ContentPart::Text(p)
                }
                ContentPart::File(mut p) => {
                    p.start = start;
                    p.end = end;
                    ContentPart::File(p)
                }
                ContentPart::Agent(mut p) => {
                    p.start = start;
                    p.end = end;
                    ContentPart::Agent(p)
                }
                ContentPart::Skill(mut p) => {
                    p.start = start;
                    p.end = end;
                    ContentPart::Skill(p)
                }
                other => other,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::schema::{
        ComposerContext, FileAttachmentPart, FileContextItem, ImageAttachmentPart, ImageBlob,
        PromptModel, SkillPart,
    };
    use crate::schema::skill;

    fn file_context() -> ContextEntry {
        ContextEntry::File {
            key: "file:src/index.ts".to_string(),
            item: FileContextItem {
                path: "src/index.ts".to_string(),
                selection: None,
                comment: None,
                comment_id: None,
                comment_origin: None,
                preview: None,
                name: None,
                description: None,
            },
        }
    }

    fn file_part(path: &str, content: &str, start: f64, end: f64) -> FileAttachmentPart {
        FileAttachmentPart {
            content: content.to_string(),
            start,
            end,
            path: path.to_string(),
            selection: None,
            mime: None,
            filename: None,
            description: None,
            url: None,
            source: None,
        }
    }

    fn create_prompt_store() -> ComposerEditorActions {
        create_composer_editor_actions(ComposerPersistedState {
            prompt: vec![
                ContentPart::Text(TextPart {
                    content: "old".to_string(),
                    start: 0.0,
                    end: 3.0,
                }),
                ContentPart::Image(ImageAttachmentPart {
                    id: "attachment-1".to_string(),
                    filename: "notes.txt".to_string(),
                    source_path: None,
                    mime: "text/plain".to_string(),
                    blob: ImageBlob {
                        id: "a".to_string(),
                        url: "blob:a".to_string(),
                    },
                }),
            ],
            cursor: Some(3.0),
            model: Some(PromptModel {
                provider_id: "anthropic".to_string(),
                model_id: "claude-sonnet".to_string(),
                connection: None,
                variant: Some(None),
            }),
            mode: None,
            retry: None,
            context: ComposerContext {
                items: vec![file_context()],
            },
        })
    }

    #[test]
    fn updates_prompt_text_and_cursor_together_while_preserving_attachments() {
        let mut prompt = create_prompt_store();
        prompt.set_text("updated");

        assert_eq!(
            prompt.state().prompt,
            vec![
                ContentPart::Text(TextPart {
                    content: "updated".to_string(),
                    start: 0.0,
                    end: 7.0,
                }),
                ContentPart::Image(ImageAttachmentPart {
                    id: "attachment-1".to_string(),
                    filename: "notes.txt".to_string(),
                    source_path: None,
                    mime: "text/plain".to_string(),
                    blob: ImageBlob {
                        id: "a".to_string(),
                        url: "blob:a".to_string(),
                    },
                }),
            ]
        );
        assert_eq!(prompt.state().cursor, Some(7.0));
    }

    #[test]
    fn inserts_text_without_flattening_structured_mentions() {
        let mut prompt = create_composer_editor_actions(ComposerPersistedState {
            prompt: vec![
                ContentPart::Text(TextPart {
                    content: "A ".to_string(),
                    start: 0.0,
                    end: 2.0,
                }),
                ContentPart::File(Box::new(file_part("one", "@one", 2.0, 6.0))),
                ContentPart::Text(TextPart {
                    content: " B".to_string(),
                    start: 6.0,
                    end: 8.0,
                }),
            ],
            cursor: Some(2.0),
            model: None,
            mode: None,
            retry: None,
            context: ComposerContext::default(),
        });

        prompt.add_text("X\nY");

        assert_eq!(
            prompt.state().prompt,
            vec![
                ContentPart::Text(TextPart {
                    content: "A X\nY".to_string(),
                    start: 0.0,
                    end: 5.0,
                }),
                ContentPart::File(Box::new(file_part("one", "@one", 5.0, 9.0))),
                ContentPart::Text(TextPart {
                    content: " B".to_string(),
                    start: 9.0,
                    end: 11.0,
                }),
            ]
        );
        assert_eq!(prompt.state().cursor, Some(5.0));
    }

    #[test]
    fn removes_text_before_the_cursor_without_touching_mentions_or_later_text() {
        let mut prompt = create_composer_editor_actions(ComposerPersistedState {
            prompt: vec![
                ContentPart::Text(TextPart {
                    content: "A ".to_string(),
                    start: 0.0,
                    end: 2.0,
                }),
                ContentPart::File(Box::new(file_part("one", "@one", 2.0, 6.0))),
                ContentPart::Text(TextPart {
                    content: " @ B".to_string(),
                    start: 6.0,
                    end: 10.0,
                }),
            ],
            cursor: Some(8.0),
            model: None,
            mode: None,
            retry: None,
            context: ComposerContext::default(),
        });

        prompt.remove_text_before("/");
        assert_eq!(prompt.state().cursor, Some(8.0));

        prompt.remove_text_before("@");
        assert_eq!(
            prompt.state().prompt,
            vec![
                ContentPart::Text(TextPart {
                    content: "A ".to_string(),
                    start: 0.0,
                    end: 2.0,
                }),
                ContentPart::File(Box::new(file_part("one", "@one", 2.0, 6.0))),
                ContentPart::Text(TextPart {
                    content: "  B".to_string(),
                    start: 6.0,
                    end: 9.0,
                }),
            ]
        );
        assert_eq!(prompt.state().cursor, Some(7.0));
    }

    #[test]
    fn mutates_mentions_attachments_and_context_through_editor_actions() {
        let mut prompt = create_prompt_store();

        prompt.add_mention(
            ComposerMention::File(Box::new(file_part("src/app.ts", "@src/app.ts", 0.0, 0.0))),
            None,
        );
        prompt.remove_attachment("attachment-1");
        prompt.remove_context("file:src/index.ts");

        assert!(prompt.state().context.items.is_empty());
        assert_eq!(
            prompt.state().prompt,
            vec![
                ContentPart::Text(TextPart {
                    content: "old".to_string(),
                    start: 0.0,
                    end: 3.0,
                }),
                ContentPart::File(Box::new(file_part(
                    "src/app.ts",
                    "@src/app.ts",
                    3.0,
                    14.0,
                ))),
                ContentPart::Text(TextPart {
                    content: " ".to_string(),
                    start: 14.0,
                    end: 15.0,
                }),
            ]
        );
    }

    #[test]
    fn prepends_a_skill_mention_to_an_attachment_only_draft_without_flattening_it() {
        let mut prompt = create_prompt_store();
        prompt.set_prompt(
            vec![ContentPart::File(Box::new(file_part("one", "@one", 0.0, 4.0)))],
            Some(4),
        );
        prompt.add_mention(
            ComposerMention::Skill(SkillPart {
                id: skill::ID("show-me".to_string()),
                name: skill::Name("Show Me".to_string()),
                content: "@show-me".to_string(),
                start: 0.0,
                end: 0.0,
            }),
            Some(MentionRange { start: 0, end: 0 }),
        );

        assert_eq!(
            prompt.state().prompt,
            vec![
                ContentPart::Skill(SkillPart {
                    id: skill::ID("show-me".to_string()),
                    name: skill::Name("Show Me".to_string()),
                    content: "@show-me".to_string(),
                    start: 0.0,
                    end: 8.0,
                }),
                ContentPart::Text(TextPart {
                    content: " ".to_string(),
                    start: 8.0,
                    end: 9.0,
                }),
                ContentPart::File(Box::new(file_part("one", "@one", 9.0, 13.0))),
            ]
        );
        assert_eq!(prompt.state().cursor, Some(9.0));
    }
}
