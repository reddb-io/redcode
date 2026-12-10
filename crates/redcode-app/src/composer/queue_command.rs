//! 1:1 port of `packages/app/src/composer/queue-command.ts`.

use crate::composer::prompt_parts::{is_attachment, prompt_length};
use crate::composer::state::{ContentPart, Prompt};

pub const QUEUE_SLASH: &str = "queue";

fn leading_queue_cut_utf16(text: &str) -> Option<usize> {
    let rest = text.strip_prefix("/queue")?;
    if rest.is_empty() {
        return Some(6);
    }
    if rest.starts_with('\n') {
        return Some(7);
    }
    let ws_count = rest.bytes().take_while(|b| *b == b' ' || *b == b'\t').count();
    if ws_count > 0 {
        return Some(6 + ws_count);
    }
    None
}

fn slice_from_utf16(value: &str, start_utf16: usize) -> &str {
    if start_utf16 == 0 {
        return value;
    }
    let mut utf16 = 0usize;
    for (byte_idx, ch) in value.char_indices() {
        if utf16 >= start_utf16 {
            return &value[byte_idx..];
        }
        utf16 += ch.len_utf16();
    }
    ""
}

/// `/queue <text>` sends `<text>` queued: it waits until the running turn ends instead of steering
/// the turn at its next step. Returns the prompt without the command, the parts after it moved back
/// by its length, or `None` when the prompt does not start with it.
pub fn strip_queue_command(prompt: &Prompt) -> Option<Prompt> {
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

    let cut = leading_queue_cut_utf16(&text)?;
    let cut_f64 = cut as f64;
    let mut out = Vec::with_capacity(prompt.len());

    for (index, part) in prompt.iter().enumerate() {
        if is_attachment(part) {
            out.push(part.clone());
            continue;
        }
        match part {
            ContentPart::Text(p) => {
                let start = (p.start - cut_f64).max(0.0);
                let end = (p.end - cut_f64).max(start);
                let offset = prompt_length(&prompt[..index].to_vec());
                let slice_start = cut.saturating_sub(offset);
                let content = slice_from_utf16(&p.content, slice_start).to_string();
                if content.is_empty() && offset < cut {
                    continue;
                }
                let mut next = p.clone();
                next.content = content;
                next.start = start;
                next.end = end;
                out.push(ContentPart::Text(next));
            }
            ContentPart::File(p) => {
                let mut next = p.clone();
                let start = (next.start - cut_f64).max(0.0);
                next.start = start;
                next.end = (next.end - cut_f64).max(start);
                out.push(ContentPart::File(next));
            }
            ContentPart::Agent(p) => {
                let mut next = p.clone();
                let start = (next.start - cut_f64).max(0.0);
                next.start = start;
                next.end = (next.end - cut_f64).max(start);
                out.push(ContentPart::Agent(next));
            }
            ContentPart::Skill(p) => {
                let mut next = p.clone();
                let start = (next.start - cut_f64).max(0.0);
                next.start = start;
                next.end = (next.end - cut_f64).max(start);
                out.push(ContentPart::Skill(next));
            }
            ContentPart::Image(_) | ContentPart::Path(_) => unreachable!(),
        }
    }

    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::schema::{AgentPart, ImageAttachmentPart, ImageBlob, TextPart};

    #[test]
    fn strips_queue_and_moves_parts_after_it_back_by_its_length() {
        let image = ContentPart::Image(ImageAttachmentPart {
            id: "1".to_string(),
            filename: "img.png".to_string(),
            source_path: None,
            mime: "image/png".to_string(),
            blob: ImageBlob {
                id: "blob".to_string(),
                url: "blob:test".to_string(),
            },
        });
        let prompt: Prompt = vec![
            ContentPart::Text(TextPart {
                content: "/queue fix ".to_string(),
                start: 0.0,
                end: 11.0,
            }),
            ContentPart::Agent(AgentPart {
                content: "@build".to_string(),
                start: 11.0,
                end: 17.0,
                name: "build".to_string(),
            }),
            ContentPart::Text(TextPart {
                content: " now".to_string(),
                start: 17.0,
                end: 21.0,
            }),
            image.clone(),
        ];

        assert_eq!(
            strip_queue_command(&prompt),
            Some(vec![
                ContentPart::Text(TextPart {
                    content: "fix ".to_string(),
                    start: 0.0,
                    end: 4.0,
                }),
                ContentPart::Agent(AgentPart {
                    content: "@build".to_string(),
                    start: 4.0,
                    end: 10.0,
                    name: "build".to_string(),
                }),
                ContentPart::Text(TextPart {
                    content: " now".to_string(),
                    start: 10.0,
                    end: 14.0,
                }),
                image,
            ])
        );
    }

    #[test]
    fn drops_text_part_that_held_only_the_command() {
        let prompt: Prompt = vec![
            ContentPart::Text(TextPart {
                content: "/queue ".to_string(),
                start: 0.0,
                end: 7.0,
            }),
            ContentPart::Agent(AgentPart {
                content: "@build".to_string(),
                start: 7.0,
                end: 13.0,
                name: "build".to_string(),
            }),
        ];

        assert_eq!(
            strip_queue_command(&prompt),
            Some(vec![ContentPart::Agent(AgentPart {
                content: "@build".to_string(),
                start: 0.0,
                end: 6.0,
                name: "build".to_string(),
            })])
        );
    }

    #[test]
    fn reads_only_a_leading_queue_command() {
        let text = |content: &str| -> Prompt {
            vec![ContentPart::Text(TextPart {
                content: content.to_string(),
                start: 0.0,
                end: content.len() as f64,
            })]
        };

        assert_eq!(strip_queue_command(&text("/queue")), Some(vec![]));
        assert_eq!(strip_queue_command(&text("/queued work")), None);
        assert_eq!(strip_queue_command(&text("please /queue this")), None);
    }
}
