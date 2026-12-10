//! 1:1 port of `packages/app/src/composer/history/entry.ts`.

use crate::composer::prompt_parts::{clone_prompt, is_attachment};
use crate::composer::schema::ContentPart;
pub use crate::composer::schema::{PromptHistoryComment, PromptHistoryEntry};
use crate::composer::state::Prompt;
use crate::workspaces::files::model::SelectedLineRange;

// Attachments keep their bytes pinned while history references them. Keep them only in the newest block,
// while retaining a larger, cheap text-only history for frequent prompt reuse.
const MAX_RECENT_HISTORY: usize = 100;

pub const MAX_HISTORY: usize = 200;

pub type PromptHistoryStoredEntry = PromptHistoryEntry;

fn clone_selection(selection: &SelectedLineRange) -> SelectedLineRange {
    SelectedLineRange {
        start: selection.start,
        end: selection.end,
        side: selection.side,
        end_side: selection.end_side,
    }
}

pub fn clone_prompt_history_comments(
    comments: &[PromptHistoryComment],
) -> Vec<PromptHistoryComment> {
    comments
        .iter()
        .map(|comment| PromptHistoryComment {
            selection: clone_selection(&comment.selection),
            ..comment.clone()
        })
        .collect()
}

pub fn prepend_history_entry(
    entries: &[PromptHistoryStoredEntry],
    prompt: &Prompt,
    comments: &[PromptHistoryComment],
) -> Vec<PromptHistoryStoredEntry> {
    let text: String = prompt
        .iter()
        .map(|part| match part {
            ContentPart::Text(p) => p.content.as_str(),
            ContentPart::File(p) => p.content.as_str(),
            ContentPart::Agent(p) => p.content.as_str(),
            ContentPart::Skill(p) => p.content.as_str(),
            ContentPart::Image(_) | ContentPart::Path(_) => "",
        })
        .collect();
    let text = text.trim();

    let has_attachments = prompt.iter().any(is_attachment);
    let has_comments = comments
        .iter()
        .any(|comment| !comment.comment.trim().is_empty());

    if text.is_empty() && !has_attachments && !has_comments {
        return entries.to_vec();
    }

    let entry = PromptHistoryEntry {
        prompt: clone_prompt(prompt),
        comments: clone_prompt_history_comments(comments),
    };

    if let Some(last) = entries.first()
        && is_prompt_equal(last, &entry)
    {
        return entries.to_vec();
    }

    let mut combined = Vec::with_capacity(entries.len() + 1);
    combined.push(entry);
    combined.extend(entries.iter().cloned());

    combined
        .into_iter()
        .enumerate()
        .filter(|(index, item)| {
            *index < MAX_RECENT_HISTORY || !item.prompt.iter().any(is_attachment)
        })
        .map(|(_, item)| item)
        .take(MAX_HISTORY)
        .collect()
}

// A send that failed puts its prompt back in the composer, so the entry recorded for it would
// only duplicate the draft and keep its attachments referenced for as long as history holds it.
pub fn remove_history_entry(
    entries: &[PromptHistoryStoredEntry],
    prompt: &Prompt,
    comments: &[PromptHistoryComment],
) -> Vec<PromptHistoryStoredEntry> {
    let entry = PromptHistoryEntry {
        prompt: prompt.clone(),
        comments: comments.to_vec(),
    };
    let next: Vec<PromptHistoryStoredEntry> = entries
        .iter()
        .filter(|item| !is_prompt_equal(item, &entry))
        .cloned()
        .collect();

    if next.len() == entries.len() {
        entries.to_vec()
    } else {
        next
    }
}

fn is_comment_equal(comment_a: &PromptHistoryComment, comment_b: &PromptHistoryComment) -> bool {
    comment_a.path == comment_b.path
        && comment_a.comment == comment_b.comment
        && comment_a.origin == comment_b.origin
        && comment_a.preview == comment_b.preview
        && comment_a.selection.start == comment_b.selection.start
        && comment_a.selection.end == comment_b.selection.end
        && comment_a.selection.side == comment_b.selection.side
        && comment_a.selection.end_side == comment_b.selection.end_side
}

fn is_prompt_equal(
    entry_a: &PromptHistoryStoredEntry,
    entry_b: &PromptHistoryStoredEntry,
) -> bool {
    if entry_a.prompt.len() != entry_b.prompt.len() {
        return false;
    }

    for (part_a, part_b) in entry_a.prompt.iter().zip(entry_b.prompt.iter()) {
        let same = match (part_a, part_b) {
            (ContentPart::Text(a), ContentPart::Text(b)) => a.content == b.content,
            (ContentPart::File(a), ContentPart::File(b)) => {
                let same_selection = match (&a.selection, &b.selection) {
                    (None, None) => true,
                    (Some(sa), Some(sb)) => {
                        sa.start_line == sb.start_line
                            && sa.start_char == sb.start_char
                            && sa.end_line == sb.end_line
                            && sa.end_char == sb.end_char
                    }
                    _ => false,
                };
                a.path == b.path && same_selection
            }
            (ContentPart::Agent(a), ContentPart::Agent(b)) => a.name == b.name,
            (ContentPart::Skill(a), ContentPart::Skill(b)) => a.id == b.id && a.name == b.name,
            (ContentPart::Image(a), ContentPart::Image(b)) => a.id == b.id,
            (ContentPart::Path(a), ContentPart::Path(b)) => a.id == b.id,
            _ => false,
        };
        if !same {
            return false;
        }
    }

    if entry_a.comments.len() != entry_b.comments.len() {
        return false;
    }

    for (comment_a, comment_b) in entry_a.comments.iter().zip(entry_b.comments.iter()) {
        if !is_comment_equal(comment_a, comment_b) {
            return false;
        }
    }

    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::schema::{
        CommentOrigin, FileAttachmentPart, ImageAttachmentPart, ImageBlob, PathAttachmentPart,
        TextPart,
    };
    use crate::workspaces::files::types::FileSelection;

    fn default_prompt() -> Prompt {
        vec![ContentPart::Text(TextPart {
            content: String::new(),
            start: 0.0,
            end: 0.0,
        })]
    }

    fn text(value: &str) -> Prompt {
        vec![ContentPart::Text(TextPart {
            content: value.to_string(),
            start: 0.0,
            end: value.len() as f64,
        })]
    }

    fn comment(id: &str, value: &str) -> PromptHistoryComment {
        PromptHistoryComment {
            id: id.to_string(),
            path: "src/a.ts".to_string(),
            selection: SelectedLineRange {
                start: 2.0,
                end: 4.0,
                side: None,
                end_side: None,
            },
            comment: value.to_string(),
            time: 1.0,
            origin: Some(CommentOrigin::Review),
            preview: Some("const a = 1".to_string()),
        }
    }

    #[test]
    fn prepend_history_entry_skips_empty_prompt_and_deduplicates_consecutive_entries() {
        let first = prepend_history_entry(&[], &default_prompt(), &[]);
        assert_eq!(first, Vec::<PromptHistoryEntry>::new());

        let comments_only = prepend_history_entry(&[], &default_prompt(), &[comment("c1", "note")]);
        assert_eq!(comments_only.len(), 1);

        let with_one = prepend_history_entry(&[], &text("hello"), &[]);
        assert_eq!(with_one.len(), 1);

        let deduped = prepend_history_entry(&with_one, &text("hello"), &[]);
        assert_eq!(deduped, with_one);

        let deduped_comments =
            prepend_history_entry(&comments_only, &default_prompt(), &[comment("c1", "note")]);
        assert_eq!(deduped_comments, comments_only);
    }

    #[test]
    fn remove_history_entry_drops_recorded_prompt_and_leaves_others_alone() {
        let image: Prompt = vec![
            ContentPart::Text(TextPart {
                content: "look".to_string(),
                start: 0.0,
                end: 4.0,
            }),
            ContentPart::Image(ImageAttachmentPart {
                id: "img".to_string(),
                filename: "big.png".to_string(),
                source_path: None,
                mime: "image/png".to_string(),
                blob: ImageBlob {
                    id: "hash".to_string(),
                    url: String::new(),
                },
            }),
        ];

        let entries = prepend_history_entry(
            &prepend_history_entry(&[], &text("earlier"), &[]),
            &image,
            &[comment("c1", "note")],
        );
        assert_eq!(entries.len(), 2);

        let untouched = remove_history_entry(&entries, &text("never sent"), &[]);
        assert_eq!(untouched, entries);

        let without_comments = remove_history_entry(&entries, &image, &[]);
        assert_eq!(without_comments, entries);

        let removed = remove_history_entry(&entries, &image, &[comment("c1", "note")]);
        assert_eq!(removed, prepend_history_entry(&[], &text("earlier"), &[]));
    }

    #[test]
    fn keeps_100_recent_entries_and_up_to_100_older_attachment_free_prompts() {
        let attached = |index: usize| -> Prompt {
            let mut prompt = text(&format!("shot {index}"));
            if index % 2 == 1 {
                prompt.push(ContentPart::Image(ImageAttachmentPart {
                    id: format!("img{index}"),
                    filename: "a.png".to_string(),
                    source_path: None,
                    mime: "image/png".to_string(),
                    blob: ImageBlob {
                        id: format!("h{index}"),
                        url: String::new(),
                    },
                }));
            } else {
                prompt.push(ContentPart::Path(PathAttachmentPart {
                    id: format!("att{index}"),
                    filename: "a.mp4".to_string(),
                    mime: "video/mp4".to_string(),
                    path: format!("/tmp/{index}.mp4"),
                }));
            }
            prompt
        };

        let sent: Vec<Prompt> = (0..300)
            .map(|index| {
                if index % 3 != 0 {
                    text(&format!("prompt {index}"))
                } else {
                    attached(index)
                }
            })
            .collect();

        let mixed = sent
            .iter()
            .fold(Vec::<PromptHistoryEntry>::new(), |entries, prompt| {
                prepend_history_entry(&entries, prompt, &[])
            });

        let newest: Vec<Prompt> = sent.into_iter().rev().collect();

        let recent_prompts: Vec<Prompt> = mixed[..100].iter().map(|e| e.prompt.clone()).collect();
        assert_eq!(recent_prompts, newest[..100].to_vec());

        let older_prompts: Vec<Prompt> = mixed[100..].iter().map(|e| e.prompt.clone()).collect();
        let expected_older: Vec<Prompt> = newest[100..]
            .iter()
            .filter(|prompt| prompt.len() == 1)
            .take(100)
            .cloned()
            .collect();
        assert_eq!(older_prompts, expected_older);
    }

    #[test]
    fn insertion_isolates_canonical_entries_from_source_mutations() {
        let mut prompt: Prompt = vec![ContentPart::File(Box::new(FileAttachmentPart {
            path: "src/a.ts".to_string(),
            content: "@src/a.ts".to_string(),
            start: 0.0,
            end: 9.0,
            selection: Some(FileSelection {
                start_line: 1.0,
                start_char: 0.0,
                end_line: 2.0,
                end_char: 0.0,
            }),
            mime: None,
            filename: None,
            description: None,
            url: None,
            source: None,
        }))];

        let mut comments = vec![comment("c1", "note")];
        let entries = prepend_history_entry(&[], &prompt, &comments);
        let stored = &entries[0];

        if let ContentPart::File(ref mut file) = prompt[0] {
            file.selection.as_mut().unwrap().start_line = 9.0;
        } else {
            panic!("expected file");
        }
        comments[0].selection.start = 9.0;

        let ContentPart::File(ref stored_file) = stored.prompt[0] else {
            panic!("expected stored file");
        };
        assert_eq!(stored_file.selection.unwrap().start_line, 1.0);
        assert_eq!(stored.comments[0].selection.start, 2.0);
    }
}
