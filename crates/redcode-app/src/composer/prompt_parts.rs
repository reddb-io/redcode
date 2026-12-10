//! 1:1 port of `packages/app/src/composer/prompt-parts.ts`.

use crate::composer::schema::{ContentPart, Prompt, TextPart};

/// Parts that sit beside the text rather than inside it.
pub fn is_attachment(part: &ContentPart) -> bool {
    matches!(part, ContentPart::Image(_) | ContentPart::Path(_))
}

pub fn clone_prompt(prompt: &Prompt) -> Prompt {
    prompt.clone()
}

pub fn prompt_length(prompt: &Prompt) -> usize {
    prompt
        .iter()
        .map(|part| match part {
            ContentPart::Text(p) => p.content.encode_utf16().count(),
            ContentPart::File(p) => p.content.encode_utf16().count(),
            ContentPart::Agent(p) => p.content.encode_utf16().count(),
            ContentPart::Skill(p) => p.content.encode_utf16().count(),
            ContentPart::Image(_) | ContentPart::Path(_) => 0,
        })
        .sum()
}

pub fn append_prompt(prompt: &Prompt, following: &Prompt) -> Prompt {
    let start = prompt_length(prompt) as f64;
    let offset = start + 2.0;

    let mut out = clone_prompt(prompt);
    out.push(ContentPart::Text(TextPart {
        content: "\n\n".to_string(),
        start,
        end: offset,
    }));
    for part in clone_prompt(following) {
        let shifted = match part {
            ContentPart::Text(mut p) => {
                p.start += offset;
                p.end += offset;
                ContentPart::Text(p)
            }
            ContentPart::File(mut p) => {
                p.start += offset;
                p.end += offset;
                ContentPart::File(p)
            }
            ContentPart::Agent(mut p) => {
                p.start += offset;
                p.end += offset;
                ContentPart::Agent(p)
            }
            ContentPart::Skill(mut p) => {
                p.start += offset;
                p.end += offset;
                ContentPart::Skill(p)
            }
            other => other,
        };
        out.push(shifted);
    }
    out
}
