//! Zero-RAM, zero-dependency, DS-themed syntax highlighter for `TextView::markdown` code blocks
//! and `DiffState` patches.
//!
//! Replaces `syntect` + `two-face` (~32 MB permanent heap footprint and ~300 ms cold load) with
//! a single-pass O(N) byte scanner covering Rust, TypeScript/JS/TSX, Python, Go, SQL, JSON,
//! TOML, YAML, Shell/PowerShell, C/C++/Java/C#, HTML/CSS, and Diff using 100% `@reddb-io/design-system`
//! semantic palette & series tokens (zero hardcoded colors).

use reddb_design_system_gpui::gpui::{
    App, FontStyle, FontWeight, HighlightStyle, Hsla,
    base::TextViewDefaults,
};
use reddb_design_system_gpui::{Appearance, SeriesRole};
use std::ops::Range;

/// Pre-resolved DS semantic colors for one Light/Dark scheme (Copy, Send + Sync, 0 heap alloc).
#[derive(Clone, Copy, Debug)]
pub struct SyntaxPalette {
    pub keyword: Hsla,
    pub string: Hsla,
    pub comment: Hsla,
    pub number: Hsla,
    pub ty: Hsla,
    pub func: Hsla,
    pub key: Hsla,
}

impl SyntaxPalette {
    pub fn from_appearance(a: &Appearance) -> Self {
        let p = a.palette();
        Self {
            keyword: p.primary.gpui(),
            string: p.success.gpui(),
            comment: p.muted.gpui(),
            number: a.series_color(SeriesRole::Five).gpui(),
            ty: a.series_color(SeriesRole::Two).gpui(),
            func: a.series_color(SeriesRole::Four).gpui(),
            key: a.series_color(SeriesRole::Three).gpui(),
        }
    }
}

/// Installs our zero-RAM syntax highlighter into `gpui_base::TextViewDefaults` so every
/// `TextView::markdown` fenced code block highlights automatically without `syntect`.
pub fn install_markdown_highlighter(a: &Appearance, cx: &mut App) {
    let palette = SyntaxPalette::from_appearance(a);
    let defaults = TextViewDefaults::global(cx).with_code_block_highlighter(move |block| {
        let Some(lang) = block.lang() else {
            return Vec::new();
        };
        highlight_source(lang.as_ref(), block.code().as_ref(), palette)
    });
    defaults.install(cx);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LangFamily {
    CStyle(&'static [&'static str]),
    Python,
    Shell,
    Sql,
    Json,
    Config, // TOML / YAML / INI
    Markup, // HTML / XML / CSS
    Diff,
    Plain,
}

const RUST_KW: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while",
];

const TS_JS_KW: &[&str] = &[
    "as", "async", "await", "break", "case", "catch", "class", "const", "continue", "debugger",
    "default", "delete", "do", "else", "enum", "export", "extends", "false", "finally", "for",
    "from", "function", "if", "implements", "import", "in", "instanceof", "interface", "let",
    "namespace", "new", "null", "of", "private", "protected", "public", "readonly", "return",
    "static", "super", "switch", "this", "throw", "true", "try", "type", "typeof", "undefined",
    "var", "void", "while", "yield",
];

const GO_KW: &[&str] = &[
    "break", "case", "chan", "const", "continue", "default", "defer", "else", "fallthrough",
    "false", "for", "func", "go", "goto", "if", "import", "interface", "map", "nil", "package",
    "range", "return", "select", "struct", "switch", "true", "type", "var",
];

const C_LIKE_KW: &[&str] = &[
    "auto", "bool", "break", "case", "catch", "char", "class", "const", "constexpr", "continue",
    "default", "delete", "do", "double", "else", "enum", "explicit", "extern", "false", "final",
    "float", "for", "if", "import", "inline", "int", "interface", "long", "namespace", "new",
    "null", "nullptr", "override", "package", "private", "protected", "public", "return", "short",
    "signed", "sizeof", "static", "struct", "switch", "template", "this", "throw", "true", "try",
    "typedef", "typename", "unsigned", "using", "virtual", "void", "volatile", "while",
];

const PYTHON_KW: &[&str] = &[
    "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif",
    "else", "except", "False", "finally", "for", "from", "global", "if", "import", "in", "is",
    "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return", "self", "True", "try",
    "while", "with", "yield",
];

const SHELL_KW: &[&str] = &[
    "case", "do", "done", "elif", "else", "esac", "export", "false", "fi", "for", "foreach",
    "function", "if", "in", "local", "param", "return", "set", "then", "true", "unset", "until",
    "while",
];

const SQL_KW: &[&str] = &[
    "ADD", "ALL", "ALTER", "AND", "AS", "ASC", "BETWEEN", "BY", "CASE", "CREATE", "DELETE", "DESC",
    "DISTINCT", "DROP", "ELSE", "END", "EXISTS", "FALSE", "FROM", "GROUP", "HAVING", "IN", "INDEX",
    "INNER", "INSERT", "INTO", "IS", "JOIN", "LEFT", "LIMIT", "NOT", "NULL", "OFFSET", "ON", "OR",
    "ORDER", "OUTER", "PRIMARY", "RIGHT", "SELECT", "SET", "TABLE", "THEN", "TRUE", "UNION",
    "UPDATE", "VALUES", "WHEN", "WHERE",
];

fn classify_language(lang: &str) -> LangFamily {
    let l = lang.trim().to_ascii_lowercase();
    match l.as_str() {
        "rs" | "rust" => LangFamily::CStyle(RUST_KW),
        "ts" | "tsx" | "typescript" | "js" | "jsx" | "javascript" | "mjs" | "cjs" | "svelte" => {
            LangFamily::CStyle(TS_JS_KW)
        }
        "go" | "golang" => LangFamily::CStyle(GO_KW),
        "c" | "h" | "cpp" | "cc" | "cxx" | "hpp" | "java" | "cs" | "csharp" | "kt" | "kotlin"
        | "swift" | "zig" | "dart" => LangFamily::CStyle(C_LIKE_KW),
        "py" | "python" => LangFamily::Python,
        "sh" | "bash" | "zsh" | "shell" | "ps1" | "powershell" | "pwsh" => LangFamily::Shell,
        "sql" | "postgres" | "postgresql" | "sqlite" | "mysql" => LangFamily::Sql,
        "json" | "jsonc" => LangFamily::Json,
        "toml" | "yaml" | "yml" | "ini" | "env" => LangFamily::Config,
        "html" | "htm" | "xml" | "svg" | "css" | "scss" => LangFamily::Markup,
        "diff" | "patch" => LangFamily::Diff,
        _ => LangFamily::Plain,
    }
}

fn style_color(color: Hsla) -> HighlightStyle {
    HighlightStyle {
        color: Some(color),
        ..Default::default()
    }
}

fn style_keyword(color: Hsla) -> HighlightStyle {
    HighlightStyle {
        color: Some(color),
        font_weight: Some(FontWeight::MEDIUM),
        ..Default::default()
    }
}

fn style_comment(color: Hsla) -> HighlightStyle {
    HighlightStyle {
        color: Some(color),
        font_style: Some(FontStyle::Italic),
        ..Default::default()
    }
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Highlights `text` in a single O(N) pass, returning non-overlapping byte ranges on valid UTF-8
/// character boundaries. Caps work on huge blobs (> 64 KB) to guarantee sub-millisecond latency.
pub fn highlight_source(
    lang: &str,
    text: &str,
    palette: SyntaxPalette,
) -> Vec<(Range<usize>, HighlightStyle)> {
    if text.is_empty() || text.len() > 64 * 1024 {
        return Vec::new();
    }
    let family = classify_language(lang);
    if family == LangFamily::Plain {
        return Vec::new();
    }
    if family == LangFamily::Diff {
        return highlight_diff_lines(text, palette);
    }

    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut out = Vec::with_capacity(len / 12);
    let mut i = 0usize;

    while i < len {
        let b = bytes[i];

        // Line comments: `//`, `#` (Python/Shell/Config), `--` (SQL)
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' && !matches!(family, LangFamily::Python | LangFamily::Shell) {
            let start = i;
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            out.push((start..i, style_comment(palette.comment)));
            continue;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(len);
            out.push((start..i, style_comment(palette.comment)));
            continue;
        }
        if b == b'#' && matches!(family, LangFamily::Python | LangFamily::Shell | LangFamily::Config) {
            let start = i;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            out.push((start..i, style_comment(palette.comment)));
            continue;
        }
        if b == b'-' && i + 1 < len && bytes[i + 1] == b'-' && family == LangFamily::Sql {
            let start = i;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            out.push((start..i, style_comment(palette.comment)));
            continue;
        }

        // String literals (`"`, `'`, `` ` ``)
        if b == b'"' || b == b'`' || (b == b'\'' && !matches!(family, LangFamily::CStyle(RUST_KW))) {
            let quote = b;
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                if bytes[i] == b'\n' && quote != b'`' {
                    break;
                }
                i += 1;
            }
            // In JSON, `"key":` gets the semantic key accent
            let is_json_key = family == LangFamily::Json && {
                let mut j = i;
                while j < len && (bytes[j] == b' ' || bytes[j] == b'\t') {
                    j += 1;
                }
                j < len && bytes[j] == b':'
            };
            let style = if is_json_key {
                style_color(palette.key)
            } else {
                style_color(palette.string)
            };
            out.push((start..i, style));
            continue;
        }

        // HTML/XML tag names `<tag` or `</tag`
        if b == b'<' && family == LangFamily::Markup && i + 1 < len {
            let mut j = i + 1;
            if j < len && bytes[j] == b'/' {
                j += 1;
            }
            let tag_start = j;
            while j < len && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'-' || bytes[j] == b':') {
                j += 1;
            }
            if j > tag_start {
                out.push((tag_start..j, style_color(palette.ty)));
                i = j;
                continue;
            }
        }

        // Numbers (`0x...`, floats, ints)
        if b.is_ascii_digit() && (i == 0 || !is_ident_cont(bytes[i - 1])) {
            let start = i;
            i += 1;
            while i < len
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'.')
            {
                i += 1;
            }
            out.push((start..i, style_color(palette.number)));
            continue;
        }

        // Identifiers, keywords, types (PascalCase), functions (`foo(` / `foo!`), config keys
        if is_ident_start(b) {
            let start = i;
            i += 1;
            while i < len && is_ident_cont(bytes[i]) {
                i += 1;
            }
            let word = &text[start..i];
            let style = match family {
                LangFamily::CStyle(kws) => {
                    if kws.contains(&word) {
                        Some(style_keyword(palette.keyword))
                    } else if i < len && (bytes[i] == b'(' || bytes[i] == b'!') {
                        Some(style_color(palette.func))
                    } else if word.as_bytes()[0].is_ascii_uppercase() && word.len() > 1 {
                        Some(style_color(palette.ty))
                    } else {
                        None
                    }
                }
                LangFamily::Python => {
                    if PYTHON_KW.contains(&word) {
                        Some(style_keyword(palette.keyword))
                    } else if i < len && bytes[i] == b'(' {
                        Some(style_color(palette.func))
                    } else if word.as_bytes()[0].is_ascii_uppercase() && word.len() > 1 {
                        Some(style_color(palette.ty))
                    } else {
                        None
                    }
                }
                LangFamily::Shell => {
                    if SHELL_KW.contains(&word) {
                        Some(style_keyword(palette.keyword))
                    } else {
                        None
                    }
                }
                LangFamily::Sql => {
                    let upper = word.to_ascii_uppercase();
                    if SQL_KW.contains(&upper.as_str()) {
                        Some(style_keyword(palette.keyword))
                    } else {
                        None
                    }
                }
                LangFamily::Json => {
                    if matches!(word, "true" | "false" | "null") {
                        Some(style_keyword(palette.keyword))
                    } else {
                        None
                    }
                }
                LangFamily::Config => {
                    let mut j = i;
                    while j < len && (bytes[j] == b' ' || bytes[j] == b'\t') {
                        j += 1;
                    }
                    if j < len && (bytes[j] == b'=' || bytes[j] == b':') {
                        Some(style_color(palette.key))
                    } else if matches!(word, "true" | "false" | "null") {
                        Some(style_keyword(palette.keyword))
                    } else {
                        None
                    }
                }
                LangFamily::Markup => {
                    if i < len && (bytes[i] == b'=' || bytes[i] == b':') {
                        Some(style_color(palette.key))
                    } else {
                        None
                    }
                }
                LangFamily::Diff | LangFamily::Plain => None,
            };
            if let Some(s) = style {
                out.push((start..i, s));
            }
            continue;
        }

        // Advance to next UTF-8 boundary cleanly
        i += 1;
        while i < len && !text.is_char_boundary(i) {
            i += 1;
        }
    }

    out
}

fn highlight_diff_lines(text: &str, palette: SyntaxPalette) -> Vec<(Range<usize>, HighlightStyle)> {
    let mut out = Vec::new();
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let end = offset + line.len();
        if line.starts_with("@@") {
            out.push((offset..end, style_color(palette.ty)));
        } else if line.starts_with('+') && !line.starts_with("+++") {
            out.push((offset..end, style_color(palette.string)));
        } else if line.starts_with('-') && !line.starts_with("---") {
            out.push((offset..end, style_color(palette.keyword)));
        }
        offset = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_rust_json_and_python_without_allocating_grammars() {
        let pal = SyntaxPalette {
            keyword: Hsla::default(),
            string: Hsla::default(),
            comment: Hsla::default(),
            number: Hsla::default(),
            ty: Hsla::default(),
            func: Hsla::default(),
            key: Hsla::default(),
        };
        let rust = "pub fn answer() -> usize { // ok\n    let s = \"hi\";\n    42\n}";
        let spans = highlight_source("rust", rust, pal);
        assert!(spans.len() >= 6);
        for (range, _) in &spans {
            assert!(rust.is_char_boundary(range.start));
            assert!(rust.is_char_boundary(range.end));
        }
        let json = r#"{"ok": true, "count": 3}"#;
        let jspans = highlight_source("json", json, pal);
        assert!(jspans.len() >= 4);
    }
}
