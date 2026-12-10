//! 1:1 port of `packages/session-ui/src/components/markdown-stream.ts`.

use crate::session_ui::components::markdown_projection::completed_projection;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockMode {
    Full,
    Live,
    Code,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub raw: String,
    pub src: String,
    pub mode: BlockMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub complete: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Projection {
    pub text: String,
    pub blocks: Vec<Block>,
}

static REF_DEF_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^[ \t]{0,3}\[[^\]]+\]:[ \t]*(?:\S+|\r?\n[ \t]+\S+)").unwrap());
static FENCE_OPEN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[ \t]{0,3}(`{3,}|~{3,})").unwrap());
static DISPLAY_MATH_TRIGGER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|\n)\${1,2}\r?\n").unwrap());

fn refs(text: &str) -> bool {
    if !text.contains("]:") {
        return false;
    }
    REF_DEF_RE.is_match(text)
}

fn language(value: Option<&str>) -> Option<String> {
    value
        .and_then(|v| v.split_whitespace().next())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn open_code(raw: &str) -> String {
    match raw.find('\n') {
        None => String::new(),
        Some(newline) => raw[newline + 1..].to_owned(),
    }
}

fn is_closing_fence_line(line: &str, ch: char, min_len: usize) -> bool {
    let trimmed = line.trim_end_matches('\r');
    let mut indent = 0usize;
    let mut chars = trimmed.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c == ' ' || c == '\t' {
            indent += 1;
            chars.next();
        } else {
            break;
        }
    }
    if indent > 3 {
        return false;
    }
    let mut count = 0usize;
    while let Some(&c) = chars.peek() {
        if c == ch {
            count += 1;
            chars.next();
        } else {
            break;
        }
    }
    if count < min_len {
        return false;
    }
    chars.all(|c| c == ' ' || c == '\t')
}

fn open(raw: &str) -> bool {
    let Some(caps) = FENCE_OPEN_RE.captures(raw) else {
        return false;
    };
    let Some(mark) = caps.get(1).map(|m| m.as_str()) else {
        return false;
    };
    let Some(ch) = mark.chars().next() else {
        return false;
    };
    let size = mark.len();
    // A fence with only the opening line (no newline before EOF) is still open.
    let trimmed_end = raw.trim_end();
    if !trimmed_end.contains('\n') {
        return true;
    }
    let last = trimmed_end.rsplit('\n').next().unwrap_or("").trim();
    !is_closing_fence_line(last, ch, size)
}

fn closes_fence(raw: &str, suffix: &str) -> bool {
    let mark = FENCE_OPEN_RE
        .captures(raw)
        .and_then(|caps| caps.get(1))
        .map(|m| m.as_str());

    let Some(mark) = mark else {
        return suffix.contains("```") || suffix.contains("~~~");
    };

    let keep = mark.len().saturating_sub(1);
    let tail_len = raw.len().min(keep);
    let mut start = raw.len() - tail_len;
    while !raw.is_char_boundary(start) {
        start += 1;
    }
    let joined = format!("{}{}", &raw[start..], suffix);
    joined.contains(mark)
}

/// Heals incomplete inline Markdown syntax while streaming (mirrors `remend(text, { linkMode: "text-only" })`).
fn heal(text: &str) -> String {
    let mut out = heal_incomplete_links_text_only(text);
    out = heal_inline_code(&out);
    out = heal_double_emphasis(&out, "**");
    out = heal_double_emphasis(&out, "__");
    out = heal_single_asterisk(&out);
    out
}

/// Strips incomplete trailing `[label](url...` to `label` (`linkMode: "text-only"`).
fn heal_incomplete_links_text_only(text: &str) -> String {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut in_code = false;
    let mut code_ticks = 0usize;
    let mut in_paren_math = false;

    while i < len {
        if in_code {
            if bytes[i] == b'`' {
                let start = i;
                while i < len && bytes[i] == b'`' {
                    i += 1;
                }
                if i - start == code_ticks {
                    in_code = false;
                }
            } else {
                i += 1;
            }
            continue;
        }
        if in_paren_math {
            if bytes[i] == b'\\' && i + 1 < len && bytes[i + 1] == b')' {
                in_paren_math = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'\\' && i + 1 < len {
            if bytes[i + 1] == b'(' {
                in_paren_math = true;
            }
            i += 2;
            continue;
        }
        if bytes[i] == b'`' {
            let start = i;
            while i < len && bytes[i] == b'`' {
                i += 1;
            }
            in_code = true;
            code_ticks = i - start;
            continue;
        }
        if bytes[i] == b'[' {
            let is_image = i > 0 && bytes[i - 1] == b'!';
            if let Some(close_bracket) = find_unescaped_byte(bytes, i + 1, b']')
                && close_bracket + 1 < len
                && bytes[close_bracket + 1] == b'('
                && !is_image
            {
                // Look for matching closing ')' taking balanced parens into account.
                let mut depth = 1usize;
                let mut j = close_bracket + 2;
                while j < len && depth > 0 {
                    if bytes[j] == b'\\' && j + 1 < len {
                        j += 2;
                        continue;
                    }
                    if bytes[j] == b'(' {
                        depth += 1;
                    } else if bytes[j] == b')' {
                        depth -= 1;
                    }
                    j += 1;
                }
                if depth > 0 {
                    // Unclosed link `[label](url...` at tail -> replace with `label`.
                    let label = &text[i + 1..close_bracket];
                    let mut result = String::with_capacity(i + label.len());
                    result.push_str(&text[..i]);
                    result.push_str(label);
                    return result;
                }
                i = j;
                continue;
            }
        }
        i += 1;
    }

    text.to_owned()
}

fn find_unescaped_byte(bytes: &[u8], mut i: usize, target: u8) -> Option<usize> {
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        if bytes[i] == target {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn heal_inline_code(text: &str) -> String {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut open_ticks: Option<usize> = None;

    while i < len {
        if open_ticks.is_none() && bytes[i] == b'\\' && i + 1 < len {
            i += 2;
            continue;
        }
        if bytes[i] == b'`' {
            let start = i;
            while i < len && bytes[i] == b'`' {
                i += 1;
            }
            let count = i - start;
            match open_ticks {
                None => open_ticks = Some(count),
                Some(needed) if needed == count => open_ticks = None,
                Some(_) => {}
            }
            continue;
        }
        i += 1;
    }

    if let Some(count) = open_ticks {
        let mut out = text.to_owned();
        for _ in 0..count {
            out.push('`');
        }
        return out;
    }
    text.to_owned()
}

fn heal_double_emphasis(text: &str, marker: &str) -> String {
    let marker_byte = marker.as_bytes()[0];
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut in_code = false;
    let mut code_ticks = 0usize;
    let mut in_paren_math = false;
    let mut in_dollar_math = false;
    let mut count = 0usize;

    while i < len {
        if in_code {
            if bytes[i] == b'`' {
                let start = i;
                while i < len && bytes[i] == b'`' {
                    i += 1;
                }
                if i - start == code_ticks {
                    in_code = false;
                }
            } else {
                i += 1;
            }
            continue;
        }
        if in_paren_math {
            if bytes[i] == b'\\' && i + 1 < len && bytes[i + 1] == b')' {
                in_paren_math = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if in_dollar_math {
            if bytes[i] == b'\\' && i + 1 < len {
                i += 2;
                continue;
            }
            if bytes[i] == b'$' {
                in_dollar_math = false;
            }
            i += 1;
            continue;
        }
        if bytes[i] == b'\\' && i + 1 < len {
            if bytes[i + 1] == b'(' {
                in_paren_math = true;
            }
            i += 2;
            continue;
        }
        if bytes[i] == b'`' {
            let start = i;
            while i < len && bytes[i] == b'`' {
                i += 1;
            }
            in_code = true;
            code_ticks = i - start;
            continue;
        }
        if bytes[i] == b'$' {
            in_dollar_math = true;
            i += 1;
            continue;
        }
        if bytes[i] == marker_byte && i + 1 < len && bytes[i + 1] == marker_byte {
            // Skip runs of 3+ markers (handled separately or literal).
            if i + 2 < len && bytes[i + 2] == marker_byte {
                while i < len && bytes[i] == marker_byte {
                    i += 1;
                }
                continue;
            }
            count += 1;
            i += 2;
            continue;
        }
        i += 1;
    }

    if count % 2 == 1 {
        let mut out = text.to_owned();
        out.push_str(marker);
        return out;
    }
    text.to_owned()
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn heal_single_asterisk(text: &str) -> String {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut in_code = false;
    let mut code_ticks = 0usize;
    let mut in_paren_math = false;
    let mut in_dollar_math = false;
    let mut open = false;

    while i < len {
        if in_code {
            if bytes[i] == b'`' {
                let start = i;
                while i < len && bytes[i] == b'`' {
                    i += 1;
                }
                if i - start == code_ticks {
                    in_code = false;
                }
            } else {
                i += 1;
            }
            continue;
        }
        if in_paren_math {
            if bytes[i] == b'\\' && i + 1 < len && bytes[i + 1] == b')' {
                in_paren_math = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if in_dollar_math {
            if bytes[i] == b'\\' && i + 1 < len {
                i += 2;
                continue;
            }
            if bytes[i] == b'$' {
                in_dollar_math = false;
            }
            i += 1;
            continue;
        }
        if bytes[i] == b'\\' && i + 1 < len {
            if bytes[i + 1] == b'(' {
                in_paren_math = true;
            }
            i += 2;
            continue;
        }
        if bytes[i] == b'`' {
            let start = i;
            while i < len && bytes[i] == b'`' {
                i += 1;
            }
            in_code = true;
            code_ticks = i - start;
            continue;
        }
        if bytes[i] == b'$' {
            in_dollar_math = true;
            i += 1;
            continue;
        }
        if bytes[i] == b'*' {
            // Skip list marker `* ` at start of line.
            let at_line_start = i == 0 || bytes[i - 1] == b'\n';
            if at_line_start && i + 1 < len && (bytes[i + 1] == b' ' || bytes[i + 1] == b'\t') {
                i += 1;
                continue;
            }
            let start = i;
            while i < len && bytes[i] == b'*' {
                i += 1;
            }
            let run = i - start;
            if run != 1 {
                continue;
            }
            let prev_word = start > 0 && is_word_byte(bytes[start - 1]);
            let next_word = i < len && is_word_byte(bytes[i]);
            if !open && prev_word && next_word {
                // Intraword `*` (e.g. `foo*bar`) only opens emphasis if preceded by a prior `*` in the same word (`*foo*bar*baz`).
                let word_start = bytes[..start]
                    .iter()
                    .rposition(|&b| b.is_ascii_whitespace())
                    .map_or(0, |p| p + 1);
                let had_prior_asterisk_in_word = bytes[word_start..start].contains(&b'*');
                if !had_prior_asterisk_in_word {
                    continue;
                }
            }
            open = !open;
            continue;
        }
        i += 1;
    }

    if open {
        let mut out = text.to_owned();
        out.push('*');
        return out;
    }
    text.to_owned()
}

#[derive(Debug)]
enum LexToken {
    Space {
        raw: String,
    },
    Code {
        raw: String,
        text: String,
        lang: Option<String>,
    },
    Other {
        raw: String,
    },
}

impl LexToken {
    fn is_space(&self) -> bool {
        matches!(self, Self::Space { .. })
    }

    fn raw(&self) -> &str {
        match self {
            Self::Space { raw } | Self::Code { raw, .. } | Self::Other { raw } => raw,
        }
    }
}

static BLOCK_MATH_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\${1,2})\n((?:\\[\s\S]|[^\\])+?)\n").unwrap());
static ATX_HEADING_LINE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[ \t]{0,3}#{1,6}(?:[ \t]+[^\n]*)?$").unwrap());
static HR_LINE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[ \t]{0,3}(?:(?:-[ \t]*){3,}|(?:_[ \t]*){3,}|(?:\*[ \t]*){3,})$").unwrap()
});
static LIST_MARKER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[ \t]{0,3}(?:[-*+]|\d{1,9}[.)])(?:[ \t]+|$)").unwrap());
static TABLE_DELIM_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[ \t]*\|?[ \t]*:?-{1,}:?[ \t]*(?:\|[ \t]*:?-{1,}:?[ \t]*)*\|?[ \t]*$").unwrap()
});

fn lex_blocks(src: &str) -> Vec<LexToken> {
    let mut tokens = Vec::new();
    let mut pos = 0usize;
    let len = src.len();

    while pos < len {
        let rest = &src[pos..];

        // 1. Blank lines (Space)
        if let Some(space_len) = consume_blank_lines(rest) {
            tokens.push(LexToken::Space {
                raw: rest[..space_len].to_owned(),
            });
            pos += space_len;
            continue;
        }

        // 2. Block math (`$` or `$$` on its own line)
        if let Some(math_len) = match_block_math(rest) {
            tokens.push(LexToken::Other {
                raw: rest[..math_len].to_owned(),
            });
            pos += math_len;
            continue;
        }

        // 3. Fenced code block
        if let Some((consumed, text, lang)) = match_fenced_code(rest) {
            tokens.push(LexToken::Code {
                raw: rest[..consumed].to_owned(),
                text,
                lang,
            });
            pos += consumed;
            continue;
        }

        let (first_line, first_line_with_nl) = split_first_line(rest);
        let first_clean = first_line.trim_end_matches('\r');

        // 4. ATX Heading
        if ATX_HEADING_LINE_RE.is_match(first_clean) {
            tokens.push(LexToken::Other {
                raw: first_line_with_nl.to_owned(),
            });
            pos += first_line_with_nl.len();
            continue;
        }

        // 5. Thematic break (HR)
        if HR_LINE_RE.is_match(first_clean) {
            tokens.push(LexToken::Other {
                raw: first_line_with_nl.to_owned(),
            });
            pos += first_line_with_nl.len();
            continue;
        }

        // 6. Table (header with `|` + delimiter line)
        if let Some(table_len) = match_table(rest) {
            tokens.push(LexToken::Other {
                raw: rest[..table_len].to_owned(),
            });
            pos += table_len;
            continue;
        }

        // 7. Blockquote
        if first_clean.trim_start_matches([' ', '\t']).starts_with('>')
            && leading_indent(first_clean) <= 3
        {
            let bq_len = consume_blockquote(rest);
            tokens.push(LexToken::Other {
                raw: rest[..bq_len].to_owned(),
            });
            pos += bq_len;
            continue;
        }

        // 8. List
        if LIST_MARKER_RE.is_match(first_clean) {
            let list_len = consume_list(rest);
            tokens.push(LexToken::Other {
                raw: rest[..list_len].to_owned(),
            });
            pos += list_len;
            continue;
        }

        // 9. Paragraph
        let para_len = consume_paragraph(rest);
        tokens.push(LexToken::Other {
            raw: rest[..para_len].to_owned(),
        });
        pos += para_len;
    }

    tokens
}

fn split_first_line(s: &str) -> (&str, &str) {
    match s.find('\n') {
        Some(idx) => (&s[..idx], &s[..=idx]),
        None => (s, s),
    }
}

fn leading_indent(line: &str) -> usize {
    line.bytes().take_while(|&b| b == b' ' || b == b'\t').count()
}

fn is_blank_line(line: &str) -> bool {
    line.trim_matches([' ', '\t', '\r']).is_empty()
}

fn consume_blank_lines(rest: &str) -> Option<usize> {
    let mut offset = 0usize;
    while offset < rest.len() {
        let (line, with_nl) = split_first_line(&rest[offset..]);
        if is_blank_line(line) {
            offset += with_nl.len();
        } else {
            break;
        }
    }
    if offset > 0 { Some(offset) } else { None }
}

fn match_block_math(rest: &str) -> Option<usize> {
    let (first_line, first_with_nl) = split_first_line(rest);
    if !first_with_nl.ends_with('\n') {
        return None;
    }
    let delim = first_line.trim_end_matches('\r');
    if delim != "$" && delim != "$$" {
        return None;
    }
    let _ = &*BLOCK_MATH_RE;
    let mut offset = first_with_nl.len();
    let body_start = offset;
    while offset < rest.len() {
        let (line, with_nl) = split_first_line(&rest[offset..]);
        if offset > body_start && line.trim_end_matches('\r') == delim {
            return Some(offset + with_nl.len());
        }
        offset += with_nl.len();
    }
    None
}

fn match_fenced_code(rest: &str) -> Option<(usize, String, Option<String>)> {
    let (first_line, first_with_nl) = split_first_line(rest);
    let first_clean = first_line.trim_end_matches('\r');
    let caps = FENCE_OPEN_RE.captures(first_clean)?;
    let mark = caps.get(1)?.as_str();
    let ch = mark.chars().next()?;
    let size = mark.len();
    let info_start = caps.get(0)?.end();
    let info = &first_clean[info_start..];
    // Backtick fences cannot contain backticks in the info string.
    if ch == '`' && info.contains('`') {
        return None;
    }
    let lang = if info.trim().is_empty() {
        None
    } else {
        Some(info.trim().to_owned())
    };

    let mut offset = first_with_nl.len();
    let body_start = offset;
    while offset < rest.len() {
        let (line, with_nl) = split_first_line(&rest[offset..]);
        if is_closing_fence_line(line, ch, size) {
            let body = &rest[body_start..offset];
            let text = body.strip_suffix('\n').unwrap_or(body);
            let text = text.strip_suffix('\r').unwrap_or(text);
            return Some((offset + with_nl.len(), text.to_owned(), lang));
        }
        offset += with_nl.len();
    }

    // Unclosed fence reaches EOF.
    let body = &rest[body_start..];
    Some((rest.len(), body.to_owned(), lang))
}

fn match_table(rest: &str) -> Option<usize> {
    let (header, header_with_nl) = split_first_line(rest);
    if !header.contains('|') || header_with_nl.len() >= rest.len() {
        return None;
    }
    let after_header = &rest[header_with_nl.len()..];
    let (delim, delim_with_nl) = split_first_line(after_header);
    let delim_clean = delim.trim_end_matches('\r');
    if !delim_clean.contains('-') || !TABLE_DELIM_RE.is_match(delim_clean) {
        return None;
    }

    let mut offset = header_with_nl.len() + delim_with_nl.len();
    while offset < rest.len() {
        let (line, with_nl) = split_first_line(&rest[offset..]);
        let clean = line.trim_end_matches('\r');
        if is_blank_line(clean)
            || !clean.contains('|')
            || FENCE_OPEN_RE.is_match(clean)
            || ATX_HEADING_LINE_RE.is_match(clean)
            || HR_LINE_RE.is_match(clean)
        {
            break;
        }
        offset += with_nl.len();
    }

    Some(offset)
}

fn consume_blockquote(rest: &str) -> usize {
    let mut offset = 0usize;
    while offset < rest.len() {
        let (line, with_nl) = split_first_line(&rest[offset..]);
        let clean = line.trim_end_matches('\r');
        if is_blank_line(clean) {
            break;
        }
        if offset > 0
            && (FENCE_OPEN_RE.is_match(clean)
                || ATX_HEADING_LINE_RE.is_match(clean)
                || HR_LINE_RE.is_match(clean))
        {
            break;
        }
        offset += with_nl.len();
    }
    offset
}

fn consume_list(rest: &str) -> usize {
    let mut offset = 0usize;
    while offset < rest.len() {
        let (line, with_nl) = split_first_line(&rest[offset..]);
        let clean = line.trim_end_matches('\r');
        if is_blank_line(clean) {
            // Check if the next non-blank line continues the list (another list item or indented).
            let mut lookahead = offset + with_nl.len();
            while lookahead < rest.len() {
                let (l, w) = split_first_line(&rest[lookahead..]);
                if is_blank_line(l) {
                    lookahead += w.len();
                } else {
                    break;
                }
            }
            if lookahead < rest.len() {
                let (next_line, _) = split_first_line(&rest[lookahead..]);
                let next_clean = next_line.trim_end_matches('\r');
                if LIST_MARKER_RE.is_match(next_clean) || leading_indent(next_clean) >= 2 {
                    offset = lookahead;
                    continue;
                }
            }
            break;
        }
        if offset > 0
            && !LIST_MARKER_RE.is_match(clean)
            && leading_indent(clean) < 2
            && (FENCE_OPEN_RE.is_match(clean)
                || ATX_HEADING_LINE_RE.is_match(clean)
                || HR_LINE_RE.is_match(clean)
                || match_block_math(&rest[offset..]).is_some()
                || match_table(&rest[offset..]).is_some())
        {
            break;
        }
        offset += with_nl.len();
    }
    offset
}

fn consume_paragraph(rest: &str) -> usize {
    let mut offset = 0usize;
    while offset < rest.len() {
        let (line, with_nl) = split_first_line(&rest[offset..]);
        let clean = line.trim_end_matches('\r');
        if is_blank_line(clean) {
            break;
        }
        if offset > 0
            && (FENCE_OPEN_RE.is_match(clean)
                || ATX_HEADING_LINE_RE.is_match(clean)
                || HR_LINE_RE.is_match(clean)
                || LIST_MARKER_RE.is_match(clean)
                || (clean.trim_start_matches([' ', '\t']).starts_with('>')
                    && leading_indent(clean) <= 3)
                || match_block_math(&rest[offset..]).is_some()
                || match_table(&rest[offset..]).is_some())
        {
            break;
        }
        offset += with_nl.len();
    }
    offset
}

pub fn stream(text: &str, live: bool) -> Vec<Block> {
    if !live {
        return completed_projection(text).blocks;
    }

    if refs(text) {
        return vec![Block {
            raw: text.to_owned(),
            src: heal(text),
            mode: BlockMode::Live,
            language: None,
            complete: None,
        }];
    }

    let tokens = lex_blocks(text);
    let Some(tail) = tokens.iter().rposition(|token| !token.is_space()) else {
        return vec![Block {
            raw: text.to_owned(),
            src: heal(text),
            mode: BlockMode::Live,
            language: None,
            complete: None,
        }];
    };

    let mut result: Vec<Block> = Vec::new();
    let mut index = 0usize;
    while index < tail {
        if tokens[index].is_space() {
            index += 1;
            continue;
        }
        let mut raw = tokens[index].raw().to_owned();
        let token_idx = index;
        while index + 1 < tail && tokens[index + 1].is_space() {
            index += 1;
            raw.push_str(tokens[index].raw());
        }

        if let LexToken::Code { text: code_text, lang, .. } = &tokens[token_idx] {
            result.push(Block {
                raw,
                src: code_text.clone(),
                mode: BlockMode::Code,
                language: language(lang.as_deref()),
                complete: Some(true),
            });
        } else {
            result.push(Block {
                raw: raw.clone(),
                src: raw,
                mode: BlockMode::Full,
                language: None,
                complete: None,
            });
        }

        index += 1;
    }

    let mut raw = String::new();
    for token in &tokens[tail..] {
        raw.push_str(token.raw());
    }

    match &tokens[tail] {
        LexToken::Code {
            raw: code_raw,
            text: code_text,
            lang,
        } => {
            if !open(code_raw) {
                result.push(Block {
                    raw,
                    src: code_text.clone(),
                    mode: BlockMode::Code,
                    language: language(lang.as_deref()),
                    complete: Some(true),
                });
            } else {
                result.push(Block {
                    raw,
                    src: open_code(code_raw),
                    mode: BlockMode::Code,
                    language: language(lang.as_deref()),
                    complete: None,
                });
            }
        }
        _ => {
            let src = heal(&raw);
            result.push(Block {
                raw,
                src,
                mode: BlockMode::Live,
                language: None,
                complete: None,
            });
        }
    }

    result
}

pub fn project(previous: Option<&Projection>, text: &str, live: bool) -> Projection {
    if !live {
        let caught_up = match previous {
            Some(prev) if prev.text == text => Some(prev.clone()),
            Some(prev) if text.starts_with(&prev.text) => Some(project(Some(prev), text, true)),
            _ => None,
        };

        let Some(current) = caught_up else {
            return completed_projection(text);
        };

        return Projection {
            text: text.to_owned(),
            blocks: current
                .blocks
                .into_iter()
                .map(|block| match block.mode {
                    BlockMode::Live => Block {
                        src: block.raw.clone(),
                        raw: block.raw,
                        mode: BlockMode::Full,
                        language: None,
                        complete: None,
                    },
                    BlockMode::Code if block.complete != Some(true) => Block {
                        complete: Some(true),
                        ..block
                    },
                    _ => block,
                })
                .collect(),
        };
    }

    let Some(prev) = previous.filter(|p| text.starts_with(&p.text)) else {
        return Projection {
            text: text.to_owned(),
            blocks: stream(text, live),
        };
    };

    let suffix = &text[prev.text.len()..];
    if suffix.is_empty() {
        return prev.clone();
    }

    let tail = prev.blocks.last();
    if let Some(tail_block) = tail
        && tail_block.mode == BlockMode::Code
        && tail_block.raw.contains('\n')
        && tail_block.complete != Some(true)
        && !closes_fence(&tail_block.raw, suffix)
    {
        let mut blocks = prev.blocks[..prev.blocks.len() - 1].to_vec();
        blocks.push(Block {
            raw: format!("{}{}", tail_block.raw, suffix),
            src: format!("{}{}", tail_block.src, suffix),
            ..tail_block.clone()
        });
        return Projection {
            text: text.to_owned(),
            blocks,
        };
    }

    // Marked freezes every block except the last one. Re-lexing that unstable tail
    // preserves block semantics without replaying the full streamed response.
    // Reference definitions are document-scoped, so they deliberately use the
    // full projection and can update earlier references.
    // Marked may normalize ambiguous tails (for example `- ` becomes `-\n`).
    // Without an exact source suffix there is no safe splice boundary.
    // An unfinished display-math block may span multiple apparent Markdown blocks;
    // its closing delimiter can change the meaning of already frozen blocks.
    if tail.is_none_or(|t| !prev.text.ends_with(&t.raw))
        || refs(text)
        || DISPLAY_MATH_TRIGGER_RE.is_match(text)
    {
        return Projection {
            text: text.to_owned(),
            blocks: stream(text, live),
        };
    }

    let tail_block = tail.unwrap();
    let mut blocks = prev.blocks[..prev.blocks.len() - 1].to_vec();
    let combined = format!("{}{}", tail_block.raw, suffix);
    blocks.extend(stream(&combined, live));
    Projection {
        text: text.to_owned(),
        blocks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_ui::components::markdown_projection::can_reuse_pending_block;

    fn live_block(raw: &str, src: &str) -> Block {
        Block {
            raw: raw.to_owned(),
            src: src.to_owned(),
            mode: BlockMode::Live,
            language: None,
            complete: None,
        }
    }

    fn full_block(raw: &str) -> Block {
        Block {
            raw: raw.to_owned(),
            src: raw.to_owned(),
            mode: BlockMode::Full,
            language: None,
            complete: None,
        }
    }

    fn code_block(raw: &str, src: &str, language: Option<&str>, complete: Option<bool>) -> Block {
        Block {
            raw: raw.to_owned(),
            src: src.to_owned(),
            mode: BlockMode::Code,
            language: language.map(str::to_owned),
            complete,
        }
    }

    #[test]
    fn heals_incomplete_emphasis_while_streaming() {
        assert_eq!(
            stream("hello **world", true),
            vec![live_block("hello **world", "hello **world**")]
        );
        assert_eq!(
            stream("say `code", true),
            vec![live_block("say `code", "say `code`")]
        );
    }

    #[test]
    fn preserves_math_and_intraword_emphasis() {
        let cases = [
            ("*foo*bar", "*foo*bar"),
            ("foo*bar", "foo*bar"),
            ("*foo*bar*baz", "*foo*bar*baz*"),
            (r"\(P(x_{t+1})\)", r"\(P(x_{t+1})\)"),
            (r"\(w^{*}\) and *next", r"\(w^{*}\) and *next*"),
        ];
        for (raw, src) in cases {
            assert_eq!(stream(raw, true), vec![live_block(raw, src)], "case: {raw}");
        }
    }

    #[test]
    fn keeps_display_math_block_with_blank_line_in_one_stable_block() {
        assert_eq!(
            stream("$$\na\n\nb\n$$\n\nafter", true),
            vec![full_block("$$\na\n\nb\n$$\n\n"), live_block("after", "after")]
        );
    }

    #[test]
    fn keeps_incomplete_links_non_clickable_until_they_finish() {
        assert_eq!(
            stream("see [docs](https://example.com/gu", true),
            vec![live_block("see [docs](https://example.com/gu", "see docs")]
        );
    }

    #[test]
    fn splits_unfinished_trailing_code_fence_from_stable_content() {
        assert_eq!(
            stream("before\n\n```ts\nconst x = 1", true),
            vec![
                full_block("before\n\n"),
                code_block("```ts\nconst x = 1", "const x = 1", Some("ts"), None),
            ]
        );
    }

    #[test]
    fn fully_parses_code_fence_once_it_closes() {
        let text = "before\n\n```ts\nconst x = 1\n```";
        assert_eq!(
            stream(text, true),
            vec![
                full_block("before\n\n"),
                code_block("```ts\nconst x = 1\n```", "const x = 1", Some("ts"), Some(true)),
            ]
        );
    }

    #[test]
    fn keeps_completed_code_fence_in_worker_rendered_code_mode_when_prose_follows() {
        assert_eq!(
            stream("```ts\nconst x = 1\n```\n\nafter", true),
            vec![
                code_block(
                    "```ts\nconst x = 1\n```\n\n",
                    "const x = 1",
                    Some("ts"),
                    Some(true)
                ),
                live_block("after", "after"),
            ]
        );
    }

    #[test]
    fn freezes_completed_top_level_blocks_and_only_keeps_tail_live() {
        assert_eq!(
            stream("# Plan\n\nFinished paragraph.\n\n- live item", true),
            vec![
                full_block("# Plan\n\n"),
                full_block("Finished paragraph.\n\n"),
                live_block("- live item", "- live item"),
            ]
        );
    }

    #[test]
    fn keeps_growing_table_together_until_later_block_freezes_it() {
        assert_eq!(
            stream("| a | b |\n|---|---|\n| 1 | 2 |", true),
            vec![live_block(
                "| a | b |\n|---|---|\n| 1 | 2 |",
                "| a | b |\n|---|---|\n| 1 | 2 |"
            )]
        );
    }

    #[test]
    fn reprojects_non_prefix_replacements_from_current_content() {
        assert_eq!(
            stream("# Replacement\n\nNew body", true),
            vec![full_block("# Replacement\n\n"), live_block("New body", "New body")]
        );
    }

    #[test]
    fn reprojects_truncation_without_retaining_removed_blocks() {
        assert_eq!(
            stream("Only the restored prefix", true),
            vec![live_block(
                "Only the restored prefix",
                "Only the restored prefix"
            )]
        );
    }

    #[test]
    fn shifts_later_blocks_when_earlier_block_is_inserted() {
        assert_eq!(
            stream("# Inserted\n\nFirst body\n\nSecond body", true),
            vec![
                full_block("# Inserted\n\n"),
                full_block("First body\n\n"),
                live_block("Second body", "Second body"),
            ]
        );
    }

    #[test]
    fn keeps_reference_style_markdown_as_one_block() {
        let text = "[docs][1]\n\n[1]: https://example.com";
        assert_eq!(stream(text, true), vec![live_block(text, text)]);
    }

    #[test]
    fn keeps_compact_and_indented_reference_definitions_with_their_uses() {
        let text = "[docs]\n\n   [docs]:/guide";
        assert_eq!(stream(text, true), vec![live_block(text, text)]);
    }

    #[test]
    fn keeps_multiline_reference_definitions_with_their_uses() {
        let text = "[docs][id]\n\n[id]:\n  /guide";
        assert_eq!(stream(text, true), vec![live_block(text, text)]);
    }

    #[test]
    fn uses_only_language_portion_of_fence_metadata() {
        assert_eq!(
            stream("```ts title=example\nconst x = 1", true),
            vec![code_block(
                "```ts title=example\nconst x = 1",
                "const x = 1",
                Some("ts"),
                None
            )]
        );
    }

    #[test]
    fn preserves_trailing_newlines_in_open_code_fences() {
        assert_eq!(
            stream("```ts\nconst x = 1\n", true),
            vec![code_block(
                "```ts\nconst x = 1\n",
                "const x = 1\n",
                Some("ts"),
                None
            )]
        );
    }

    #[test]
    fn only_reuses_pending_blocks_with_compatible_identity_and_content() {
        assert!(!can_reuse_pending_block(
            Some((BlockMode::Full, "First\n\n")),
            &Block {
                mode: BlockMode::Full,
                raw: "# Inserted\n\n".to_owned(),
                src: String::new(),
                language: None,
                complete: None,
            }
        ));
        assert!(can_reuse_pending_block(
            Some((BlockMode::Code, "```ts\none")),
            &Block {
                mode: BlockMode::Code,
                raw: "```ts\none two".to_owned(),
                src: String::new(),
                language: None,
                complete: None,
            }
        ));
        assert!(can_reuse_pending_block(
            Some((BlockMode::Live, "partial")),
            &Block {
                mode: BlockMode::Live,
                raw: "partial text".to_owned(),
                src: String::new(),
                language: None,
                complete: None,
            }
        ));
        assert!(!can_reuse_pending_block(
            Some((BlockMode::Code, "```ts\none")),
            &Block {
                mode: BlockMode::Live,
                raw: "one".to_owned(),
                src: String::new(),
                language: None,
                complete: None,
            }
        ));
    }

    #[test]
    fn appends_plain_code_deltas_without_reprojecting_frozen_blocks() {
        let previous = project(None, "# Plan\n\n```ts\nconst one = 1\n", true);
        let next = project(Some(&previous), &format!("{}const two = 2\n", previous.text), true);

        assert_eq!(next.blocks[0], previous.blocks[0]);
        assert_eq!(
            next.blocks.last(),
            Some(&code_block(
                "```ts\nconst one = 1\nconst two = 2\n",
                "const one = 1\nconst two = 2\n",
                Some("ts"),
                None
            ))
        );
    }

    #[test]
    fn reprojects_only_unstable_prose_tail() {
        let previous = project(None, "# Plan\n\nFirst paragraph\n\nSecond", true);
        let next = project(
            Some(&previous),
            &format!("{} paragraph\n\nThird", previous.text),
            true,
        );

        assert_eq!(next.blocks[0], previous.blocks[0]);
        assert_eq!(next.blocks[1], previous.blocks[1]);
        assert_eq!(
            &next.blocks[2..],
            &[full_block("Second paragraph\n\n"), live_block("Third", "Third")]
        );
    }

    #[test]
    fn reprojects_full_document_when_reference_definition_arrives() {
        let previous = project(None, "# Links\n\nRead [docs][guide]", true);
        let next = project(
            Some(&previous),
            &format!("{}\n\n[guide]: /docs", previous.text),
            true,
        );

        assert_eq!(next.blocks, vec![live_block(&next.text, &next.text)]);
    }

    #[test]
    fn reprojects_multiline_display_math_with_delimiters() {
        for delimiter in ["$", "$$"] {
            let text = format!("before\n\n{delimiter}\nx\n\ny\n{delimiter}\n\nafter");
            for delta in [1usize, 2, 3, 7] {
                let mut previous: Option<Projection> = None;
                let mut end = delta;
                while end < text.len() + delta {
                    let current = &text[..end.min(text.len())];
                    let next = project(previous.as_ref(), current, true);
                    assert_eq!(
                        next.blocks,
                        project(None, current, true).blocks,
                        "delimiter={delimiter}, delta={delta}, end={end}"
                    );
                    previous = Some(next);
                    end += delta;
                }
            }
        }
    }

    #[test]
    fn matches_stateless_projection_across_provider_delta_sizes() {
        let text = [
            "# Plan",
            "",
            "A paragraph with **emphasis** and `code`.",
            "",
            "- first",
            "- second",
            "",
            "| a | b |",
            "|---|---|",
            "| 1 | 2 |",
            "",
            "$$",
            "a + b",
            "$$",
            "",
            "```ts",
            "const value = 1",
            "```",
            "",
            "Read [docs][guide]",
            "",
            "[guide]: /docs",
        ]
        .join("\n");

        for delta in [1usize, 3, 17, 64] {
            let mut incremental: Option<Projection> = None;
            let mut end = delta;
            while end < text.len() + delta {
                let current = &text[..end.min(text.len())];
                let next = project(incremental.as_ref(), current, true);
                assert_eq!(
                    next.blocks,
                    project(None, current, true).blocks,
                    "delta={delta}, end={end}"
                );
                incremental = Some(next);
                end += delta;
            }
        }
    }

    #[test]
    fn finalizes_only_live_tail_when_streaming_stops() {
        let live = project(None, "# Plan\n\nFinished paragraph.\n\n- final item", true);
        let final_proj = project(Some(&live), &live.text, false);

        assert_eq!(final_proj.blocks[0], live.blocks[0]);
        assert_eq!(final_proj.blocks[1], live.blocks[1]);
        assert_eq!(final_proj.blocks[2], full_block("- final item"));
    }

    #[test]
    fn catches_up_paced_text_before_finalizing() {
        let live = project(None, "# Plan\n\nFinished paragraph.\n\n- final", true);
        let final_proj = project(Some(&live), &format!("{} item", live.text), false);

        assert!(can_reuse_pending_block(
            Some((live.blocks[0].mode, &live.blocks[0].raw)),
            &final_proj.blocks[0]
        ));
        assert!(can_reuse_pending_block(
            Some((live.blocks[1].mode, &live.blocks[1].raw)),
            &final_proj.blocks[1]
        ));
        assert_eq!(final_proj.blocks[2], full_block("- final item"));
    }

    #[test]
    fn completes_open_code_block_when_streaming_stops() {
        let live = project(None, "```ts\nconst value = 1", true);
        let final_proj = project(Some(&live), &live.text, false);

        assert_eq!(
            final_proj.blocks,
            vec![code_block(
                "```ts\nconst value = 1",
                "const value = 1",
                Some("ts"),
                Some(true)
            )]
        );
    }

    #[test]
    fn does_not_add_blank_line_before_first_streamed_code() {
        let previous = project(None, "```ts\n", true);
        let next = project(Some(&previous), &format!("{}const x = 1", previous.text), true);

        assert_eq!(
            next.blocks.last(),
            Some(&code_block(
                "```ts\nconst x = 1",
                "const x = 1",
                Some("ts"),
                None
            ))
        );
    }

    #[test]
    fn closes_code_fences_split_across_provider_deltas() {
        let open = project(None, "```ts\nconst x = 1\n", true);
        let one = project(Some(&open), &format!("{}`", open.text), true);
        let two = project(Some(&one), &format!("{}`", one.text), true);
        let closed = project(Some(&two), &format!("{}`", two.text), true);
        let prose = project(Some(&closed), &format!("{}\nafter", closed.text), true);

        assert_eq!(
            closed.blocks.last(),
            Some(&code_block(
                "```ts\nconst x = 1\n```",
                "const x = 1",
                Some("ts"),
                Some(true)
            ))
        );
        assert_eq!(
            prose.blocks,
            vec![
                code_block(
                    "```ts\nconst x = 1\n```\n",
                    "const x = 1",
                    Some("ts"),
                    Some(true)
                ),
                live_block("after", "after"),
            ]
        );
    }

    #[test]
    fn closes_tilde_fences_split_across_provider_deltas() {
        let open = project(None, "~~~ts\nconst x = 1\n", true);
        let one = project(Some(&open), &format!("{}~", open.text), true);
        let two = project(Some(&one), &format!("{}~", one.text), true);
        let closed = project(Some(&two), &format!("{}~", two.text), true);

        assert_eq!(
            closed.blocks.last(),
            Some(&code_block(
                "~~~ts\nconst x = 1\n~~~",
                "const x = 1",
                Some("ts"),
                Some(true)
            ))
        );
    }
}
