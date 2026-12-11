//! 1:1 port of `packages/gui-extensions/src/file/artifact.ts`.

pub use crate::runtime::server::types::{FileContent, FileContentType};
use crate::util::base64::{base64_to_bytes, bytes_to_base64};
use anyhow::Result;
use regex::Regex;
use std::sync::LazyLock;

/// Default row retention limit for [`parse_delimited`].
pub const DEFAULT_DELIMITED_LIMIT: usize = 1000;

/// Parsed delimited table returned by [`parse_delimited`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelimitedTable {
    pub rows: Vec<Vec<String>>,
    pub total: usize,
    pub columns: usize,
}

/// One top-level frontmatter entry. `code` marks a nested map or list, shown as its YAML source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontmatterProperty {
    pub key: String,
    pub value: String,
    pub code: bool,
}

/// Output of [`split_frontmatter`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontmatterSplit {
    pub properties: Option<Vec<FrontmatterProperty>>,
    pub body: String,
}

/// Approximate on-disk size of loaded content.
pub fn content_bytes(content: &FileContent) -> u64 {
    if let Some(size) = content.size {
        return size;
    }

    if content.encoding.as_deref() == Some("base64") {
        let padding: u64 = if content.content.ends_with("==") {
            2
        } else if content.content.ends_with('=') {
            1
        } else {
            0
        };
        let raw = ((content.content.len() as u64) * 3) / 4;
        return raw.saturating_sub(padding);
    }

    content.content.len() as u64
}

/// Parse RFC 4180 style delimited text. Quoted fields may contain the delimiter, newlines, and
/// doubled quotes. Rows beyond `limit` are counted but not returned.
pub fn parse_delimited(text: &str, delimiter: &str, limit: Option<usize>) -> DelimitedTable {
    let limit = limit.unwrap_or(DEFAULT_DELIMITED_LIMIT);
    let delim_char = {
        let mut iter = delimiter.chars();
        match (iter.next(), iter.next()) {
            (Some(ch), None) => Some(ch),
            _ => None,
        }
    };

    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut total = 0usize;

    let mut end_row = |row: &mut Vec<String>, field: &mut String| {
        row.push(std::mem::take(field));
        let blank = row.len() == 1 && row[0].is_empty();
        if !blank {
            total += 1;
            if rows.len() < limit {
                rows.push(std::mem::take(row));
            } else {
                row.clear();
            }
        } else {
            row.clear();
        }
    };

    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if quoted {
            if ch != '"' {
                field.push(ch);
                continue;
            }
            if chars.peek() == Some(&'"') {
                field.push('"');
                chars.next();
                continue;
            }
            quoted = false;
            continue;
        }

        if ch == '"' && field.is_empty() {
            quoted = true;
            continue;
        }

        if Some(ch) == delim_char {
            row.push(std::mem::take(&mut field));
            continue;
        }

        if ch == '\r' {
            continue;
        }

        if ch == '\n' {
            end_row(&mut row, &mut field);
            continue;
        }

        field.push(ch);
    }

    if !field.is_empty() || !row.is_empty() {
        end_row(&mut row, &mut field);
    }

    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    DelimitedTable {
        rows,
        total,
        columns,
    }
}

/// The raw bytes of loaded content.
pub fn bytes_from_content(content: &FileContent) -> Result<Vec<u8>> {
    if content.encoding.as_deref() != Some("base64") {
        return Ok(content.content.as_bytes().to_vec());
    }
    base64_to_bytes(&content.content)
}

/// Build a self-contained data URL representing loaded content (headless counterpart of
/// `URL.createObjectURL(new Blob(...))`).
pub fn blob_url_from_content(content: &FileContent) -> Result<String> {
    let mime_type = content
        .mime_type
        .as_deref()
        .unwrap_or("application/octet-stream");
    let bytes = bytes_from_content(content)?;
    let encoded = bytes_to_base64(&bytes);
    Ok(format!("data:{mime_type};base64,{encoded}"))
}

/// Resolve a relative link against a directory. A relative base yields a workspace-relative path
/// and an absolute base an absolute one; `None` when the link climbs past the base's root.
pub fn resolve_artifact_path(base: &str, href: &str) -> Option<String> {
    let target = href.replace('\\', "/");
    if target.starts_with('/') {
        return None;
    }

    let dir = base.replace('\\', "/");
    let mut segments: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();

    for segment in target.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment != ".." {
            segments.push(segment);
            continue;
        }
        segments.pop()?;
    }

    let prefix = if dir.starts_with('/') { "/" } else { "" };
    Some(format!("{prefix}{}", segments.join("/")))
}

static FRONTMATTER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\u{FEFF}?---[ \t]*\r?\n(?:([\s\S]*?)\r?\n)??---[ \t]*(?:\r?\n|$)").unwrap()
});
static CRLF_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\r\n?").unwrap());
static BACKTICKS_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"`+").unwrap());
static KEY_START_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[^\s-]|^-[^\s]").unwrap());
static COMMENT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|\s)#").unwrap());
static PROPERTY_HEAD_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([^\s:][^:]*?):(?:[ \t]+(.*))?$").unwrap());
static QUOTED_VALUE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^"([^"\\]*)"$|^'([^']*)'$"#).unwrap());
static LITERAL_SCALAR_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\|[+-]?\d?$").unwrap());
static FOLDED_SCALAR_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^>[+-]?\d?$").unwrap());

/// Split a leading YAML frontmatter block from Markdown so preview does not render its closing
/// `---` as a setext heading. Top-level `key: value` entries come back as properties; frontmatter
/// this reader cannot split stays in the body as a fenced `yaml` code block. Empty frontmatter is
/// dropped.
pub fn split_frontmatter(text: &str) -> FrontmatterSplit {
    let Some(captures) = FRONTMATTER_RE.captures(text) else {
        return FrontmatterSplit {
            properties: None,
            body: text.to_owned(),
        };
    };

    let matched_len = captures.get(0).map_or(0, |m| m.len());
    let body = &text[matched_len..];
    let raw_yaml = captures.get(1).map_or("", |m| m.as_str());
    let yaml = CRLF_RE.replace_all(raw_yaml, "\n");

    if yaml.trim().is_empty() {
        return FrontmatterSplit {
            properties: None,
            body: body.to_owned(),
        };
    }

    if let Some(properties) = read_properties(&yaml) {
        return FrontmatterSplit {
            properties: Some(properties),
            body: body.to_owned(),
        };
    }

    let longest = BACKTICKS_RE
        .find_iter(&yaml)
        .map(|run| run.as_str().len())
        .max()
        .unwrap_or(0);
    let fence = "`".repeat((longest + 1).max(3));
    let block = format!("{fence}yaml\n{yaml}\n{fence}");
    let next_body = if body.trim().is_empty() {
        block
    } else {
        format!("{block}\n\n{body}")
    };

    FrontmatterSplit {
        properties: None,
        body: next_body,
    }
}

fn read_properties(yaml: &str) -> Option<Vec<FrontmatterProperty>> {
    let lines: Vec<&str> = yaml
        .split('\n')
        .filter(|line| !line.starts_with('#'))
        .collect();
    // A top-level key starts at column 0; a column-0 "- " item belongs to the key above it.
    let starts: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter_map(|(index, line)| KEY_START_RE.is_match(line).then_some(index))
        .collect();

    let first_start = *starts.first()?;
    if lines[..first_start]
        .iter()
        .any(|line| !line.trim().is_empty())
    {
        return None;
    }

    let mut properties = Vec::with_capacity(starts.len());
    for (idx, &start) in starts.iter().enumerate() {
        let end = starts.get(idx + 1).copied().unwrap_or(lines.len());
        let property = read_property(lines[start], &lines[start + 1..end])?;
        properties.push(property);
    }

    Some(properties)
}

fn slice_chars_from(s: &str, start: usize) -> &str {
    match s.char_indices().nth(start) {
        Some((byte_idx, _)) => &s[byte_idx..],
        None => "",
    }
}

fn read_property(head: &str, rest: &[&str]) -> Option<FrontmatterProperty> {
    let captures = PROPERTY_HEAD_RE.captures(head)?;
    let key = captures.get(1)?.as_str();
    let value = captures.get(2).map_or("", |m| m.as_str()).trim();

    let block: &[&str] = match rest.iter().rposition(|line| !line.trim().is_empty()) {
        Some(last_idx) => &rest[..=last_idx],
        None => &[],
    };

    // Only quoted values that close on this line without escapes are read; others fall back to the YAML block.
    if value.starts_with('"') || value.starts_with('\'') {
        let quoted = QUOTED_VALUE_RE.captures(value)?;
        if !block.is_empty() {
            return None;
        }
        let inner = quoted
            .get(1)
            .or_else(|| quoted.get(2))
            .map_or("", |m| m.as_str());
        return Some(FrontmatterProperty {
            key: key.to_owned(),
            value: inner.to_owned(),
            code: false,
        });
    }

    if COMMENT_RE.is_match(value) {
        return None;
    }

    if block.is_empty() {
        return Some(FrontmatterProperty {
            key: key.to_owned(),
            value: value.to_owned(),
            code: false,
        });
    }

    let indent = block
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.chars().count() - line.trim_start().chars().count())
        .min()
        .unwrap_or(0);
    let lines: Vec<&str> = block
        .iter()
        .map(|line| slice_chars_from(line, indent))
        .collect();

    if LITERAL_SCALAR_RE.is_match(value) {
        return Some(FrontmatterProperty {
            key: key.to_owned(),
            value: lines.join("\n"),
            code: false,
        });
    }

    // Folded (`>`) and plain multi-line scalars read as one line.
    if !value.is_empty() {
        let folded = FOLDED_SCALAR_RE.is_match(value);
        if !folded && lines.iter().any(|line| COMMENT_RE.is_match(line)) {
            return None;
        }
        let mut words: Vec<&str> = Vec::with_capacity(lines.len() + 1);
        if !folded {
            words.push(value);
        }
        for line in &lines {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                words.push(trimmed);
            }
        }
        return Some(FrontmatterProperty {
            key: key.to_owned(),
            value: words.join(" "),
            code: false,
        });
    }

    Some(FrontmatterProperty {
        key: key.to_owned(),
        value: lines.join("\n"),
        code: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prop(key: &str, value: &str, code: bool) -> FrontmatterProperty {
        FrontmatterProperty {
            key: key.to_owned(),
            value: value.to_owned(),
            code,
        }
    }

    #[test]
    fn parse_delimited_handles_quotes_embedded_delimiters_newlines_and_crlf() {
        let parsed = parse_delimited(
            "name,note\r\n\"Smith, J\",\"says \"\"hi\"\"\nand more\"\nplain,\n",
            ",",
            None,
        );
        assert_eq!(
            parsed.rows,
            vec![
                vec!["name", "note"],
                vec!["Smith, J", "says \"hi\"\nand more"],
                vec!["plain", ""],
            ]
        );
        assert_eq!(parsed.total, 3);
        assert_eq!(parsed.columns, 2);
    }

    #[test]
    fn parse_delimited_counts_rows_past_the_limit_without_keeping_them() {
        let parsed = parse_delimited("a\tb\n1\t2\n3\t4\n5\t6", "\t", Some(2));
        assert_eq!(parsed.rows.len(), 2);
        assert_eq!(parsed.total, 4);
    }

    #[test]
    fn resolve_artifact_path_resolves_relative_paths() {
        let cases = [
            ("docs", "guide.md", "docs/guide.md"),
            ("docs", "./img/a.png", "docs/img/a.png"),
            ("docs/api", "../index.md", "docs/index.md"),
            ("", "src/app.ts", "src/app.ts"),
            ("docs", "sub\\win.md", "docs/sub/win.md"),
            ("", "docs/guide.md", "docs/guide.md"),
            ("/tmp/notes/", "../out/a.pdf", "/tmp/out/a.pdf"),
            ("C:/tmp/notes/", "img.png", "C:/tmp/notes/img.png"),
            ("/repo", "../shared/report.pdf", "/shared/report.pdf"),
        ];
        for (base, href, expected) in cases {
            assert_eq!(
                resolve_artifact_path(base, href).as_deref(),
                Some(expected),
                "base={base} href={href}"
            );
        }
    }

    #[test]
    fn resolve_artifact_path_rejects_escaping_or_absolute_paths() {
        let cases = [
            ("docs", "../../etc/passwd"),
            ("", "../x"),
            ("docs", "/abs/path"),
        ];
        for (base, href) in cases {
            assert_eq!(
                resolve_artifact_path(base, href),
                None,
                "base={base} href={href}"
            );
        }
    }

    #[test]
    fn split_frontmatter_splits_basic_variants() {
        let release = Some(vec![prop("description", "Release", false)]);
        let primary = Some(vec![prop("mode", "primary", false)]);

        let cases = [
            (
                "LF frontmatter and body",
                "---\ndescription: Release\n---\n# Title",
                FrontmatterSplit {
                    properties: release.clone(),
                    body: "# Title".to_owned(),
                },
            ),
            (
                "CRLF and UTF-8 BOM",
                "\u{FEFF}---\r\ndescription: Release\r\n---\r\n# Title\r\n",
                FrontmatterSplit {
                    properties: release,
                    body: "# Title\r\n".to_owned(),
                },
            ),
            (
                "frontmatter at EOF",
                "---\nmode: primary\n---",
                FrontmatterSplit {
                    properties: primary.clone(),
                    body: String::new(),
                },
            ),
            (
                "frontmatter with trailing blank lines only",
                "---\nmode: primary\n---\n\n",
                FrontmatterSplit {
                    properties: primary,
                    body: "\n".to_owned(),
                },
            ),
            (
                "empty frontmatter before a later thematic break",
                "---\n---\n\nBody\n\n---\n\nFooter",
                FrontmatterSplit {
                    properties: None,
                    body: "\nBody\n\n---\n\nFooter".to_owned(),
                },
            ),
            (
                "whitespace-only frontmatter",
                "---\n  \n---\n# Title",
                FrontmatterSplit {
                    properties: None,
                    body: "# Title".to_owned(),
                },
            ),
        ];

        for (label, input, expected) in cases {
            assert_eq!(split_frontmatter(input), expected, "case={label}");
        }
    }

    #[test]
    fn split_frontmatter_reads_scalars_block_scalars_and_nested_values() {
        let yaml = [
            "# reviewer agent",
            "description: \"Reviews code\"",
            "tools:",
            "  write: false",
            "  bash: false",
            "skills:",
            "- review",
            "prompt: |",
            "  Line one",
            "",
            "  Line two",
            "summary: >",
            "  Folded",
            "  text",
            "note: first",
            "  second",
            "empty:",
            "",
        ]
        .join("\n");

        assert_eq!(
            split_frontmatter(&format!("---\n{yaml}\n---\nBody")).properties,
            Some(vec![
                prop("description", "Reviews code", false),
                prop("tools", "write: false\nbash: false", true),
                prop("skills", "- review", true),
                prop("prompt", "Line one\n\nLine two", false),
                prop("summary", "Folded text", false),
                prop("note", "first second", false),
                prop("empty", "", false),
            ])
        );
    }

    #[test]
    fn split_frontmatter_keeps_unreadable_frontmatter_as_yaml_block() {
        let cases = [
            (
                "a line that is not a key",
                "---\njust text\n---\n# Title",
                FrontmatterSplit {
                    properties: None,
                    body: "```yaml\njust text\n```\n\n# Title".to_owned(),
                },
            ),
            (
                "a top-level list",
                "---\n- one\n- two\n---",
                FrontmatterSplit {
                    properties: None,
                    body: "```yaml\n- one\n- two\n```".to_owned(),
                },
            ),
            (
                "backticks in unreadable frontmatter",
                "---\n- ```ts\n---\n# Title",
                FrontmatterSplit {
                    properties: None,
                    body: "````yaml\n- ```ts\n````\n\n# Title".to_owned(),
                },
            ),
        ];

        for (label, input, expected) in cases {
            assert_eq!(split_frontmatter(input), expected, "case={label}");
        }
    }

    #[test]
    fn split_frontmatter_keeps_comments_and_complex_quotes_as_yaml_block() {
        let cases = [
            ("a trailing comment", "temperature: 0.2 # lower"),
            (
                "a comment in a plain multi-line value",
                "note: first\n  second # more",
            ),
            (
                "a comment after a block scalar indicator",
                "prompt: | # keep\n  Line",
            ),
            ("an escaped double-quoted value", r#"title: "a \"b\"""#),
            ("an escaped single-quoted value", "title: 'it''s'"),
            ("a quoted value that wraps", "description: \"foo\n  bar\""),
            ("a quoted value followed by a comment", r#"title: "a" # note"#),
        ];

        for (label, yaml) in cases {
            assert_eq!(
                split_frontmatter(&format!("---\n{yaml}\n---\nBody")),
                FrontmatterSplit {
                    properties: None,
                    body: format!("```yaml\n{yaml}\n```\n\nBody"),
                },
                "case={label}"
            );
        }
    }

    #[test]
    fn split_frontmatter_reads_hashes_that_are_not_comments() {
        let yaml = [
            r#"title: "a # b""#,
            "tag: C#",
            "summary: >",
            "  # not a comment",
            "prompt: |",
            "  # heading",
        ]
        .join("\n");

        assert_eq!(
            split_frontmatter(&format!("---\n{yaml}\n---\nBody")).properties,
            Some(vec![
                prop("title", "a # b", false),
                prop("tag", "C#", false),
                prop("summary", "# not a comment", false),
                prop("prompt", "# heading", false),
            ])
        );
    }

    #[test]
    fn split_frontmatter_leaves_non_frontmatter_untouched() {
        let cases = [
            ("plain markdown", "# Title\n\n---\n\nSection"),
            (
                "unclosed opening delimiter",
                "---\ndescription: Release\n# Title",
            ),
            (
                "four-dash thematic break on line 1",
                "----\ndescription: Release\n---\n# Title",
            ),
            (
                "four-dash line instead of closing delimiter",
                "---\ndescription: Release\n----\n# Title",
            ),
            (
                "leading blank line before delimiter",
                "\n---\ndescription: Release\n---\n# Title",
            ),
            (
                "delimiter after prose",
                "Intro\n---\ndescription: Release\n---\n# Title",
            ),
        ];

        for (label, input) in cases {
            assert_eq!(
                split_frontmatter(input),
                FrontmatterSplit {
                    properties: None,
                    body: input.to_owned(),
                },
                "case={label}"
            );
        }
    }

    #[test]
    fn content_bytes_and_bytes_from_content_and_blob_url() {
        let explicit = FileContent {
            kind: FileContentType::Binary,
            content: String::new(),
            diff: None,
            patch: None,
            encoding: None,
            mime_type: Some("image/png".to_owned()),
            size: Some(42),
        };
        assert_eq!(content_bytes(&explicit), 42);

        let b64 = FileContent {
            kind: FileContentType::Binary,
            content: "aGVsbG8=".to_owned(),
            diff: None,
            patch: None,
            encoding: Some("base64".to_owned()),
            mime_type: Some("text/plain".to_owned()),
            size: None,
        };
        assert_eq!(content_bytes(&b64), 5);
        assert_eq!(bytes_from_content(&b64).unwrap(), b"hello");
        assert_eq!(
            blob_url_from_content(&b64).unwrap(),
            "data:text/plain;base64,aGVsbG8="
        );

        let text = FileContent {
            kind: FileContentType::Text,
            content: "héllo".to_owned(),
            diff: None,
            patch: None,
            encoding: None,
            mime_type: None,
            size: None,
        };
        assert_eq!(content_bytes(&text), 6);
        assert_eq!(bytes_from_content(&text).unwrap(), "héllo".as_bytes());
        assert!(
            blob_url_from_content(&text)
                .unwrap()
                .starts_with("data:application/octet-stream;base64,")
        );
    }
}
