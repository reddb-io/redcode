//! 1:1 port of `packages/ui/src/context/marked-base.tsx`.
//!
//! Includes a pure-Rust CommonMark/GFM-compatible `Marked` lexer/parser/renderer
//! supporting block/inline extensions, link rendering, code highlighting hooks,
//! and the fast-path `parse_small_markdown` optimizer.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use regex::Regex;

pub struct LinkRenderInput<'a> {
    pub href: &'a str,
    pub title: Option<&'a str>,
    pub text: &'a str,
}

pub type LinkRenderer = Arc<dyn Fn(LinkRenderInput<'_>) -> String + Send + Sync>;
pub type CodeHighlighter = Arc<dyn Fn(&str, &str) -> String + Send + Sync>;
pub type ExtensionStartFn = Arc<dyn Fn(&str) -> Option<usize> + Send + Sync>;
pub type ExtensionTokenizerFn = Arc<dyn Fn(&str) -> Option<GenericToken> + Send + Sync>;
pub type ExtensionRendererFn = Arc<dyn Fn(&GenericToken) -> String + Send + Sync>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenericToken {
    pub kind: String,
    pub raw: String,
    pub text: String,
    pub display_mode: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtensionLevel {
    Block,
    Inline,
}

#[derive(Clone)]
pub struct MarkedExtensionItem {
    pub name: String,
    pub level: ExtensionLevel,
    pub start: Option<ExtensionStartFn>,
    pub tokenizer: ExtensionTokenizerFn,
    pub renderer: ExtensionRendererFn,
}

#[derive(Clone, Default)]
pub struct MarkedExtension {
    pub extensions: Vec<MarkedExtensionItem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkDef {
    pub href: String,
    pub title: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableCell {
    pub text: String,
    pub tokens: Vec<Token>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListItem {
    pub raw: String,
    pub text: String,
    pub task: bool,
    pub checked: bool,
    pub loose: bool,
    pub tokens: Vec<Token>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Token {
    Space {
        raw: String,
    },
    Code {
        raw: String,
        text: String,
        lang: String,
        indented: bool,
    },
    Heading {
        raw: String,
        depth: u8,
        text: String,
        tokens: Vec<Token>,
    },
    Hr {
        raw: String,
    },
    Blockquote {
        raw: String,
        text: String,
        tokens: Vec<Token>,
    },
    List {
        raw: String,
        ordered: bool,
        start: usize,
        loose: bool,
        items: Vec<ListItem>,
    },
    Table {
        raw: String,
        header: Vec<TableCell>,
        align: Vec<Option<TableAlign>>,
        rows: Vec<Vec<TableCell>>,
    },
    Html {
        raw: String,
        text: String,
        block: bool,
    },
    Paragraph {
        raw: String,
        text: String,
        tokens: Vec<Token>,
    },
    Text {
        raw: String,
        text: String,
        tokens: Option<Vec<Token>>,
    },
    Strong {
        raw: String,
        text: String,
        tokens: Vec<Token>,
    },
    Em {
        raw: String,
        text: String,
        tokens: Vec<Token>,
    },
    Del {
        raw: String,
        text: String,
        tokens: Vec<Token>,
    },
    Codespan {
        raw: String,
        text: String,
    },
    Br {
        raw: String,
    },
    Link {
        raw: String,
        href: String,
        title: Option<String>,
        text: String,
        tokens: Vec<Token>,
    },
    Image {
        raw: String,
        href: String,
        title: Option<String>,
        text: String,
    },
    Escape {
        raw: String,
        text: String,
    },
    Generic(GenericToken),
}

impl Token {
    pub fn token_type(&self) -> &str {
        match self {
            Token::Space { .. } => "space",
            Token::Code { .. } => "code",
            Token::Heading { .. } => "heading",
            Token::Hr { .. } => "hr",
            Token::Blockquote { .. } => "blockquote",
            Token::List { .. } => "list",
            Token::Table { .. } => "table",
            Token::Html { .. } => "html",
            Token::Paragraph { .. } => "paragraph",
            Token::Text { .. } => "text",
            Token::Strong { .. } => "strong",
            Token::Em { .. } => "em",
            Token::Del { .. } => "del",
            Token::Codespan { .. } => "codespan",
            Token::Br { .. } => "br",
            Token::Link { .. } => "link",
            Token::Image { .. } => "image",
            Token::Escape { .. } => "escape",
            Token::Generic(g) => g.kind.as_str(),
        }
    }
}

#[derive(Clone, Default)]
pub struct Marked {
    link_renderer: Option<LinkRenderer>,
    code_highlighter: Option<CodeHighlighter>,
    block_extensions: Vec<MarkedExtensionItem>,
    inline_extensions: Vec<MarkedExtensionItem>,
}

impl Marked {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_link_renderer(mut self, renderer: LinkRenderer) -> Self {
        self.link_renderer = Some(renderer);
        self
    }

    pub fn with_code_highlighter(mut self, highlighter: CodeHighlighter) -> Self {
        self.code_highlighter = Some(highlighter);
        self
    }

    pub fn use_extension(mut self, ext: MarkedExtension) -> Self {
        for item in ext.extensions {
            match item.level {
                ExtensionLevel::Block => self.block_extensions.push(item),
                ExtensionLevel::Inline => self.inline_extensions.push(item),
            }
        }
        self
    }

    pub fn lexer(&self, src: &str) -> Vec<Token> {
        let normalized = normalize_newlines(src);
        let mut links = HashMap::new();
        let mut tokens = self.block_tokens(&normalized, &mut links);
        self.populate_inline_tokens(&mut tokens, &links);
        tokens
    }

    pub fn parser(&self, tokens: &[Token]) -> String {
        let mut out = String::new();
        for token in tokens {
            self.render_block_token(token, &mut out);
        }
        out
    }

    pub fn parse(&self, src: &str) -> String {
        let tokens = self.lexer(src);
        self.parser(&tokens)
    }

    pub fn parse_inline(&self, src: &str) -> String {
        let normalized = normalize_newlines(src);
        let links = HashMap::new();
        let tokens = self.inline_tokens(&normalized, &links, false);
        self.render_inline_tokens(&tokens)
    }

    pub fn walk_tokens<F: FnMut(&Token)>(tokens: &[Token], visitor: &mut F) {
        for token in tokens {
            visitor(token);
            match token {
                Token::Heading { tokens, .. }
                | Token::Blockquote { tokens, .. }
                | Token::Paragraph { tokens, .. }
                | Token::Strong { tokens, .. }
                | Token::Em { tokens, .. }
                | Token::Del { tokens, .. }
                | Token::Link { tokens, .. } => {
                    Self::walk_tokens(tokens, visitor);
                }
                Token::Text {
                    tokens: Some(tokens),
                    ..
                } => {
                    Self::walk_tokens(tokens, visitor);
                }
                Token::List { items, .. } => {
                    for item in items {
                        Self::walk_tokens(&item.tokens, visitor);
                    }
                }
                Token::Table { header, rows, .. } => {
                    for cell in header {
                        Self::walk_tokens(&cell.tokens, visitor);
                    }
                    for row in rows {
                        for cell in row {
                            Self::walk_tokens(&cell.tokens, visitor);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn block_tokens(&self, src: &str, links: &mut HashMap<String, LinkDef>) -> Vec<Token> {
        let mut tokens = Vec::new();
        let mut rest = src;

        while !rest.is_empty() {
            // 1. Blank lines
            if let Some((consumed, raw)) = consume_blank_lines(rest) {
                tokens.push(Token::Space {
                    raw: raw.to_owned(),
                });
                rest = &rest[consumed..];
                continue;
            }

            // 2. Custom block extensions
            if let Some((tok, consumed)) = self.try_block_extensions(rest) {
                tokens.push(tok);
                rest = &rest[consumed..];
                continue;
            }

            // 3. Fenced code block
            if let Some((tok, consumed)) = parse_fenced_code(rest) {
                tokens.push(tok);
                rest = &rest[consumed..];
                continue;
            }

            // 4. Indented code block
            if let Some((tok, consumed)) = parse_indented_code(rest) {
                tokens.push(tok);
                rest = &rest[consumed..];
                continue;
            }

            // 5. ATX heading
            if let Some((tok, consumed)) = parse_atx_heading(rest) {
                tokens.push(tok);
                rest = &rest[consumed..];
                continue;
            }

            // 6. Thematic break (hr)
            if let Some((tok, consumed)) = parse_hr(rest) {
                tokens.push(tok);
                rest = &rest[consumed..];
                continue;
            }

            // 7. Blockquote
            if let Some((raw, inner, consumed)) = parse_blockquote_raw(rest) {
                let inner_tokens = self.block_tokens(&inner, links);
                tokens.push(Token::Blockquote {
                    raw,
                    text: inner,
                    tokens: inner_tokens,
                });
                rest = &rest[consumed..];
                continue;
            }

            // 8. Link reference definition
            if let Some((label, def, consumed)) = parse_link_def(rest) {
                links.entry(label).or_insert(def);
                rest = &rest[consumed..];
                continue;
            }

            // 9. HTML block
            if let Some((tok, consumed)) = parse_html_block(rest) {
                tokens.push(tok);
                rest = &rest[consumed..];
                continue;
            }

            // 10. List
            if let Some((tok, consumed)) = self.parse_list(rest, links) {
                tokens.push(tok);
                rest = &rest[consumed..];
                continue;
            }

            // 11. GFM Table
            if let Some((tok, consumed)) = parse_table(rest) {
                tokens.push(tok);
                rest = &rest[consumed..];
                continue;
            }

            // 12. Setext heading or Paragraph
            let (tok, consumed) = self.parse_paragraph_or_setext(rest);
            tokens.push(tok);
            rest = &rest[consumed..];
        }

        tokens
    }

    fn try_block_extensions(&self, src: &str) -> Option<(Token, usize)> {
        for ext in &self.block_extensions {
            if let Some(tok) = (ext.tokenizer)(src) {
                let len = tok.raw.len();
                if len > 0 {
                    return Some((Token::Generic(tok), len));
                }
            }
        }
        None
    }

    fn parse_list(
        &self,
        src: &str,
        links: &mut HashMap<String, LinkDef>,
    ) -> Option<(Token, usize)> {
        let first_line = first_line_slice(src);
        let first_marker = parse_list_marker(first_line)?;
        let ordered = first_marker.ordered;
        let start = first_marker.start;
        let delimiter = first_marker.delimiter;

        let mut items: Vec<ListItem> = Vec::new();
        let mut pos = 0usize;
        let mut list_loose = false;

        while pos < src.len() {
            let line_start = pos;
            let (line, line_total) = take_line(&src[pos..]);

            if is_hr_line(line) {
                break;
            }

            let Some(marker) = parse_list_marker(line) else {
                break;
            };
            if marker.ordered != ordered || marker.delimiter != delimiter {
                break;
            }

            pos += line_total;
            let content_indent = marker.content_indent;
            let mut item_lines = vec![marker.rest.to_owned()];
            let mut saw_blank_inside_item = false;
            let mut trailing_blanks = 0usize;

            while pos < src.len() {
                let (next_line, next_total) = take_line(&src[pos..]);
                if is_blank_line(next_line) {
                    trailing_blanks += 1;
                    item_lines.push(String::new());
                    pos += next_total;
                    continue;
                }

                let indent = leading_spaces(next_line);
                if indent >= content_indent {
                    if trailing_blanks > 0 {
                        saw_blank_inside_item = true;
                        trailing_blanks = 0;
                    }
                    item_lines.push(dedent_line(next_line, content_indent).to_owned());
                    pos += next_total;
                    continue;
                }

                // Not indented enough: if there was a blank line, item ends here.
                if trailing_blanks > 0 {
                    // Check if the next non-blank line continues the same list.
                    if let Some(next_marker) = parse_list_marker(next_line)
                        && !is_hr_line(next_line)
                        && next_marker.ordered == ordered
                        && next_marker.delimiter == delimiter
                    {
                        list_loose = true;
                    }
                    break;
                }

                // Check if next line starts a new item or block opener.
                if is_hr_line(next_line)
                    || parse_list_marker(next_line).is_some()
                    || is_block_interrupter(next_line)
                {
                    break;
                }

                // Lazy continuation line.
                item_lines.push(next_line.trim_start().to_owned());
                pos += next_total;
            }

            while item_lines.last().is_some_and(String::is_empty) {
                item_lines.pop();
            }

            let mut item_body = item_lines.join("\n");
            let mut task = false;
            let mut checked = false;
            if let Some(after) = item_body.strip_prefix("[ ] ") {
                task = true;
                checked = false;
                item_body = after.to_owned();
            } else if let Some(after) = item_body
                .strip_prefix("[x] ")
                .or_else(|| item_body.strip_prefix("[X] "))
            {
                task = true;
                checked = true;
                item_body = after.to_owned();
            }

            if saw_blank_inside_item {
                list_loose = true;
            }

            let item_tokens = self.block_tokens(&item_body, links);
            items.push(ListItem {
                raw: src[line_start..pos].to_owned(),
                text: item_body,
                task,
                checked,
                loose: saw_blank_inside_item,
                tokens: item_tokens,
            });
        }

        if items.is_empty() {
            return None;
        }

        if list_loose {
            for item in &mut items {
                item.loose = true;
            }
        }

        Some((
            Token::List {
                raw: src[..pos].to_owned(),
                ordered,
                start,
                loose: list_loose,
                items,
            },
            pos,
        ))
    }

    fn parse_paragraph_or_setext(&self, src: &str) -> (Token, usize) {
        let mut pos = 0usize;
        let mut lines: Vec<&str> = Vec::new();

        while pos < src.len() {
            let (line, line_total) = take_line(&src[pos..]);

            if !lines.is_empty() {
                if is_blank_line(line) {
                    break;
                }

                if let Some(depth) = parse_setext_underline(line) {
                    pos += line_total;
                    let text = lines.join("\n");
                    return (
                        Token::Heading {
                            raw: src[..pos].to_owned(),
                            depth,
                            text,
                            tokens: Vec::new(),
                        },
                        pos,
                    );
                }

                if is_block_interrupter(line)
                    || self.try_block_extensions(&src[pos..]).is_some()
                {
                    break;
                }
            }

            lines.push(line);
            pos += line_total;
        }

        let text = lines.join("\n");
        (
            Token::Paragraph {
                raw: src[..pos].to_owned(),
                text,
                tokens: Vec::new(),
            },
            pos,
        )
    }

    fn populate_inline_tokens(&self, tokens: &mut [Token], links: &HashMap<String, LinkDef>) {
        for token in tokens {
            match token {
                Token::Heading { text, tokens, .. } | Token::Paragraph { text, tokens, .. } => {
                    *tokens = self.inline_tokens(text, links, false);
                }
                Token::Blockquote { tokens, .. } => {
                    self.populate_inline_tokens(tokens, links);
                }
                Token::List { items, .. } => {
                    for item in items {
                        self.populate_inline_tokens(&mut item.tokens, links);
                    }
                }
                Token::Table { header, rows, .. } => {
                    for cell in header {
                        cell.tokens = self.inline_tokens(&cell.text, links, false);
                    }
                    for row in rows {
                        for cell in row {
                            cell.tokens = self.inline_tokens(&cell.text, links, false);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn inline_tokens(
        &self,
        src: &str,
        links: &HashMap<String, LinkDef>,
        in_link: bool,
    ) -> Vec<Token> {
        let mut tokens: Vec<Token> = Vec::new();
        let mut pos = 0usize;

        while pos < src.len() {
            let rem = &src[pos..];

            // 1. Custom inline extensions
            if let Some((tok, consumed)) = self.try_inline_extensions(rem) {
                tokens.push(tok);
                pos += consumed;
                continue;
            }

            let first = rem.as_bytes()[0];

            // 2. Backslash escape or backslash hard break
            if first == b'\\' && rem.len() >= 2 {
                let second = rem.as_bytes()[1];
                if second == b'\n' {
                    tokens.push(Token::Br {
                        raw: "\\\n".to_owned(),
                    });
                    pos += 2;
                    continue;
                }
                if second.is_ascii_punctuation() {
                    let ch = second as char;
                    tokens.push(Token::Escape {
                        raw: rem[..2].to_owned(),
                        text: ch.to_string(),
                    });
                    pos += 2;
                    continue;
                }
            }

            // 3. Code span
            if first == b'`' {
                if let Some((tok, consumed)) = parse_codespan(rem) {
                    tokens.push(tok);
                    pos += consumed;
                    continue;
                }
                // Consume entire unmatched backtick run as plain text to stay O(N).
                let run = count_leading_byte(rem, b'`');
                push_text_token(&mut tokens, &rem[..run]);
                pos += run;
                continue;
            }

            // 4. Hard line break (two or more spaces followed by \n)
            if first == b' '
                && let Some(consumed) = parse_hard_break(rem)
            {
                tokens.push(Token::Br {
                    raw: rem[..consumed].to_owned(),
                });
                pos += consumed;
                continue;
            }

            // 5. Autolink <scheme://...> or inline HTML <tag ...>
            if first == b'<' {
                if !in_link
                    && let Some((tok, consumed)) = parse_angle_autolink(rem)
                {
                    tokens.push(tok);
                    pos += consumed;
                    continue;
                }
                if let Some((tok, consumed)) = parse_inline_html(rem) {
                    tokens.push(tok);
                    pos += consumed;
                    continue;
                }
            }

            // 6. Image (![...]) or Link ([...])
            if ((first == b'!' && rem.starts_with("![")) || (first == b'[' && !in_link))
                && let Some((tok, consumed)) = self.parse_link_or_image(rem, links)
            {
                tokens.push(tok);
                pos += consumed;
                continue;
            }

            // 7. Strikethrough (~~...~~)
            if first == b'~'
                && rem.starts_with("~~")
                && !rem.starts_with("~~~")
                && let Some((tok, consumed)) = self.parse_del(rem, links, in_link)
            {
                tokens.push(tok);
                pos += consumed;
                continue;
            }

            // 8. Strong / Emphasis (* or _)
            if (first == b'*' || first == b'_')
                && let Some((tok, consumed)) = self.parse_em_strong(src, pos, links, in_link)
            {
                tokens.push(tok);
                pos += consumed;
                continue;
            }

            // 9. GFM extended autolinks (https://, http://, www.)
            if !in_link
                && (first == b'h' || first == b'w')
                && is_autolink_boundary(src, pos)
                && let Some((tok, consumed)) = parse_gfm_autolink(rem)
            {
                tokens.push(tok);
                pos += consumed;
                continue;
            }

            // 10. Plain text chunk up to next candidate trigger (O(N) scanning).
            let chunk_len = self.next_inline_chunk_len(rem, in_link);
            push_text_token(&mut tokens, &rem[..chunk_len]);
            pos += chunk_len;
        }

        tokens
    }

    fn try_inline_extensions(&self, src: &str) -> Option<(Token, usize)> {
        for ext in &self.inline_extensions {
            if let Some(tok) = (ext.tokenizer)(src) {
                let len = tok.raw.len();
                if len > 0 {
                    return Some((Token::Generic(tok), len));
                }
            }
        }
        None
    }

    fn next_inline_chunk_len(&self, rem: &str, in_link: bool) -> usize {
        let first_len = rem.chars().next().map_or(1, char::len_utf8);
        let tail = &rem[first_len..];
        let mut stop = rem.len();

        // Check inline extension `start()` hints on `tail`.
        for ext in &self.inline_extensions {
            if let Some(start_fn) = &ext.start
                && let Some(idx) = start_fn(tail)
            {
                stop = stop.min(first_len + idx);
            }
        }

        // Scan bytes up to `stop` for built-in inline triggers.
        let bytes = rem.as_bytes();
        let mut i = first_len;
        while i < stop {
            match bytes[i] {
                b'\\' | b'`' | b'*' | b'_' | b'~' | b'[' | b']' | b'!' | b'<' => {
                    return i;
                }
                b' ' => {
                    if i + 2 < bytes.len() && bytes[i + 1] == b' ' {
                        // Check if this space run ends in \n.
                        let mut j = i + 2;
                        while j < bytes.len() && bytes[j] == b' ' {
                            j += 1;
                        }
                        if j < bytes.len() && bytes[j] == b'\n' {
                            return i;
                        }
                    }
                }
                b'h' if !in_link => {
                    if (rem[i..].starts_with("https://") || rem[i..].starts_with("http://"))
                        && is_autolink_boundary(rem, i)
                    {
                        return i;
                    }
                }
                b'w' if !in_link
                    && rem[i..].starts_with("www.")
                    && is_autolink_boundary(rem, i) =>
                {
                    return i;
                }
                _ => {}
            }
            i += 1;
        }

        stop
    }

    fn parse_link_or_image(
        &self,
        rem: &str,
        links: &HashMap<String, LinkDef>,
    ) -> Option<(Token, usize)> {
        let is_image = rem.starts_with("![");
        let open_idx = if is_image { 1 } else { 0 };
        let close_bracket = find_matching_bracket(rem, open_idx)?;
        let label_raw = &rem[open_idx + 1..close_bracket];
        let after = &rem[close_bracket + 1..];

        let (href, title, consumed_after) = if after.starts_with('(') {
            parse_inline_link_dest(after)?
        } else if after.starts_with('[') {
            let ref_close = find_matching_bracket(after, 0)?;
            let ref_raw = &after[1..ref_close];
            let lookup = if ref_raw.is_empty() {
                normalize_link_label(label_raw)
            } else {
                normalize_link_label(ref_raw)
            };
            let def = links.get(&lookup)?;
            (def.href.clone(), def.title.clone(), ref_close + 1)
        } else {
            let lookup = normalize_link_label(label_raw);
            let def = links.get(&lookup)?;
            (def.href.clone(), def.title.clone(), 0)
        };

        // CommonMark: links may not contain other links.
        if !is_image && self.contains_link(label_raw, links) {
            return None;
        }

        let total = close_bracket + 1 + consumed_after;
        let raw = rem[..total].to_owned();

        if is_image {
            return Some((
                Token::Image {
                    raw,
                    href,
                    title,
                    text: label_raw.to_owned(),
                },
                total,
            ));
        }

        let inner_tokens = self.inline_tokens(label_raw, links, true);
        Some((
            Token::Link {
                raw,
                href,
                title,
                text: label_raw.to_owned(),
                tokens: inner_tokens,
            },
            total,
        ))
    }

    fn contains_link(&self, text: &str, links: &HashMap<String, LinkDef>) -> bool {
        if !text.contains('[') && !text.contains('<') && !text.contains("http") && !text.contains("www.") {
            return false;
        }
        let tokens = self.inline_tokens(text, links, false);
        let mut found = false;
        Self::walk_tokens(&tokens, &mut |tok| {
            if matches!(tok, Token::Link { .. }) {
                found = true;
            }
        });
        found
    }

    fn parse_del(
        &self,
        rem: &str,
        links: &HashMap<String, LinkDef>,
        in_link: bool,
    ) -> Option<(Token, usize)> {
        let after = &rem[2..];
        let first_ch = after.chars().next()?;
        if first_ch.is_whitespace() || first_ch == '~' {
            return None;
        }

        let close_offset = find_closing_delimiter(after, b'~', 2)?;
        let inner = &after[..close_offset];
        if inner.chars().last().is_none_or(char::is_whitespace) {
            return None;
        }

        let total = 2 + close_offset + 2;
        let inner_tokens = self.inline_tokens(inner, links, in_link);
        Some((
            Token::Del {
                raw: rem[..total].to_owned(),
                text: inner.to_owned(),
                tokens: inner_tokens,
            },
            total,
        ))
    }

    fn parse_em_strong(
        &self,
        src: &str,
        pos: usize,
        links: &HashMap<String, LinkDef>,
        in_link: bool,
    ) -> Option<(Token, usize)> {
        let rem = &src[pos..];
        let delim = rem.as_bytes()[0];
        let run = count_leading_byte(rem, delim);
        let prev_char = src[..pos].chars().next_back();
        let next_char = rem[run..].chars().next();

        if !can_open_emphasis(delim, prev_char, next_char) {
            return None;
        }

        // Try *** / ___, then ** / __, then * / _
        for count in [3usize, 2, 1] {
            if run < count {
                continue;
            }
            let after = &rem[count..];
            if let Some(close_offset) = find_closing_emphasis(after, delim, count) {
                let inner = &after[..close_offset];
                if inner.is_empty() {
                    continue;
                }
                let total = count + close_offset + count;
                let raw = rem[..total].to_owned();
                let inner_tokens = self.inline_tokens(inner, links, in_link);
                let tok = match count {
                    3 => Token::Em {
                        raw: raw.clone(),
                        text: inner.to_owned(),
                        tokens: vec![Token::Strong {
                            raw,
                            text: inner.to_owned(),
                            tokens: inner_tokens,
                        }],
                    },
                    2 => Token::Strong {
                        raw,
                        text: inner.to_owned(),
                        tokens: inner_tokens,
                    },
                    _ => Token::Em {
                        raw,
                        text: inner.to_owned(),
                        tokens: inner_tokens,
                    },
                };
                return Some((tok, total));
            }
        }

        None
    }

    fn render_block_token(&self, token: &Token, out: &mut String) {
        match token {
            Token::Space { .. } => {}
            Token::Code { text, lang, .. } => {
                if let Some(highlighter) = &self.code_highlighter {
                    out.push_str(&highlighter(text, lang));
                    out.push('\n');
                } else if lang.is_empty() {
                    out.push_str("<pre><code>");
                    out.push_str(&escape_html(text));
                    if !text.is_empty() {
                        out.push('\n');
                    }
                    out.push_str("</code></pre>\n");
                } else {
                    out.push_str("<pre><code class=\"language-");
                    out.push_str(&escape_html(lang));
                    out.push_str("\">");
                    out.push_str(&escape_html(text));
                    if !text.is_empty() {
                        out.push('\n');
                    }
                    out.push_str("</code></pre>\n");
                }
            }
            Token::Heading { depth, tokens, .. } => {
                out.push_str(&format!("<h{depth}>"));
                out.push_str(&self.render_inline_tokens(tokens));
                out.push_str(&format!("</h{depth}>\n"));
            }
            Token::Hr { .. } => {
                out.push_str("<hr>\n");
            }
            Token::Blockquote { tokens, .. } => {
                out.push_str("<blockquote>\n");
                for child in tokens {
                    self.render_block_token(child, out);
                }
                out.push_str("</blockquote>\n");
            }
            Token::List {
                ordered,
                start,
                loose,
                items,
                ..
            } => {
                let tag = if *ordered { "ol" } else { "ul" };
                if *ordered && *start != 1 {
                    out.push_str(&format!("<ol start=\"{start}\">\n"));
                } else {
                    out.push_str(&format!("<{tag}>\n"));
                }
                for item in items {
                    out.push_str("<li>");
                    if item.task {
                        if item.checked {
                            out.push_str("<input checked=\"\" disabled=\"\" type=\"checkbox\"> ");
                        } else {
                            out.push_str("<input disabled=\"\" type=\"checkbox\"> ");
                        }
                    }
                    if *loose || item.loose {
                        for child in &item.tokens {
                            self.render_block_token(child, out);
                        }
                    } else {
                        for child in &item.tokens {
                            match child {
                                Token::Paragraph { tokens, .. } => {
                                    out.push_str(&self.render_inline_tokens(tokens));
                                }
                                other => {
                                    self.render_block_token(other, out);
                                }
                            }
                        }
                    }
                    out.push_str("</li>\n");
                }
                out.push_str(&format!("</{tag}>\n"));
            }
            Token::Table {
                header,
                align,
                rows,
                ..
            } => {
                out.push_str("<table>\n<thead>\n<tr>\n");
                for (i, cell) in header.iter().enumerate() {
                    let attr = align_attr(align.get(i).copied().flatten());
                    out.push_str(&format!("<th{attr}>"));
                    out.push_str(&self.render_inline_tokens(&cell.tokens));
                    out.push_str("</th>\n");
                }
                out.push_str("</tr>\n</thead>\n");
                if !rows.is_empty() {
                    out.push_str("<tbody>");
                    for row in rows {
                        out.push_str("<tr>\n");
                        for (i, cell) in row.iter().enumerate() {
                            let attr = align_attr(align.get(i).copied().flatten());
                            out.push_str(&format!("<td{attr}>"));
                            out.push_str(&self.render_inline_tokens(&cell.tokens));
                            out.push_str("</td>\n");
                        }
                        out.push_str("</tr>\n");
                    }
                    out.push_str("</tbody>");
                }
                out.push_str("</table>\n");
            }
            Token::Html { text, .. } => {
                out.push_str(text);
            }
            Token::Paragraph { tokens, .. } => {
                out.push_str("<p>");
                out.push_str(&self.render_inline_tokens(tokens));
                out.push_str("</p>\n");
            }
            Token::Generic(g) => {
                if let Some(ext) = self
                    .block_extensions
                    .iter()
                    .find(|e| e.name == g.kind)
                    .or_else(|| self.inline_extensions.iter().find(|e| e.name == g.kind))
                {
                    out.push_str(&(ext.renderer)(g));
                }
            }
            other => {
                out.push_str(&self.render_inline_token(other));
            }
        }
    }

    fn render_inline_tokens(&self, tokens: &[Token]) -> String {
        let mut out = String::new();
        for token in tokens {
            out.push_str(&self.render_inline_token(token));
        }
        out
    }

    fn render_inline_token(&self, token: &Token) -> String {
        match token {
            Token::Text { text, tokens, .. } => match tokens {
                Some(inner) => self.render_inline_tokens(inner),
                None => escape_html(text),
            },
            Token::Escape { text, .. } => escape_html(text),
            Token::Html { text, .. } => text.clone(),
            Token::Codespan { text, .. } => format!("<code>{}</code>", escape_html(text)),
            Token::Br { .. } => "<br>".to_owned(),
            Token::Strong { tokens, .. } => {
                format!("<strong>{}</strong>", self.render_inline_tokens(tokens))
            }
            Token::Em { tokens, .. } => {
                format!("<em>{}</em>", self.render_inline_tokens(tokens))
            }
            Token::Del { tokens, .. } => {
                format!("<del>{}</del>", self.render_inline_tokens(tokens))
            }
            Token::Image {
                href, title, text, ..
            } => {
                let title_attr = title
                    .as_deref()
                    .map(|t| format!(" title=\"{}\"", escape_html(t)))
                    .unwrap_or_default();
                format!(
                    "<img src=\"{}\" alt=\"{}\"{title_attr}>",
                    escape_html(href),
                    escape_html(text)
                )
            }
            Token::Link {
                href,
                title,
                tokens,
                ..
            } => {
                let inner_html = self.render_inline_tokens(tokens);
                if let Some(renderer) = &self.link_renderer {
                    renderer(LinkRenderInput {
                        href,
                        title: title.as_deref(),
                        text: &inner_html,
                    })
                } else {
                    let title_attr = title
                        .as_deref()
                        .map(|t| format!(" title=\"{t}\""))
                        .unwrap_or_default();
                    format!("<a href=\"{href}\"{title_attr}>{inner_html}</a>")
                }
            }
            Token::Generic(g) => self
                .inline_extensions
                .iter()
                .find(|e| e.name == g.kind)
                .or_else(|| self.block_extensions.iter().find(|e| e.name == g.kind))
                .map(|ext| (ext.renderer)(g))
                .unwrap_or_default(),
            _ => String::new(),
        }
    }
}

pub fn create_markdown_base() -> Marked {
    Marked::new().with_link_renderer(Arc::new(|LinkRenderInput { href, title, text }| {
        let title_attr = title
            .map(|t| format!(" title=\"{t}\""))
            .unwrap_or_default();
        format!(
            "<a href=\"{href}\"{title_attr} class=\"external-link\" target=\"_blank\" rel=\"noopener noreferrer\">{text}</a>"
        )
    }))
}

fn prose_allow_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^[\p{L}\p{N} \t\r\n,.;:!?'\x22\u{2019}\u{201C}\u{201D}()\-\u{2013}\u{2014}\u{2026}$%]+$")
            .expect("valid prose allow regex")
    })
}

fn prose_disallow_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?:^|[\r\n])(?:[ \t]|[0-9]|[-])| {2}(?:\r\n?|\n)|www\.")
            .expect("valid prose disallow regex")
    })
}

fn block_opener_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?m)^(?:[ \t>0-9\[\-=]|#{1,6}(?:[ \t]|$)|[`~]{3}|[+*](?:[ \t]|$)|(?:[*_][ \t]*){3,}$)")
            .expect("valid block opener regex")
    })
}

fn paragraph_split_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\n{2,}").expect("valid paragraph split regex"))
}

fn small_parser() -> &'static Marked {
    static PARSER: OnceLock<Marked> = OnceLock::new();
    PARSER.get_or_init(create_markdown_base)
}

pub fn parse_small_markdown(text: &str) -> Option<String> {
    // Any possible KaTeX delimiter stays on the worker, including escaped ones.
    // Dollar math needs a pair, so a lone price such as `$5` can stay on this path.
    if text.encode_utf16().count() > 1024
        || text.contains("\\(")
        || text.find('$') != text.rfind('$')
    {
        return None;
    }

    // Ordinary prose does not need the block/inline lexer's cold regular expressions.
    // Keep every possible Markdown construct, autolink, and hard break on that lexer.
    if prose_allow_regex().is_match(text) && !prose_disallow_regex().is_match(text) {
        let normalized = normalize_newlines(text);
        let trimmed = normalized.trim_matches('\n');
        let mut out = String::new();
        for paragraph in paragraph_split_regex().split(trimmed) {
            if paragraph.is_empty() {
                continue;
            }
            out.push_str("<p>");
            for ch in paragraph.chars() {
                match ch {
                    '"' => out.push_str("&quot;"),
                    '\'' => out.push_str("&#39;"),
                    other => out.push(other),
                }
            }
            out.push_str("</p>\n");
        }
        return Some(out);
    }

    let parser = small_parser();
    let paragraphs = normalize_newlines(text);

    // Inline formatting in ordinary paragraphs does not need the block lexer.
    // Any possible block opener, HTML, table, or reference definition stays on it.
    if !paragraphs.contains('<')
        && !paragraphs.contains('|')
        && !block_opener_regex().is_match(&paragraphs)
    {
        let trimmed = paragraphs.trim_matches('\n');
        let mut out = String::new();
        for paragraph in paragraph_split_regex().split(trimmed) {
            if paragraph.is_empty() {
                continue;
            }
            out.push_str("<p>");
            out.push_str(&parser.parse_inline(paragraph));
            out.push_str("</p>\n");
        }
        return Some(out);
    }

    let tokens = parser.lexer(text);
    let mut has_code = false;
    Marked::walk_tokens(&tokens, &mut |token| {
        if token.token_type() == "code" {
            has_code = true;
        }
    });

    if has_code {
        return None;
    }

    Some(parser.parser(&tokens))
}

// --- Lexer & renderer helper routines ---

fn normalize_newlines(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' {
            out.push('\n');
            if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                i += 2;
            } else {
                i += 1;
            }
        } else {
            let ch = s[i..].chars().next().expect("valid utf-8 boundary");
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

fn align_attr(align: Option<TableAlign>) -> &'static str {
    match align {
        Some(TableAlign::Left) => " align=\"left\"",
        Some(TableAlign::Center) => " align=\"center\"",
        Some(TableAlign::Right) => " align=\"right\"",
        None => "",
    }
}

fn first_line_slice(src: &str) -> &str {
    match src.find('\n') {
        Some(idx) => &src[..idx],
        None => src,
    }
}

fn take_line(src: &str) -> (&str, usize) {
    match src.find('\n') {
        Some(idx) => (&src[..idx], idx + 1),
        None => (src, src.len()),
    }
}

fn is_blank_line(line: &str) -> bool {
    line.bytes().all(|b| b == b' ' || b == b'\t')
}

fn leading_spaces(line: &str) -> usize {
    let mut count = 0;
    for b in line.bytes() {
        match b {
            b' ' => count += 1,
            b'\t' => count += 4,
            _ => break,
        }
    }
    count
}

fn dedent_line(line: &str, max_spaces: usize) -> &str {
    let mut removed = 0;
    let mut idx = 0;
    for b in line.bytes() {
        if removed >= max_spaces {
            break;
        }
        match b {
            b' ' => {
                removed += 1;
                idx += 1;
            }
            b'\t' => {
                removed += 4;
                idx += 1;
            }
            _ => break,
        }
    }
    &line[idx..]
}

fn count_leading_byte(s: &str, target: u8) -> usize {
    s.bytes().take_while(|&b| b == target).count()
}

fn consume_blank_lines(src: &str) -> Option<(usize, &str)> {
    let mut pos = 0;
    while pos < src.len() {
        let (line, total) = take_line(&src[pos..]);
        if is_blank_line(line) {
            pos += total;
        } else {
            break;
        }
    }
    if pos > 0 {
        Some((pos, &src[..pos]))
    } else {
        None
    }
}

fn parse_fenced_code(src: &str) -> Option<(Token, usize)> {
    let (first_line, first_total) = take_line(src);
    let indent = count_leading_byte(first_line, b' ');
    if indent > 3 {
        return None;
    }
    let after_indent = &first_line[indent..];
    let fence_byte = *after_indent.as_bytes().first()?;
    if fence_byte != b'`' && fence_byte != b'~' {
        return None;
    }
    let fence_len = count_leading_byte(after_indent, fence_byte);
    if fence_len < 3 {
        return None;
    }
    let info = &after_indent[fence_len..];
    if fence_byte == b'`' && info.contains('`') {
        return None;
    }
    let lang = info.split_whitespace().next().unwrap_or("").to_owned();

    let mut pos = first_total;
    let mut lines: Vec<&str> = Vec::new();
    while pos < src.len() {
        let (line, total) = take_line(&src[pos..]);
        let line_indent = count_leading_byte(line, b' ');
        if line_indent <= 3 {
            let trimmed = &line[line_indent..];
            let close_len = count_leading_byte(trimmed, fence_byte);
            if close_len >= fence_len && is_blank_line(&trimmed[close_len..]) {
                pos += total;
                break;
            }
        }
        let strip = indent.min(count_leading_byte(line, b' '));
        lines.push(&line[strip..]);
        pos += total;
    }

    let text = lines.join("\n");
    Some((
        Token::Code {
            raw: src[..pos].to_owned(),
            text,
            lang,
            indented: false,
        },
        pos,
    ))
}

fn parse_indented_code(src: &str) -> Option<(Token, usize)> {
    let first_line = first_line_slice(src);
    if leading_spaces(first_line) < 4 || is_blank_line(first_line) {
        return None;
    }

    let mut pos = 0usize;
    let mut lines: Vec<&str> = Vec::new();
    let mut last_non_blank_pos = 0usize;
    let mut last_non_blank_len = 0usize;

    while pos < src.len() {
        let (line, total) = take_line(&src[pos..]);
        if is_blank_line(line) {
            lines.push(dedent_line(line, 4));
            pos += total;
            continue;
        }
        if leading_spaces(line) >= 4 {
            lines.push(dedent_line(line, 4));
            pos += total;
            last_non_blank_pos = pos;
            last_non_blank_len = lines.len();
        } else {
            break;
        }
    }

    lines.truncate(last_non_blank_len);
    let text = lines.join("\n");
    Some((
        Token::Code {
            raw: src[..last_non_blank_pos].to_owned(),
            text,
            lang: String::new(),
            indented: true,
        },
        last_non_blank_pos,
    ))
}

fn parse_atx_heading(src: &str) -> Option<(Token, usize)> {
    let (line, total) = take_line(src);
    let indent = count_leading_byte(line, b' ');
    if indent > 3 {
        return None;
    }
    let after = &line[indent..];
    let depth = count_leading_byte(after, b'#');
    if depth == 0 || depth > 6 {
        return None;
    }
    let rest = &after[depth..];
    if !rest.is_empty() && !matches!(rest.as_bytes()[0], b' ' | b'\t') {
        return None;
    }

    let mut text = rest.trim_matches(|c| c == ' ' || c == '\t');
    let without_trailing_hashes = text.trim_end_matches('#');
    if without_trailing_hashes.is_empty()
        || without_trailing_hashes.ends_with(' ')
        || without_trailing_hashes.ends_with('\t')
    {
        text = without_trailing_hashes.trim_end_matches([' ', '\t']);
    }

    Some((
        Token::Heading {
            raw: src[..total].to_owned(),
            depth: depth as u8,
            text: text.to_owned(),
            tokens: Vec::new(),
        },
        total,
    ))
}

fn is_hr_line(line: &str) -> bool {
    let indent = count_leading_byte(line, b' ');
    if indent > 3 {
        return false;
    }
    let rest = &line[indent..];
    let mut marker: Option<u8> = None;
    let mut count = 0usize;
    for b in rest.bytes() {
        match b {
            b' ' | b'\t' => {}
            b'*' | b'-' | b'_' => {
                if let Some(m) = marker {
                    if m != b {
                        return false;
                    }
                } else {
                    marker = Some(b);
                }
                count += 1;
            }
            _ => return false,
        }
    }
    count >= 3
}

fn parse_hr(src: &str) -> Option<(Token, usize)> {
    let (line, total) = take_line(src);
    if !is_hr_line(line) {
        return None;
    }
    Some((
        Token::Hr {
            raw: src[..total].to_owned(),
        },
        total,
    ))
}

fn parse_setext_underline(line: &str) -> Option<u8> {
    let indent = count_leading_byte(line, b' ');
    if indent > 3 {
        return None;
    }
    let trimmed = line[indent..].trim_end_matches([' ', '\t']);
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.bytes().all(|b| b == b'=') {
        return Some(1);
    }
    if trimmed.bytes().all(|b| b == b'-') {
        return Some(2);
    }
    None
}

fn parse_blockquote_raw(src: &str) -> Option<(String, String, usize)> {
    let first_line = first_line_slice(src);
    if !is_blockquote_line(first_line) {
        return None;
    }

    let mut pos = 0usize;
    let mut inner_lines: Vec<&str> = Vec::new();

    while pos < src.len() {
        let (line, total) = take_line(&src[pos..]);
        if let Some(stripped) = strip_blockquote_prefix(line) {
            inner_lines.push(stripped);
            pos += total;
            continue;
        }
        if is_blank_line(line) || is_block_interrupter(line) {
            break;
        }
        inner_lines.push(line);
        pos += total;
    }

    Some((src[..pos].to_owned(), inner_lines.join("\n"), pos))
}

fn is_blockquote_line(line: &str) -> bool {
    let indent = count_leading_byte(line, b' ');
    indent <= 3 && line[indent..].starts_with('>')
}

fn strip_blockquote_prefix(line: &str) -> Option<&str> {
    let indent = count_leading_byte(line, b' ');
    if indent > 3 {
        return None;
    }
    let after = line[indent..].strip_prefix('>')?;
    Some(after.strip_prefix(' ').unwrap_or(after))
}

fn parse_link_def(src: &str) -> Option<(String, LinkDef, usize)> {
    let (line, total) = take_line(src);
    let indent = count_leading_byte(line, b' ');
    if indent > 3 {
        return None;
    }
    let after = line[indent..].strip_prefix('[')?;
    let close = after.find("]:")?;
    let raw_label = &after[..close];
    if raw_label.trim().is_empty() || raw_label.contains('[') || raw_label.contains(']') {
        return None;
    }

    let rest = after[close + 2..].trim_matches([' ', '\t']);
    if rest.is_empty() {
        return None;
    }

    let (href, after_href) = if let Some(angled) = rest.strip_prefix('<') {
        let end = angled.find('>')?;
        (&angled[..end], &angled[end + 1..])
    } else {
        let end = rest
            .find(|c: char| c.is_whitespace())
            .unwrap_or(rest.len());
        (&rest[..end], &rest[end..])
    };

    let after_href = after_href.trim_matches([' ', '\t']);
    let title = if after_href.is_empty() {
        None
    } else {
        let inner = after_href
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .or_else(|| {
                after_href
                    .strip_prefix('\'')
                    .and_then(|s| s.strip_suffix('\''))
            })
            .or_else(|| {
                after_href
                    .strip_prefix('(')
                    .and_then(|s| s.strip_suffix(')'))
            })?;
        Some(inner.to_owned())
    };

    Some((
        normalize_link_label(raw_label),
        LinkDef {
            href: href.to_owned(),
            title,
        },
        total,
    ))
}

fn normalize_link_label(label: &str) -> String {
    label
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn is_html_block_tag(tag: &str) -> bool {
    matches!(
        tag.to_ascii_lowercase().as_str(),
        "address"
            | "article"
            | "aside"
            | "base"
            | "basefont"
            | "blockquote"
            | "body"
            | "caption"
            | "center"
            | "col"
            | "colgroup"
            | "dd"
            | "details"
            | "dialog"
            | "dir"
            | "div"
            | "dl"
            | "dt"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "frame"
            | "frameset"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "head"
            | "header"
            | "hr"
            | "html"
            | "iframe"
            | "legend"
            | "li"
            | "link"
            | "main"
            | "menu"
            | "menuitem"
            | "nav"
            | "noframes"
            | "ol"
            | "optgroup"
            | "option"
            | "p"
            | "param"
            | "pre"
            | "script"
            | "search"
            | "section"
            | "style"
            | "summary"
            | "table"
            | "tbody"
            | "td"
            | "textarea"
            | "tfoot"
            | "th"
            | "thead"
            | "title"
            | "tr"
            | "track"
            | "ul"
    )
}

fn is_html_block_start(line: &str) -> bool {
    let indent = count_leading_byte(line, b' ');
    if indent > 3 {
        return false;
    }
    let s = &line[indent..];
    if s.starts_with("<!--") {
        return true;
    }
    let Some(after_lt) = s.strip_prefix('<') else {
        return false;
    };
    let after_slash = after_lt.strip_prefix('/').unwrap_or(after_lt);
    let tag_len = after_slash
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric())
        .count();
    if tag_len == 0 {
        return false;
    }
    let tag = &after_slash[..tag_len];
    if !is_html_block_tag(tag) {
        return false;
    }
    let next = after_slash.as_bytes().get(tag_len).copied();
    matches!(next, None | Some(b' ' | b'\t' | b'>' | b'/'))
}

fn parse_html_block(src: &str) -> Option<(Token, usize)> {
    let first_line = first_line_slice(src);
    if !is_html_block_start(first_line) {
        return None;
    }
    let mut pos = 0usize;
    while pos < src.len() {
        let (line, total) = take_line(&src[pos..]);
        if is_blank_line(line) {
            break;
        }
        pos += total;
    }
    let raw = src[..pos].to_owned();
    Some((
        Token::Html {
            text: raw.clone(),
            raw,
            block: true,
        },
        pos,
    ))
}

struct ListMarker<'a> {
    ordered: bool,
    start: usize,
    delimiter: u8,
    content_indent: usize,
    rest: &'a str,
}

fn parse_list_marker(line: &str) -> Option<ListMarker<'_>> {
    let indent = count_leading_byte(line, b' ');
    if indent > 3 {
        return None;
    }
    let after = &line[indent..];
    let first = *after.as_bytes().first()?;

    if matches!(first, b'-' | b'+' | b'*') {
        let rem = &after[1..];
        if rem.is_empty() {
            return Some(ListMarker {
                ordered: false,
                start: 1,
                delimiter: first,
                content_indent: indent + 2,
                rest: "",
            });
        }
        if !matches!(rem.as_bytes()[0], b' ' | b'\t') {
            return None;
        }
        let spaces = count_leading_byte(rem, b' ').max(1);
        return Some(ListMarker {
            ordered: false,
            start: 1,
            delimiter: first,
            content_indent: indent + 1 + spaces,
            rest: rem[1..].trim_start_matches(' '),
        });
    }

    if first.is_ascii_digit() {
        let digits_len = after.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digits_len == 0 || digits_len > 9 {
            return None;
        }
        let delim = *after.as_bytes().get(digits_len)?;
        if delim != b'.' && delim != b')' {
            return None;
        }
        let rem = &after[digits_len + 1..];
        if !rem.is_empty() && !matches!(rem.as_bytes()[0], b' ' | b'\t') {
            return None;
        }
        let start = after[..digits_len].parse::<usize>().ok()?;
        let spaces = count_leading_byte(rem, b' ').max(1);
        return Some(ListMarker {
            ordered: true,
            start,
            delimiter: delim,
            content_indent: indent + digits_len + 1 + spaces,
            rest: rem.strip_prefix(' ').or_else(|| rem.strip_prefix('\t')).unwrap_or(rem),
        });
    }

    None
}

fn parse_table(src: &str) -> Option<(Token, usize)> {
    let (header_line, header_total) = take_line(src);
    if !header_line.contains('|') || header_total >= src.len() {
        return None;
    }
    let (delim_line, delim_total) = take_line(&src[header_total..]);
    if !delim_line.contains('-') {
        return None;
    }

    let header_cells = split_table_row(header_line);
    let delim_cells = split_table_row(delim_line);
    if header_cells.is_empty() || header_cells.len() != delim_cells.len() {
        return None;
    }

    let mut align = Vec::with_capacity(delim_cells.len());
    for cell in &delim_cells {
        let trimmed = cell.trim();
        let left = trimmed.starts_with(':');
        let right = trimmed.ends_with(':');
        let inner = trimmed
            .strip_prefix(':')
            .unwrap_or(trimmed);
        let inner = inner.strip_suffix(':').unwrap_or(inner);
        if inner.is_empty() || !inner.bytes().all(|b| b == b'-') {
            return None;
        }
        align.push(match (left, right) {
            (true, true) => Some(TableAlign::Center),
            (true, false) => Some(TableAlign::Left),
            (false, true) => Some(TableAlign::Right),
            (false, false) => None,
        });
    }

    let col_count = header_cells.len();
    let header: Vec<TableCell> = header_cells
        .into_iter()
        .map(|text| TableCell {
            text,
            tokens: Vec::new(),
        })
        .collect();

    let mut pos = header_total + delim_total;
    let mut rows: Vec<Vec<TableCell>> = Vec::new();
    while pos < src.len() {
        let (line, total) = take_line(&src[pos..]);
        if is_blank_line(line) || !line.contains('|') || is_block_interrupter(line) {
            break;
        }
        let mut cells = split_table_row(line);
        cells.resize(col_count, String::new());
        rows.push(
            cells
                .into_iter()
                .map(|text| TableCell {
                    text,
                    tokens: Vec::new(),
                })
                .collect(),
        );
        pos += total;
    }

    Some((
        Token::Table {
            raw: src[..pos].to_owned(),
            header,
            align,
            rows,
        },
        pos,
    ))
}

fn split_table_row(line: &str) -> Vec<String> {
    let mut s = line.trim();
    if let Some(rest) = s.strip_prefix('|') {
        s = rest;
    }
    if let Some(rest) = s.strip_suffix('|')
        && !rest.ends_with('\\')
    {
        s = rest;
    }

    let mut cells = Vec::new();
    let mut current = String::new();
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && chars.peek() == Some(&'|') {
            current.push('|');
            chars.next();
        } else if ch == '|' {
            cells.push(current.trim().to_owned());
            current.clear();
        } else {
            current.push(ch);
        }
    }
    cells.push(current.trim().to_owned());
    cells
}

fn is_block_interrupter(line: &str) -> bool {
    let indent = count_leading_byte(line, b' ');
    if indent > 3 {
        return false;
    }
    let after = &line[indent..];
    // ATX heading
    let hashes = count_leading_byte(after, b'#');
    if (1..=6).contains(&hashes)
        && (after.len() == hashes || matches!(after.as_bytes()[hashes], b' ' | b'\t'))
    {
        return true;
    }
    // Fenced code
    if after.starts_with("```") || after.starts_with("~~~") {
        return true;
    }
    // Blockquote
    if after.starts_with('>') {
        return true;
    }
    // HR
    if is_hr_line(line) {
        return true;
    }
    // HTML block
    if is_html_block_start(line) {
        return true;
    }
    // List marker (unordered or ordered starting at 1)
    if let Some(marker) = parse_list_marker(line)
        && (!marker.ordered || marker.start == 1)
    {
        return true;
    }
    false
}

fn push_text_token(tokens: &mut Vec<Token>, slice: &str) {
    if let Some(Token::Text {
        raw,
        text,
        tokens: None,
    }) = tokens.last_mut()
    {
        raw.push_str(slice);
        text.push_str(slice);
    } else {
        tokens.push(Token::Text {
            raw: slice.to_owned(),
            text: slice.to_owned(),
            tokens: None,
        });
    }
}

fn parse_codespan(rem: &str) -> Option<(Token, usize)> {
    let ticks = count_leading_byte(rem, b'`');
    let bytes = rem.as_bytes();
    let mut i = ticks;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let run = count_leading_byte(&rem[i..], b'`');
            if run == ticks {
                let raw_inner = &rem[ticks..i];
                let mut inner = raw_inner.replace('\n', " ");
                if inner.len() >= 2
                    && inner.starts_with(' ')
                    && inner.ends_with(' ')
                    && inner.bytes().any(|b| b != b' ')
                {
                    inner = inner[1..inner.len() - 1].to_owned();
                }
                let total = i + ticks;
                return Some((
                    Token::Codespan {
                        raw: rem[..total].to_owned(),
                        text: inner,
                    },
                    total,
                ));
            }
            i += run;
        } else {
            i += 1;
        }
    }
    None
}

fn parse_hard_break(rem: &str) -> Option<usize> {
    let spaces = count_leading_byte(rem, b' ');
    if spaces >= 2 && rem.as_bytes().get(spaces) == Some(&b'\n') {
        Some(spaces + 1)
    } else {
        None
    }
}

fn parse_angle_autolink(rem: &str) -> Option<(Token, usize)> {
    let close = rem.find('>')?;
    let inner = &rem[1..close];
    if inner.contains('<') || inner.chars().any(char::is_whitespace) {
        return None;
    }
    if !inner.starts_with("http://")
        && !inner.starts_with("https://")
        && !inner.starts_with("mailto:")
    {
        return None;
    }
    let total = close + 1;
    let href = inner.to_owned();
    Some((
        Token::Link {
            raw: rem[..total].to_owned(),
            href: href.clone(),
            title: None,
            text: href.clone(),
            tokens: vec![Token::Text {
                raw: href.clone(),
                text: href,
                tokens: None,
            }],
        },
        total,
    ))
}

fn parse_inline_html(rem: &str) -> Option<(Token, usize)> {
    if rem.starts_with("<!--") {
        let end = rem.find("-->")?;
        let total = end + 3;
        let raw = rem[..total].to_owned();
        return Some((
            Token::Html {
                text: raw.clone(),
                raw,
                block: false,
            },
            total,
        ));
    }

    let bytes = rem.as_bytes();
    if bytes.len() < 3 || bytes[0] != b'<' {
        return None;
    }

    let mut i = 1usize;
    let is_close = bytes[i] == b'/';
    if is_close {
        i += 1;
    }
    if i >= bytes.len() || !bytes[i].is_ascii_alphabetic() {
        return None;
    }
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-') {
        i += 1;
    }

    if is_close {
        while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n') {
            i += 1;
        }
        if bytes.get(i) != Some(&b'>') {
            return None;
        }
        let total = i + 1;
        let raw = rem[..total].to_owned();
        return Some((
            Token::Html {
                text: raw.clone(),
                raw,
                block: false,
            },
            total,
        ));
    }

    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
        } else {
            match b {
                b'"' | b'\'' => quote = Some(b),
                b'<' => return None,
                b'>' => {
                    let total = i + 1;
                    let raw = rem[..total].to_owned();
                    return Some((
                        Token::Html {
                            text: raw.clone(),
                            raw,
                            block: false,
                        },
                        total,
                    ));
                }
                _ => {}
            }
        }
        i += 1;
    }

    None
}

fn find_matching_bracket(s: &str, open_idx: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    if bytes.get(open_idx) != Some(&b'[') {
        return None;
    }
    let mut depth = 0usize;
    let mut i = open_idx;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if i + 1 < bytes.len() => i += 2,
            b'`' => {
                if let Some((_, len)) = parse_codespan(&s[i..]) {
                    i += len;
                } else {
                    i += count_leading_byte(&s[i..], b'`');
                }
            }
            b'[' => {
                depth += 1;
                i += 1;
            }
            b']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(i);
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    None
}

fn parse_inline_link_dest(after: &str) -> Option<(String, Option<String>, usize)> {
    let bytes = after.as_bytes();
    if bytes.first() != Some(&b'(') {
        return None;
    }
    let mut i = 1usize;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i < bytes.len() && bytes[i] == b')' {
        return Some((String::new(), None, i + 1));
    }

    let href = if bytes.get(i) == Some(&b'<') {
        i += 1;
        let start = i;
        while i < bytes.len() && bytes[i] != b'>' && bytes[i] != b'\n' {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
            } else {
                i += 1;
            }
        }
        if bytes.get(i) != Some(&b'>') {
            return None;
        }
        let h = after[start..i].to_owned();
        i += 1;
        h
    } else {
        let start = i;
        let mut parens = 0usize;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
            match bytes[i] {
                b'\\' if i + 1 < bytes.len() => i += 2,
                b'(' => {
                    parens += 1;
                    i += 1;
                }
                b')' => {
                    if parens == 0 {
                        break;
                    }
                    parens -= 1;
                    i += 1;
                }
                _ => i += 1,
            }
        }
        after[start..i].to_owned()
    };

    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }

    let title = if matches!(bytes.get(i), Some(b'"' | b'\'')) {
        let quote = bytes[i];
        i += 1;
        let start = i;
        while i < bytes.len() && bytes[i] != quote {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
            } else {
                i += 1;
            }
        }
        if bytes.get(i) != Some(&quote) {
            return None;
        }
        let t = after[start..i].to_owned();
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        Some(t)
    } else {
        None
    };

    if bytes.get(i) != Some(&b')') {
        return None;
    }
    Some((href, title, i + 1))
}

fn is_unicode_punct(ch: char) -> bool {
    ch.is_ascii_punctuation() || (!ch.is_alphanumeric() && !ch.is_whitespace())
}

fn can_open_emphasis(delim: u8, prev: Option<char>, next: Option<char>) -> bool {
    let Some(next) = next else {
        return false;
    };
    if next.is_whitespace() {
        return false;
    }
    let next_punct = is_unicode_punct(next);
    let prev_ws_or_none = prev.is_none_or(char::is_whitespace);
    let prev_punct = prev.is_some_and(is_unicode_punct);

    let left_flanking = !next_punct || prev_ws_or_none || prev_punct;
    if !left_flanking {
        return false;
    }
    if delim == b'_' {
        let right_flanking =
            !prev_ws_or_none && (!prev_punct || next.is_whitespace() || next_punct);
        return !right_flanking || prev_punct;
    }
    true
}

fn can_close_emphasis(delim: u8, prev: Option<char>, next: Option<char>) -> bool {
    let Some(prev) = prev else {
        return false;
    };
    if prev.is_whitespace() {
        return false;
    }
    let prev_punct = is_unicode_punct(prev);
    let next_ws_or_none = next.is_none_or(char::is_whitespace);
    let next_punct = next.is_some_and(is_unicode_punct);

    let right_flanking = !prev_punct || next_ws_or_none || next_punct;
    if !right_flanking {
        return false;
    }
    if delim == b'_' {
        let left_flanking =
            !next_ws_or_none && (!next_punct || prev.is_whitespace() || prev_punct);
        return !left_flanking || next_punct;
    }
    true
}

fn find_closing_emphasis(after: &str, delim: u8, count: usize) -> Option<usize> {
    let bytes = after.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if i + 1 < bytes.len() => i += 2,
            b'`' => {
                if let Some((_, len)) = parse_codespan(&after[i..]) {
                    i += len;
                } else {
                    i += count_leading_byte(&after[i..], b'`');
                }
            }
            b if b == delim => {
                let run = count_leading_byte(&after[i..], delim);
                let prev = after[..i].chars().next_back();
                let next = after[i + run..].chars().next();
                if run >= count && can_close_emphasis(delim, prev, next) {
                    return Some(i + (run - count));
                }
                i += run;
            }
            _ => {
                let ch = after[i..].chars().next().expect("valid utf-8");
                i += ch.len_utf8();
            }
        }
    }
    None
}

fn find_closing_delimiter(after: &str, delim: u8, count: usize) -> Option<usize> {
    let bytes = after.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if i + 1 < bytes.len() => i += 2,
            b'`' => {
                if let Some((_, len)) = parse_codespan(&after[i..]) {
                    i += len;
                } else {
                    i += count_leading_byte(&after[i..], b'`');
                }
            }
            b if b == delim => {
                let run = count_leading_byte(&after[i..], delim);
                if run == count {
                    return Some(i);
                }
                i += run;
            }
            _ => {
                let ch = after[i..].chars().next().expect("valid utf-8");
                i += ch.len_utf8();
            }
        }
    }
    None
}

fn is_autolink_boundary(src: &str, pos: usize) -> bool {
    if pos == 0 {
        return true;
    }
    matches!(
        src[..pos].chars().next_back(),
        Some(' ' | '\t' | '\n' | '(' | '[' | '{' | '*' | '_' | '~' | '"' | '\'')
    )
}

fn parse_gfm_autolink(rem: &str) -> Option<(Token, usize)> {
    let is_www = rem.starts_with("www.");
    let is_http = rem.starts_with("https://") || rem.starts_with("http://");
    if !is_www && !is_http {
        return None;
    }

    let mut end = 0usize;
    for (idx, ch) in rem.char_indices() {
        if ch.is_whitespace() || matches!(ch, '<' | '>' | '"' | '\'') {
            break;
        }
        end = idx + ch.len_utf8();
    }

    let mut candidate = &rem[..end];
    while let Some(last) = candidate.chars().next_back() {
        if matches!(last, '?' | '!' | '.' | ',' | ':' | '*' | '_' | '~') {
            candidate = &candidate[..candidate.len() - last.len_utf8()];
        } else if last == ')' {
            let opens = candidate.matches('(').count();
            let closes = candidate.matches(')').count();
            if closes > opens {
                candidate = &candidate[..candidate.len() - 1];
            } else {
                break;
            }
        } else {
            break;
        }
    }

    if is_www {
        let domain = candidate.strip_prefix("www.")?;
        if domain.is_empty() || !domain.contains('.') {
            return None;
        }
    } else {
        let after_scheme = candidate
            .strip_prefix("https://")
            .or_else(|| candidate.strip_prefix("http://"))?;
        if after_scheme.is_empty() || !after_scheme.contains('.') {
            return None;
        }
    }

    let href = if is_www {
        format!("http://{candidate}")
    } else {
        candidate.to_owned()
    };

    Some((
        Token::Link {
            raw: candidate.to_owned(),
            href,
            title: None,
            text: candidate.to_owned(),
            tokens: vec![Token::Text {
                raw: candidate.to_owned(),
                text: candidate.to_owned(),
                tokens: None,
            }],
        },
        candidate.len(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MARKDOWN_MEANING_CASES: &[&str] = &[
        "Plain response.",
        "The grade cost $0.5664, and the original run is preserved.",
        "The issue is fixed: all 13 queries succeeded.",
        "Completion is 100%\u{2026}",
        "https://example.com",
        "Plain response.   ",
        "Plain response.\t",
        "\nPlain response.\n",
        "\u{00a0}Plain response.\u{00a0}",
        "A paragraph\r---",
        "A paragraph  \rwith a hard break.",
        "We can\u{2014}Code Mode would be useful.\n\nI\u{2019}ll enable the read-only tools.",
        "A paragraph\nwith a soft break.",
        "A paragraph\r\n\r\nAnother paragraph.",
        "A paragraph\n\n\nAnother paragraph.\n",
        "Quotes: \"yes\" and 'no'.",
        "She said \"yes\" and 'no'.",
        "日本語の文章。",
        "Простой текст.",
        "١. العربية",
        "Hello & goodbye <world>.",
        "A paragraph  \nwith a hard break.",
        "Title\n---",
        "- A list\n- Another item",
        "1. A list\n2. Another item",
        "www.example.com",
        "Bold **text** and `code`.",
        "**Done.** The judge made **13 evidence queries**.",
        "The tool is `candidate_evidence`.\n\nIt can query messages.",
        "***Strong emphasis*** and _emphasis_.",
        "A [link](https://example.com) and ![image](./image.png).",
        "A reference [link][id].\n\n[id]: https://example.com",
        "A paragraph\n# Heading",
        "### Heading",
        "####### Paragraph",
        "***",
        "_ _ _",
        "**",
        "*",
        "+ Item",
        "> Quote",
        "A paragraph\n---",
        "A paragraph\n===",
        "a | b\n--- | ---\nc | d",
        "<div>HTML</div>",
        "A paragraph\n    with indentation.",
        "~~Struck~~ text and www.example.com.",
        "A **bold\nsoft break**.",
        "An escaped \\*asterisk\\*.",
        "    indented code",
        "\n    indented code",
        "   ",
    ];

    #[test]
    fn preserves_markdown_parsers_meaning_for_all_small_cases() {
        let base = create_markdown_base();
        for &text in MARKDOWN_MEANING_CASES {
            let expected = base.parse(text);
            if text.contains("indented code") {
                assert_eq!(parse_small_markdown(text), None, "case: {text:?}");
                continue;
            }
            assert_eq!(
                parse_small_markdown(text).as_deref(),
                Some(expected.as_str()),
                "case: {text:?}"
            );
        }
    }

    #[test]
    fn keeps_code_blocks_math_and_large_messages_on_worker_path() {
        assert_eq!(parse_small_markdown("```ts\nconst value = 1\n```"), None);
        assert_eq!(parse_small_markdown("~~~ts\nconst value = 1\n~~~"), None);
        assert_eq!(parse_small_markdown("\\(x + y\\)"), None);
        assert_eq!(parse_small_markdown("$$x + y$$"), None);
        assert_eq!(parse_small_markdown(&"a".repeat(1025)), None);
    }
}
