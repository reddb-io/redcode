//! Editorial Markdown + `ReviewReport` + LaTeX math parser and GPUI renderer with inline
//! **bold**, `code`, `$...$` / `\(...\)` inline math, and `$$...$$` / `\[...\]` display math.

use crate::icons::{RcIcon, icon_button};
use crate::syntax::{SyntaxPalette, highlight_source};
use redcode_app::ui::context::marked_base::{ExtensionLevel, GenericToken, MarkedExtension};
use redcode_app::ui::context::marked_parser::markdown_math;
use redcode_client::{ReviewReport, ReviewSeverity, ReviewVerdict};
use reddb_design_system_gpui::{
    Appearance, TextRole,
    app::Pill,
    base::{Badge, Card, MathExpression, Text, Tone},
    gpui::{
        AnyElement, ClipboardItem, FontStyle, FontWeight, HighlightStyle, InteractiveElement as _,
        IntoElement as _, MouseButton, ParentElement as _, SharedString,
        StatefulInteractiveElement as _, StrikethroughStyle, Styled as _, StyledText,
        UnderlineStyle, div, px,
    },
};
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::{Arc, LazyLock, RwLock};

const MD_CACHE_MAX_ENTRIES: usize = 256;
const MD_CACHE_MAX_BYTES: usize = 2 * 1024 * 1024;
const MD_INLINE_CACHE_MAX_ENTRIES: usize = 512;
const MD_INLINE_CACHE_MAX_BYTES: usize = 512 * 1024;

type Hash128Key = (u64, u64, usize);

struct BoundedBlockCache {
    entries: HashMap<Hash128Key, Arc<Vec<MarkdownBlock>>>,
    stored_bytes: usize,
}

struct BoundedInlineCache {
    entries: HashMap<Hash128Key, Arc<Vec<InlineRun>>>,
    stored_bytes: usize,
}

static MD_BLOCK_CACHE: LazyLock<RwLock<BoundedBlockCache>> = LazyLock::new(|| {
    RwLock::new(BoundedBlockCache {
        entries: HashMap::new(),
        stored_bytes: 0,
    })
});

static MD_INLINE_CACHE: LazyLock<RwLock<BoundedInlineCache>> = LazyLock::new(|| {
    RwLock::new(BoundedInlineCache {
        entries: HashMap::new(),
        stored_bytes: 0,
    })
});

fn hash128_key(text: &str) -> Hash128Key {
    let mut h1 = DefaultHasher::new();
    text.hash(&mut h1);
    let mut h2 = DefaultHasher::new();
    0x9e37_79b9_7f4a_7c15u64.hash(&mut h2);
    text.hash(&mut h2);
    (h1.finish(), h2.finish(), text.len())
}

fn parse_markdown_blocks_cached(text: &str) -> Arc<Vec<MarkdownBlock>> {
    let key = hash128_key(text);
    if let Ok(cache) = MD_BLOCK_CACHE.read()
        && let Some(cached_blocks) = cache.entries.get(&key)
    {
        return Arc::clone(cached_blocks);
    }
    let parsed = Arc::new(parse_markdown_blocks(text));
    if let Ok(mut cache) = MD_BLOCK_CACHE.write() {
        if cache.entries.len() >= MD_CACHE_MAX_ENTRIES
            || cache.stored_bytes + text.len() > MD_CACHE_MAX_BYTES
        {
            cache.entries.clear();
            cache.stored_bytes = 0;
        }
        cache.stored_bytes += text.len();
        cache.entries.insert(key, Arc::clone(&parsed));
    }
    parsed
}

fn parse_inline_runs_cached(input: &str) -> Arc<Vec<InlineRun>> {
    let key = hash128_key(input);
    if let Ok(cache) = MD_INLINE_CACHE.read()
        && let Some(cached_runs) = cache.entries.get(&key)
    {
        return Arc::clone(cached_runs);
    }
    let parsed = Arc::new(parse_inline_runs(input));
    if let Ok(mut cache) = MD_INLINE_CACHE.write() {
        if cache.entries.len() >= MD_INLINE_CACHE_MAX_ENTRIES
            || cache.stored_bytes + input.len() > MD_INLINE_CACHE_MAX_BYTES
        {
            cache.entries.clear();
            cache.stored_bytes = 0;
        }
        cache.stored_bytes += input.len();
        cache.entries.insert(key, Arc::clone(&parsed));
    }
    parsed
}

/// Clears cached Markdown blocks & inline runs when switching sessions to bound memory.
pub fn clear_markdown_caches() {
    if let Ok(mut cache) = MD_BLOCK_CACHE.write() {
        cache.entries.clear();
        cache.entries.shrink_to_fit();
        cache.stored_bytes = 0;
    }
    if let Ok(mut cache) = MD_INLINE_CACHE.write() {
        cache.entries.clear();
        cache.entries.shrink_to_fit();
        cache.stored_bytes = 0;
    }
}

/// Pre-warms the shared Markdown block & inline caches from a background worker thread so
/// the GPUI UI thread hits O(1) read locks during frame rendering.
pub fn prewarm_markdown_cache(text: &str) {
    if text.is_empty() {
        return;
    }
    let blocks = parse_markdown_blocks_cached(text);
    for block in blocks.iter() {
        match block {
            MarkdownBlock::Paragraph(p) | MarkdownBlock::Quote(p) => {
                let _ = parse_inline_runs_cached(p);
            }
            MarkdownBlock::OrderedList(items) => {
                for (_, item) in items {
                    let _ = parse_inline_runs_cached(item);
                }
            }
            MarkdownBlock::BulletList(items) => {
                for item in items {
                    let _ = parse_inline_runs_cached(item);
                }
            }
            MarkdownBlock::Table { headers, rows } => {
                for h in headers {
                    let _ = parse_inline_runs_cached(h);
                }
                for row in rows {
                    for cell in row {
                        let _ = parse_inline_runs_cached(cell);
                    }
                }
            }
            _ => {}
        }
    }
}

static MATH_EXTENSION: LazyLock<MarkedExtension> = LazyLock::new(markdown_math);

fn try_block_math_token(src: &str) -> Option<GenericToken> {
    MATH_EXTENSION
        .extensions
        .iter()
        .filter(|ext| ext.level == ExtensionLevel::Block)
        .find_map(|ext| (ext.tokenizer)(src))
}

fn try_inline_math_token(src: &str) -> Option<GenericToken> {
    MATH_EXTENSION
        .extensions
        .iter()
        .filter(|ext| ext.level == ExtensionLevel::Inline)
        .find_map(|ext| (ext.tokenizer)(src))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkdownBlock {
    Heading { level: u8, text: String },
    Code { language: Option<String>, code: String },
    Math { expression: String, display: bool },
    Review(ReviewReport),
    Table { headers: Vec<String>, rows: Vec<Vec<String>> },
    Rule,
    BulletList(Vec<String>),
    OrderedList(Vec<(usize, String)>),
    Quote(String),
    Paragraph(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InlineRun {
    Text(String),
    Bold(String),
    Italic(String),
    Strikethrough(String),
    Code(String),
    Link { label: String, url: String },
    Math { expression: String, display: bool },
}

/// Parses a block-level `$$...$$`, `$...$`, or `\[...\]` LaTeX math block starting at `lines[start]`.
fn parse_math_block_at(lines: &[&str], start: usize) -> Option<(MarkdownBlock, usize)> {
    let trimmed = lines[start].trim();

    // Single-line `$$...$$` display math validated by `redcode_app`'s `markdown_math` tokenizer.
    if trimmed.starts_with("$$")
        && !trimmed.starts_with("$$$")
        && let Some(tok) = try_inline_math_token(trimmed)
        && tok.raw.len() == trimmed.len()
        && tok.display_mode
        && !tok.text.is_empty()
    {
        return Some((
            MarkdownBlock::Math {
                expression: tok.text,
                display: true,
            },
            start + 1,
        ));
    }

    // Multi-line `$$\n...\n$$` or `$\n...\n$` block math via `redcode_app`'s `blockKatex`.
    if trimmed == "$$" || trimmed == "$" {
        for (end, line) in lines.iter().enumerate().skip(start + 1) {
            if line.trim() == trimmed {
                let mut candidate = String::new();
                candidate.push_str(trimmed);
                candidate.push('\n');
                for inner in &lines[(start + 1)..end] {
                    candidate.push_str(inner);
                    candidate.push('\n');
                }
                candidate.push_str(trimmed);
                if let Some(tok) = try_block_math_token(&candidate)
                    && !tok.text.is_empty()
                {
                    return Some((
                        MarkdownBlock::Math {
                            expression: tok.text,
                            display: tok.display_mode,
                        },
                        end + 1,
                    ));
                }
                return None;
            }
        }
        return None;
    }

    // Multi-line `$$ expr\n...\nexpr $$` display math where opening delimiter shares the first line.
    if let Some(first_rest) = trimmed.strip_prefix("$$")
        && !trimmed.starts_with("$$$")
        && !trimmed.ends_with("$$")
    {
        for (end, line) in lines.iter().enumerate().skip(start + 1) {
            if let Some(last_rest) = line.trim().strip_suffix("$$") {
                let mut parts: Vec<&str> = Vec::new();
                if !first_rest.trim().is_empty() {
                    parts.push(first_rest.trim());
                }
                parts.extend_from_slice(&lines[(start + 1)..end]);
                if !last_rest.trim().is_empty() {
                    parts.push(last_rest.trim());
                }
                let expression = parts.join("\n").trim().to_owned();
                if !expression.is_empty() {
                    return Some((
                        MarkdownBlock::Math {
                            expression,
                            display: true,
                        },
                        end + 1,
                    ));
                }
                return None;
            }
        }
        return None;
    }

    // Single-line `\[...\]` display math block.
    if let Some(after_open) = trimmed.strip_prefix("\\[") {
        if let Some(inner) = after_open.strip_suffix("\\]") {
            let expression = inner.trim();
            if !expression.is_empty() {
                return Some((
                    MarkdownBlock::Math {
                        expression: expression.to_owned(),
                        display: true,
                    },
                    start + 1,
                ));
            }
            return None;
        }

        // Multi-line `\[\n...\n\]` display math block.
        for (end, line) in lines.iter().enumerate().skip(start + 1) {
            if let Some(last_rest) = line.trim().strip_suffix("\\]") {
                let mut parts: Vec<&str> = Vec::new();
                if !after_open.trim().is_empty() {
                    parts.push(after_open.trim());
                }
                parts.extend_from_slice(&lines[(start + 1)..end]);
                if !last_rest.trim().is_empty() {
                    parts.push(last_rest.trim());
                }
                let expression = parts.join("\n").trim().to_owned();
                if !expression.is_empty() {
                    return Some((
                        MarkdownBlock::Math {
                            expression,
                            display: true,
                        },
                        end + 1,
                    ));
                }
                return None;
            }
        }
    }

    None
}

fn is_horizontal_rule(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.len() < 3 {
        return false;
    }
    let first = trimmed.as_bytes()[0];
    matches!(first, b'-' | b'*' | b'_')
        && trimmed.bytes().all(|b| b == first || b == b' ')
        && trimmed.bytes().filter(|&b| b == first).count() >= 3
}

fn split_table_cells(line: &str) -> Vec<String> {
    let trimmed = line.trim();
    let inner = trimmed
        .strip_prefix('|')
        .unwrap_or(trimmed)
        .strip_suffix('|')
        .unwrap_or(trimmed.strip_prefix('|').unwrap_or(trimmed));
    inner.split('|').map(|c| c.trim().to_owned()).collect()
}

fn is_table_separator(line: &str) -> bool {
    let trimmed = line.trim();
    if !trimmed.contains('|') && !trimmed.contains('-') {
        return false;
    }
    let cells = split_table_cells(trimmed);
    !cells.is_empty()
        && cells.iter().all(|c| {
            let s = c.trim();
            !s.is_empty()
                && s.bytes().all(|b| matches!(b, b'-' | b':'))
                && s.bytes().any(|b| b == b'-')
        })
}

/// Parses assistant Markdown text into structured blocks, promoting valid fenced `ReviewReport`
/// JSON blocks into native review cards, GFM tables, and `$$...$$` / `\[...\]` math blocks.
pub fn parse_markdown_blocks(input: &str) -> Vec<MarkdownBlock> {
    let mut blocks = Vec::new();
    let lines: Vec<&str> = input.lines().collect();
    let mut i = 0;

    while i < lines.len() {
        let trimmed = lines[i].trim();
        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        if let Some((fence, rest)) = trimmed
            .strip_prefix("```")
            .map(|r| ("```", r))
            .or_else(|| trimmed.strip_prefix("~~~").map(|r| ("~~~", r)))
        {
            let lang = rest.trim();
            let language = if lang.is_empty() {
                None
            } else {
                Some(lang.to_owned())
            };
            i += 1;
            let mut code_lines = Vec::new();
            while i < lines.len() && !lines[i].trim().starts_with(fence) {
                code_lines.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            let code = code_lines.join("\n");
            let maybe_json = language
                .as_deref()
                .is_none_or(|l| l.eq_ignore_ascii_case("json"));
            if maybe_json
                && let Ok(report) = serde_json::from_str::<ReviewReport>(code.trim())
            {
                blocks.push(MarkdownBlock::Review(report));
            } else {
                blocks.push(MarkdownBlock::Code { language, code });
            }
            continue;
        }

        if let Some((math_block, next_i)) = parse_math_block_at(&lines, i) {
            blocks.push(math_block);
            i = next_i;
            continue;
        }

        if is_horizontal_rule(trimmed) {
            blocks.push(MarkdownBlock::Rule);
            i += 1;
            continue;
        }

        if trimmed.contains('|')
            && i + 1 < lines.len()
            && is_table_separator(lines[i + 1])
        {
            let headers = split_table_cells(trimmed);
            i += 2;
            let mut rows = Vec::new();
            while i < lines.len() {
                let row_line = lines[i].trim();
                if row_line.is_empty() || !row_line.contains('|') {
                    break;
                }
                rows.push(split_table_cells(row_line));
                i += 1;
            }
            blocks.push(MarkdownBlock::Table { headers, rows });
            continue;
        }

        if let Some(text) = trimmed
            .strip_prefix("###### ")
            .or_else(|| trimmed.strip_prefix("##### "))
            .or_else(|| trimmed.strip_prefix("#### "))
        {
            blocks.push(MarkdownBlock::Heading {
                level: 4,
                text: text.trim().to_owned(),
            });
            i += 1;
            continue;
        }
        if let Some(text) = trimmed.strip_prefix("### ") {
            blocks.push(MarkdownBlock::Heading {
                level: 3,
                text: text.trim().to_owned(),
            });
            i += 1;
            continue;
        }
        if let Some(text) = trimmed.strip_prefix("## ") {
            blocks.push(MarkdownBlock::Heading {
                level: 2,
                text: text.trim().to_owned(),
            });
            i += 1;
            continue;
        }
        if let Some(text) = trimmed.strip_prefix("# ") {
            blocks.push(MarkdownBlock::Heading {
                level: 1,
                text: text.trim().to_owned(),
            });
            i += 1;
            continue;
        }

        if trimmed.starts_with("> ") || trimmed == ">" {
            let mut quote_lines = Vec::new();
            while i < lines.len() {
                let t = lines[i].trim();
                if let Some(rest) = t.strip_prefix("> ") {
                    quote_lines.push(rest);
                    i += 1;
                } else if t == ">" {
                    quote_lines.push("");
                    i += 1;
                } else {
                    break;
                }
            }
            blocks.push(MarkdownBlock::Quote(quote_lines.join("\n")));
            continue;
        }

        if let Some((num, _)) = parse_ordered_list_item(trimmed) {
            let mut items = Vec::new();
            let mut next_num = num;
            while i < lines.len() {
                if let Some((n, item)) = parse_ordered_list_item(lines[i].trim()) {
                    items.push((n, item.to_owned()));
                    next_num = n + 1;
                    i += 1;
                } else {
                    break;
                }
            }
            let _ = next_num;
            blocks.push(MarkdownBlock::OrderedList(items));
            continue;
        }

        if parse_bullet_list_item(trimmed).is_some() {
            let mut items = Vec::new();
            while i < lines.len() {
                if let Some(item) = parse_bullet_list_item(lines[i].trim()) {
                    items.push(item.to_owned());
                    i += 1;
                } else {
                    break;
                }
            }
            blocks.push(MarkdownBlock::BulletList(items));
            continue;
        }

        let mut para = Vec::new();
        while i < lines.len() {
            let t = lines[i].trim();
            if t.is_empty()
                || t.starts_with("```")
                || t.starts_with("~~~")
                || t.starts_with("# ")
                || t.starts_with("## ")
                || t.starts_with("### ")
                || t.starts_with("#### ")
                || t.starts_with("> ")
                || is_horizontal_rule(t)
                || is_list_item(t).is_some()
                || (t.contains('|') && i + 1 < lines.len() && is_table_separator(lines[i + 1]))
                || (!para.is_empty() && parse_math_block_at(&lines, i).is_some())
            {
                break;
            }
            para.push(lines[i]);
            i += 1;
        }
        if !para.is_empty() {
            blocks.push(MarkdownBlock::Paragraph(para.join("\n")));
        }
    }

    blocks
}

fn parse_bullet_list_item(line: &str) -> Option<&str> {
    line.strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))
        .map(str::trim)
}

fn parse_ordered_list_item(line: &str) -> Option<(usize, &str)> {
    let bytes = line.as_bytes();
    let mut digits = 0;
    while digits < bytes.len() && bytes[digits].is_ascii_digit() {
        digits += 1;
    }
    if digits > 0 && bytes.get(digits) == Some(&b'.') && bytes.get(digits + 1) == Some(&b' ') {
        let num = line[..digits].parse::<usize>().unwrap_or(1);
        return Some((num, line[digits + 2..].trim()));
    }
    None
}

fn is_list_item(line: &str) -> Option<&str> {
    parse_bullet_list_item(line).or_else(|| parse_ordered_list_item(line).map(|(_, s)| s))
}

fn match_inline_bracket_math(src: &str) -> Option<(usize, &str)> {
    if !src.starts_with("\\[") {
        return None;
    }
    let bytes = src.as_bytes();
    let mut i = 2usize;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            return None;
        }
        if bytes[i] == b'\\' {
            if bytes.get(i + 1) == Some(&b']') {
                let inner = src[2..i].trim();
                if inner.is_empty() {
                    return None;
                }
                return Some((i + 2, inner));
            }
            if i + 1 >= bytes.len() {
                return None;
            }
            let next_ch = src[i + 1..].chars().next()?;
            if next_ch == '\n' || next_ch == '\r' {
                return None;
            }
            i += 1 + next_ch.len_utf8();
        } else {
            let ch = src[i..].chars().next()?;
            i += ch.len_utf8();
        }
    }
    None
}

/// Parses inline `**bold**`, `` `code` ``, `$...$`, `$$...$$`, `\(...\)`, and `\[...\]` runs
/// using `redcode_app::ui::context::marked_parser::markdown_math`.
pub fn parse_inline_runs(input: &str) -> Vec<InlineRun> {
    let mut runs = Vec::new();
    let mut text_buf = String::new();
    let bytes = input.as_bytes();
    let mut i = 0;

    let flush_text = |runs: &mut Vec<InlineRun>, buf: &mut String| {
        if !buf.is_empty() {
            runs.push(InlineRun::Text(std::mem::take(buf)));
        }
    };

    while i < bytes.len() {
        // Inline code spans take precedence over math delimiters (e.g. `` `$x$` ``).
        if bytes[i] == b'`'
            && let Some(end_rel) = input[i + 1..].find('`')
            && end_rel > 0
        {
            flush_text(&mut runs, &mut text_buf);
            runs.push(InlineRun::Code(input[i + 1..i + 1 + end_rel].to_owned()));
            i += 1 + end_rel + 1;
            continue;
        }
        if input[i..].starts_with("**")
            && let Some(end_rel) = input[i + 2..].find("**")
            && end_rel > 0
        {
            flush_text(&mut runs, &mut text_buf);
            runs.push(InlineRun::Bold(input[i + 2..i + 2 + end_rel].to_owned()));
            i += 2 + end_rel + 2;
            continue;
        }
        if bytes[i] == b'*'
            && !input[i..].starts_with("**")
            && bytes.get(i + 1).is_some_and(|b| !b.is_ascii_whitespace())
            && let Some(end_rel) = input[i + 1..].find('*')
            && end_rel > 0
        {
            flush_text(&mut runs, &mut text_buf);
            runs.push(InlineRun::Italic(input[i + 1..i + 1 + end_rel].to_owned()));
            i += 1 + end_rel + 1;
            continue;
        }
        if input[i..].starts_with("~~")
            && let Some(end_rel) = input[i + 2..].find("~~")
            && end_rel > 0
        {
            flush_text(&mut runs, &mut text_buf);
            runs.push(InlineRun::Strikethrough(
                input[i + 2..i + 2 + end_rel].to_owned(),
            ));
            i += 2 + end_rel + 2;
            continue;
        }
        if bytes[i] == b'['
            && let Some(close_bracket) = input[i + 1..].find("](")
            && close_bracket > 0
            && let Some(close_paren) = input[i + 1 + close_bracket + 2..].find(')')
        {
            let label = &input[i + 1..i + 1 + close_bracket];
            let url = &input[i + 1 + close_bracket + 2..i + 1 + close_bracket + 2 + close_paren];
            if !label.contains('\n') && !url.contains('\n') {
                flush_text(&mut runs, &mut text_buf);
                runs.push(InlineRun::Link {
                    label: label.to_owned(),
                    url: url.trim().to_owned(),
                });
                i += 1 + close_bracket + 2 + close_paren + 1;
                continue;
            }
        }
        // Respect escaped `\$` so `\$x$` stays literal text rather than starting inline math.
        if input[i..].starts_with("\\$") {
            text_buf.push('$');
            i += 2;
            continue;
        }
        // Fast-path: only invoke math tokenizers when standing on `$` or `\`, avoiding
        // O(N^2) per-character scanner calls across long plain-text paragraphs.
        if bytes[i] == b'$' || bytes[i] == b'\\' {
            if let Some(tok) = try_inline_math_token(&input[i..])
                && !tok.raw.is_empty()
            {
                flush_text(&mut runs, &mut text_buf);
                runs.push(InlineRun::Math {
                    expression: tok.text,
                    display: tok.display_mode,
                });
                i += tok.raw.len();
                continue;
            }
            if bytes[i] == b'\\'
                && let Some((raw_len, inner)) = match_inline_bracket_math(&input[i..])
            {
                flush_text(&mut runs, &mut text_buf);
                runs.push(InlineRun::Math {
                    expression: inner.to_owned(),
                    display: true,
                });
                i += raw_len;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap();
        text_buf.push(ch);
        i += ch.len_utf8();
    }

    flush_text(&mut runs, &mut text_buf);
    runs
}

fn render_math_block(a: &Appearance, expression: String, display: bool) -> AnyElement {
    let p = a.palette();
    let s = a.spatial();
    let math = MathExpression::new(a, expression).display(display);
    if display {
        div()
            .w_full()
            .rounded(a.panel_radius())
            .border_1()
            .border_color(p.border.gpui())
            .bg(p.sunken.gpui())
            .px(s.inset_md())
            .child(math)
            .into_any_element()
    } else {
        math.into_any_element()
    }
}

fn render_inline_slice(a: &Appearance, runs: &[InlineRun], muted: bool) -> AnyElement {
    let p = a.palette();
    let base_color = if muted {
        p.muted.gpui()
    } else {
        p.ink.gpui()
    };

    // Fast path: when there are no clickable links or inline math expressions, render a single
    // zero-entity `StyledText` run (preserves 2.2ms scroll performance).
    let has_interactive_or_math = runs
        .iter()
        .any(|r| matches!(r, InlineRun::Link { .. } | InlineRun::Math { .. }));

    if has_interactive_or_math {
        let mut row = div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_baseline()
            .gap_x(px(2.))
            .text_size(px(13.5))
            .line_height(px(22.))
            .text_color(base_color);
        for (idx, run) in runs.iter().enumerate() {
            match run {
                InlineRun::Link { label, url } => {
                    let href = url.clone();
                    row = row.child(
                        div()
                            .id(SharedString::from(format!("md-lnk-{idx}-{href}")))
                            .text_color(p.primary.gpui())
                            .underline()
                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                if !href.is_empty() {
                                    cx.open_url(&href);
                                }
                            })
                            .child(label.clone()),
                    );
                }
                InlineRun::Math { expression, .. } => {
                    row = row.child(MathExpression::new(a, expression.clone()).display(false));
                }
                InlineRun::Code(content) => {
                    row = row.child(
                        div()
                            .px(px(4.))
                            .rounded(px(4.))
                            .bg(p.raised.gpui())
                            .font_family(a.mono_family())
                            .text_size(px(12.5))
                            .text_color(p.ink.gpui())
                            .child(content.clone()),
                    );
                }
                InlineRun::Bold(content) => {
                    row = row.child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.ink.gpui())
                            .child(content.clone()),
                    );
                }
                InlineRun::Italic(content) => {
                    row = row.child(div().italic().child(content.clone()));
                }
                InlineRun::Strikethrough(content) => {
                    row = row.child(div().line_through().text_color(p.muted.gpui()).child(content.clone()));
                }
                InlineRun::Text(text) => {
                    if !text.is_empty() {
                        row = row.child(text.clone());
                    }
                }
            }
        }
        return row.into_any_element();
    }

    let mut plain = String::new();
    let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::new();

    for run in runs {
        match run {
            InlineRun::Text(text) => {
                plain.push_str(text);
            }
            InlineRun::Bold(content) => {
                let start = plain.len();
                plain.push_str(content);
                let end = plain.len();
                highlights.push((
                    start..end,
                    HighlightStyle {
                        font_weight: Some(FontWeight::SEMIBOLD),
                        color: Some(p.ink.gpui()),
                        ..Default::default()
                    },
                ));
            }
            InlineRun::Italic(content) => {
                let start = plain.len();
                plain.push_str(content);
                let end = plain.len();
                highlights.push((
                    start..end,
                    HighlightStyle {
                        font_style: Some(FontStyle::Italic),
                        ..Default::default()
                    },
                ));
            }
            InlineRun::Strikethrough(content) => {
                let start = plain.len();
                plain.push_str(content);
                let end = plain.len();
                highlights.push((
                    start..end,
                    HighlightStyle {
                        color: Some(p.muted.gpui()),
                        strikethrough: Some(StrikethroughStyle {
                            thickness: px(1.),
                            color: Some(p.muted.gpui()),
                        }),
                        ..Default::default()
                    },
                ));
            }
            InlineRun::Link { label, .. } => {
                let start = plain.len();
                plain.push_str(label);
                let end = plain.len();
                highlights.push((
                    start..end,
                    HighlightStyle {
                        color: Some(p.primary.gpui()),
                        underline: Some(UnderlineStyle {
                            thickness: px(1.),
                            color: Some(p.primary.gpui()),
                            wavy: false,
                        }),
                        ..Default::default()
                    },
                ));
            }
            InlineRun::Code(content) => {
                let start = plain.len();
                plain.push_str(content);
                let end = plain.len();
                highlights.push((
                    start..end,
                    HighlightStyle {
                        color: Some(p.ink.gpui()),
                        background_color: Some(p.raised.gpui()),
                        ..Default::default()
                    },
                ));
            }
            InlineRun::Math { expression, .. } => {
                let start = plain.len();
                plain.push_str(expression);
                let end = plain.len();
                highlights.push((
                    start..end,
                    HighlightStyle {
                        color: Some(p.primary.gpui()),
                        background_color: Some(p.sunken.gpui()),
                        ..Default::default()
                    },
                ));
            }
        }
    }

    div()
        .w_full()
        .text_size(px(13.5))
        .line_height(px(22.))
        .text_color(base_color)
        .child(StyledText::new(plain).with_highlights(highlights))
        .into_any_element()
}

/// Renders inline `**bold**`, `` `code` ``, and LaTeX math runs, promoting embedded display
/// math runs into canonical DS `MathExpression` blocks.
fn render_inline_text(a: &Appearance, input: &str, muted: bool) -> AnyElement {
    let runs = parse_inline_runs_cached(input);
    let has_display_math = runs
        .iter()
        .any(|run| matches!(run, InlineRun::Math { display: true, .. }));
    if !has_display_math {
        return render_inline_slice(a, &runs, muted);
    }

    let mut col = div().w_full().flex().flex_col().gap(px(6.));
    let mut segment: Vec<InlineRun> = Vec::new();
    for run in runs.iter() {
        match run {
            InlineRun::Math {
                expression,
                display: true,
            } => {
                if segment
                    .iter()
                    .any(|r| !matches!(r, InlineRun::Text(t) if t.trim().is_empty()))
                {
                    col = col.child(render_inline_slice(a, &segment, muted));
                }
                segment.clear();
                col = col.child(render_math_block(a, expression.clone(), true));
            }
            other => segment.push(other.clone()),
        }
    }
    if segment
        .iter()
        .any(|r| !matches!(r, InlineRun::Text(t) if t.trim().is_empty()))
    {
        col = col.child(render_inline_slice(a, &segment, muted));
    }
    col.into_any_element()
}

fn severity_tone(sev: ReviewSeverity) -> Tone {
    match sev {
        ReviewSeverity::Critical | ReviewSeverity::High => Tone::Danger,
        ReviewSeverity::Medium => Tone::Warning,
        ReviewSeverity::Low | ReviewSeverity::Info => Tone::Info,
    }
}

fn severity_label(sev: ReviewSeverity) -> &'static str {
    match sev {
        ReviewSeverity::Critical => "CRITICAL",
        ReviewSeverity::High => "HIGH",
        ReviewSeverity::Medium => "MEDIUM",
        ReviewSeverity::Low => "LOW",
        ReviewSeverity::Info => "INFO",
    }
}

fn verdict_badge(verdict: ReviewVerdict) -> (&'static str, Tone) {
    match verdict {
        ReviewVerdict::Approve => ("Approve", Tone::Success),
        ReviewVerdict::RequestChanges => ("Request Changes", Tone::Danger),
        ReviewVerdict::Comment => ("Comment", Tone::Info),
    }
}

pub fn render_markdown_body(a: &Appearance, id_prefix: &str, text: &str) -> AnyElement {
    render_markdown_body_streaming(a, id_prefix, text, false)
}

/// Renders Markdown with zero per-message GPUI entities using `@reddb-io/design-system`
/// tokens, `StyledText`, our zero-RAM `syntax::highlight_source` highlighter, GFM tables,
/// DS `MathExpression` blocks, and autonomous `ReviewReport` cards.
///
/// Avoiding stateful `Entity<TextViewState>` inside virtualized `gpui::list` rows eliminates
/// per-frame `state.update()` writes during `request_layout`/`prepaint`, enabling `gpui-fast`'s
/// scroll layer to composite cached tiles directly at < 1–2 ms/frame.
pub fn render_markdown_body_streaming(
    a: &Appearance,
    id_prefix: &str,
    text: &str,
    _streaming: bool,
) -> AnyElement {
    let p = a.palette();
    let s = a.spatial();
    let blocks = parse_markdown_blocks_cached(text);
    let palette = SyntaxPalette::from_appearance(a);
    let mut col = div().w_full().flex().flex_col().gap(px(10.));

    for (idx, block) in blocks.iter().enumerate() {
        match block {
            MarkdownBlock::Heading { level, text } => {
                let role = match level {
                    1 => TextRole::Title,
                    2 => TextRole::Heading,
                    _ => TextRole::Body,
                };
                col = col.child(
                    div()
                        .w_full()
                        .pt(if *level <= 2 { px(4.) } else { px(2.) })
                        .child(Text::new(a, text.clone()).role(role).medium(true)),
                );
            }
            MarkdownBlock::Code { language, code } => {
                let lang_str = language.as_deref().unwrap_or("");
                let highlights = if lang_str.is_empty() {
                    Vec::new()
                } else {
                    highlight_source(lang_str, code, palette)
                };
                let copy_code = code.clone();
                let copy_id = SharedString::from(format!("{id_prefix}-cb-copy-{idx}"));
                let header = div()
                    .w_full()
                    .px(s.inset_sm())
                    .py(px(4.))
                    .border_b_1()
                    .border_color(p.border.gpui())
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        Text::new(
                            a,
                            if lang_str.is_empty() {
                                "text".to_owned()
                            } else {
                                lang_str.to_owned()
                            },
                        )
                        .role(TextRole::Caption)
                        .muted(true),
                    )
                    .child(icon_button(
                        a,
                        copy_id,
                        RcIcon::Copy,
                        "Copy code",
                        false,
                        false,
                        move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy_code.clone()));
                        },
                    ));
                let body = div()
                    .id(SharedString::from(format!("{id_prefix}-cb-scroll-{idx}")))
                    .w_full()
                    .overflow_x_scroll()
                    .px(s.inset_sm())
                    .py(px(8.))
                    .font_family(a.mono_family())
                    .text_size(px(12.5))
                    .line_height(px(19.))
                    .text_color(p.ink.gpui())
                    .child(StyledText::new(code.clone()).with_highlights(highlights));
                col = col.child(
                    div()
                        .w_full()
                        .rounded(a.panel_radius())
                        .border_1()
                        .border_color(p.border.gpui())
                        .bg(p.sunken.gpui())
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(header)
                        .child(body),
                );
            }
            MarkdownBlock::Table { headers, rows } => {
                let mut tbl = div()
                    .w_full()
                    .rounded(a.panel_radius())
                    .border_1()
                    .border_color(p.border.gpui())
                    .overflow_hidden()
                    .flex()
                    .flex_col();
                let mut hrow = div()
                    .w_full()
                    .bg(p.sunken.gpui())
                    .border_b_1()
                    .border_color(p.border.gpui())
                    .flex()
                    .flex_row();
                for h in headers {
                    hrow = hrow.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px(px(10.))
                            .py(px(6.))
                            .child(Text::new(a, h.clone()).role(TextRole::Caption).medium(true)),
                    );
                }
                tbl = tbl.child(hrow);
                for (r_idx, row) in rows.iter().enumerate() {
                    let mut rdiv = div().w_full().flex().flex_row();
                    if r_idx + 1 < rows.len() {
                        rdiv = rdiv.border_b_1().border_color(p.border.gpui());
                    }
                    for cell in row {
                        rdiv = rdiv.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .px(px(10.))
                                .py(px(6.))
                                .child(render_inline_text(a, cell, false)),
                        );
                    }
                    tbl = tbl.child(rdiv);
                }
                col = col.child(tbl);
            }
            MarkdownBlock::Rule => {
                col = col.child(div().w_full().my(px(4.)).h(px(1.)).bg(p.border.gpui()));
            }
            MarkdownBlock::OrderedList(items) => {
                let mut list_col = div().w_full().flex().flex_col().gap(px(4.));
                for (num, item) in items {
                    list_col = list_col.child(
                        div()
                            .w_full()
                            .flex()
                            .items_start()
                            .gap(px(8.))
                            .pl(px(4.))
                            .child(
                                Text::new(a, format!("{num}."))
                                    .role(TextRole::Body)
                                    .muted(true),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(render_inline_text(a, item, false)),
                            ),
                    );
                }
                col = col.child(list_col);
            }
            MarkdownBlock::BulletList(items) => {
                let mut list_col = div().w_full().flex().flex_col().gap(px(4.));
                for item in items {
                    let (marker, body) = if let Some(rest) = item.strip_prefix("[x] ").or_else(|| item.strip_prefix("[X] ")) {
                        ("☑", rest)
                    } else if let Some(rest) = item.strip_prefix("[ ] ") {
                        ("☐", rest)
                    } else {
                        ("•", item.as_str())
                    };
                    list_col = list_col.child(
                        div()
                            .w_full()
                            .flex()
                            .items_start()
                            .gap(px(8.))
                            .pl(px(4.))
                            .child(Text::new(a, marker).role(TextRole::Body).muted(true))
                            .child(div().flex_1().min_w_0().child(render_inline_text(a, body, false))),
                    );
                }
                col = col.child(list_col);
            }
            MarkdownBlock::Quote(text) => {
                col = col.child(
                    div()
                        .w_full()
                        .pl(s.inset_sm())
                        .py(px(2.))
                        .border_l_2()
                        .border_color(p.border.gpui())
                        .child(render_inline_text(a, text, true)),
                );
            }
            MarkdownBlock::Paragraph(text) => {
                col = col.child(render_inline_text(a, text, false));
            }
            MarkdownBlock::Math {
                expression,
                display,
            } => {
                col = col.child(render_math_block(a, expression.clone(), *display));
            }
            MarkdownBlock::Review(report) => {
                col = col.child(render_review_card(a, id_prefix, idx, report.clone()));
            }
        }
    }

    col.into_any_element()
}

fn render_review_card(
    a: &Appearance,
    id_prefix: &str,
    idx: usize,
    report: ReviewReport,
) -> AnyElement {
    let s = a.spatial();
    let (verdict_text, verdict_tone) = verdict_badge(report.verdict);
    let mut card = Card::new(a)
        .id(SharedString::from(format!("{id_prefix}-review-{idx}")))
        .tone(verdict_tone)
        .title(format!("Autonomous Review · {}", report.target))
        .description(report.summary.clone())
        .child(
            div()
                .flex()
                .items_center()
                .gap(s.gap_sm())
                .child(Pill::new(a, verdict_text).tone(verdict_tone))
                .child(
                    Pill::new(a, format!("Risk: {}", severity_label(report.risk)))
                        .tone(severity_tone(report.risk)),
                )
                .child(Badge::new(
                    a,
                    SharedString::from(format!("{id_prefix}-findings-count-{idx}")),
                    format!("{} findings", report.findings.len()),
                )),
        );

    for finding in report.findings {
        let loc = match finding.line {
            Some(line) => format!("{}:{line}", finding.file),
            None => finding.file,
        };
        let mut finding_col = div()
            .w_full()
            .pt(s.gap_sm())
            .border_t_1()
            .border_color(a.palette().border.gpui())
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(s.gap_sm())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(s.gap_sm())
                            .child(
                                Pill::new(a, severity_label(finding.severity))
                                    .tone(severity_tone(finding.severity)),
                            )
                            .child(Text::new(a, finding.title).role(TextRole::Body).medium(true)),
                    )
                    .child(Text::new(a, loc).role(TextRole::Code).muted(true)),
            )
            .child(Text::new(a, finding.detail).role(TextRole::Body).muted(true));

        if let Some(suggestion) = finding.suggestion {
            finding_col = finding_col.child(
                Text::new(a, format!("Suggestion: {suggestion}")).role(TextRole::Caption),
            );
        }
        card = card.child(finding_col);
    }

    card.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_headings_lists_quotes_code_and_review_report() {
        let input = r#"## Summary
- Checked **worker tunnel**
- Verified `cargo test`

> Watch out for reconnect jitter

```rust
fn main() {
    println!("hi");
}
```

```json
{
  "target": "PR #99",
  "verdict": "request_changes",
  "risk": "high",
  "summary": "Missing backoff cap.",
  "findings": [{
    "severity": "high",
    "file": "src/tunnel.rs",
    "line": 42,
    "title": "Unbounded retry",
    "detail": "Cap backoff at 30s."
  }]
}
```
"#;
        let blocks = parse_markdown_blocks(input);
        assert_eq!(blocks.len(), 5);
        assert!(matches!(blocks[0], MarkdownBlock::Heading { level: 2, .. }));
        assert!(matches!(blocks[1], MarkdownBlock::BulletList(ref items) if items.len() == 2));
        assert!(matches!(blocks[2], MarkdownBlock::Quote(_)));
        assert!(matches!(blocks[3], MarkdownBlock::Code { language: Some(ref l), .. } if l == "rust"));
        assert!(matches!(blocks[4], MarkdownBlock::Review(ref r) if r.verdict == ReviewVerdict::RequestChanges));
    }

    #[test]
    fn parses_block_and_inline_latex_math_expressions() {
        let input = r#"Intro paragraph with $E = mc^2$ and \(a^2 + b^2 = c^2\).

$$
\int_0^1 x^2 \, dx = \frac{1}{3}
$$

$$x^2 + 1 = 0$$

\[
\sum_{i=1}^{n} i = \frac{n(n+1)}{2}
\]

\[\nabla \cdot \mathbf{E} = \frac{\rho}{\varepsilon_0}\]

It costs $5 and $10, or use `$x$` with $HOME and $PATH.
"#;
        let blocks = parse_markdown_blocks(input);
        assert_eq!(blocks.len(), 6);
        assert!(matches!(blocks[0], MarkdownBlock::Paragraph(_)));
        assert_eq!(
            blocks[1],
            MarkdownBlock::Math {
                expression: r"\int_0^1 x^2 \, dx = \frac{1}{3}".to_owned(),
                display: true,
            }
        );
        assert_eq!(
            blocks[2],
            MarkdownBlock::Math {
                expression: "x^2 + 1 = 0".to_owned(),
                display: true,
            }
        );
        assert_eq!(
            blocks[3],
            MarkdownBlock::Math {
                expression: r"\sum_{i=1}^{n} i = \frac{n(n+1)}{2}".to_owned(),
                display: true,
            }
        );
        assert_eq!(
            blocks[4],
            MarkdownBlock::Math {
                expression: r"\nabla \cdot \mathbf{E} = \frac{\rho}{\varepsilon_0}".to_owned(),
                display: true,
            }
        );
        assert!(matches!(blocks[5], MarkdownBlock::Paragraph(_)));

        // Inline math detection (`$...$` and `\(...\)`)
        let inline_runs = parse_inline_runs(r"Energy is $E = mc^2$ and \(x^2\).");
        assert_eq!(
            inline_runs,
            vec![
                InlineRun::Text("Energy is ".to_owned()),
                InlineRun::Math {
                    expression: "E = mc^2".to_owned(),
                    display: false,
                },
                InlineRun::Text(" and ".to_owned()),
                InlineRun::Math {
                    expression: "x^2".to_owned(),
                    display: false,
                },
                InlineRun::Text(".".to_owned()),
            ]
        );

        // Prices, shell vars, code spans, and escaped dollars stay plain text/code.
        for case in [
            "It costs $5 and $10.",
            "Use $HOME and $PATH",
            r"An escaped \$y$ dollar",
        ] {
            let runs = parse_inline_runs(case);
            assert!(
                !runs.iter().any(|run| matches!(run, InlineRun::Math { .. })),
                "unexpected math runs for {case:?}: {runs:?}"
            );
        }
        let code_runs = parse_inline_runs("Use `$x$` as a placeholder.");
        assert!(
            !code_runs
                .iter()
                .any(|run| matches!(run, InlineRun::Math { .. })),
            "unexpected math runs for code span: {code_runs:?}"
        );
        assert!(code_runs.contains(&InlineRun::Code("$x$".to_owned())));
    }
}
