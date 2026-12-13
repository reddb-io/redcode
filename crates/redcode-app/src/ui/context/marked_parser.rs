//! 1:1 port of `packages/ui/src/context/marked-parser.tsx`.
//!
//! Adds KaTeX-compatible inline/block math tokenization (`$...$`, `$$...$$`,
//! `\(...\)`, block `$/$$`) and code highlighting on top of `create_markdown_base`.

use std::sync::Arc;

use super::marked_base::{
    ExtensionLevel, GenericToken, Marked, MarkedExtension, MarkedExtensionItem,
    create_markdown_base,
};

pub fn create_markdown_parser<F>(highlight: F) -> Marked
where
    F: Fn(&str, &str) -> String + Send + Sync + 'static,
{
    create_markdown_base()
        .use_extension(markdown_math())
        .with_code_highlighter(Arc::new(highlight))
}

fn escape_math_annotation(tex: &str) -> String {
    let mut out = String::with_capacity(tex.len());
    for ch in tex.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            other => out.push(other),
        }
    }
    out
}

fn render_math(token: &GenericToken) -> String {
    let escaped = escape_math_annotation(&token.text);
    let math_attrs = if token.display_mode {
        " xmlns=\"http://www.w3.org/1998/Math/MathML\" display=\"block\""
    } else {
        " xmlns=\"http://www.w3.org/1998/Math/MathML\""
    };
    let inner = format!(
        "<span class=\"katex\"><span class=\"katex-mathml\"><math{math_attrs}><semantics><mrow>{escaped}</mrow><annotation encoding=\"application/x-tex\">{escaped}</annotation></semantics></math></span><span class=\"katex-html\" aria-hidden=\"true\">{escaped}</span></span>"
    );
    if token.display_mode {
        format!("<span class=\"katex-display\">{inner}</span>")
    } else {
        inner
    }
}

/// Hand-written scanner matching JS `inlineDollarMathRegex`:
/// `/\$\$(?!\$)((?:\\.|[^\\\n])*?(?:\\.|[^\\\n$]))\$\$|\$(?=[^\s$])((?:\\.|[^\\\n$])*?(?:\\\S|[^\s\\$]))\$(?!\w)/y`
/// without regex lookarounds.
fn match_inline_dollar_math(src: &str) -> Option<(usize, &str, bool)> {
    let bytes = src.as_bytes();
    if bytes.first() != Some(&b'$') {
        return None;
    }

    // Branch 1: `$$...$$` where 3rd char is not `$`
    if bytes.get(1) == Some(&b'$') {
        if bytes.get(2) == Some(&b'$') {
            return None;
        }
        let mut i = 2usize;
        let mut has_unit = false;
        let mut last_was_unescaped_dollar = false;

        while i < bytes.len() {
            if bytes[i] == b'\n' {
                return None;
            }
            if has_unit
                && !last_was_unescaped_dollar
                && bytes[i] == b'$'
                && bytes.get(i + 1) == Some(&b'$')
            {
                return Some((i + 2, &src[2..i], true));
            }
            if bytes[i] == b'\\' {
                if i + 1 >= bytes.len() {
                    return None;
                }
                let next_ch = src[i + 1..].chars().next()?;
                if next_ch == '\n' || next_ch == '\r' {
                    return None;
                }
                i += 1 + next_ch.len_utf8();
                has_unit = true;
                last_was_unescaped_dollar = false;
            } else {
                let is_dollar = bytes[i] == b'$';
                let ch = src[i..].chars().next()?;
                i += ch.len_utf8();
                has_unit = true;
                last_was_unescaped_dollar = is_dollar;
            }
        }
        return None;
    }

    // Branch 2: `$...$` following Pandoc's boundaries
    let first_inner = src[1..].chars().next()?;
    if first_inner.is_whitespace() || first_inner == '$' {
        return None;
    }

    let mut i = 1usize;
    let mut has_valid_last = false;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            return None;
        }
        if bytes[i] == b'$' {
            if !has_valid_last {
                return None;
            }
            // `(?!\w)` where JS `\w` is ASCII `[A-Za-z0-9_]`
            if let Some(&after) = bytes.get(i + 1)
                && (after.is_ascii_alphanumeric() || after == b'_')
            {
                return None;
            }
            return Some((i + 1, &src[1..i], false));
        }
        if bytes[i] == b'\\' {
            if i + 1 >= bytes.len() {
                return None;
            }
            let next_ch = src[i + 1..].chars().next()?;
            if next_ch == '\n' || next_ch == '\r' {
                return None;
            }
            has_valid_last = !next_ch.is_whitespace();
            i += 1 + next_ch.len_utf8();
        } else {
            let ch = src[i..].chars().next()?;
            has_valid_last = !ch.is_whitespace();
            i += ch.len_utf8();
        }
    }

    None
}

/// Matches JS `inlineParenMathRegex`: `/^\\\(((?:\\.|[^\\\n])*?)\\\)/`
fn match_inline_paren_math(src: &str) -> Option<(usize, &str)> {
    if !src.starts_with("\\(") {
        return None;
    }
    let bytes = src.as_bytes();
    let mut i = 2usize;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            return None;
        }
        if bytes[i] == b'\\' {
            if bytes.get(i + 1) == Some(&b')') {
                return Some((i + 2, &src[2..i]));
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

/// Matches JS `blockMathRegex`: `/^(\${1,2})\n((?:\\[^]|[^\\])+?)\n\1(?:\n|$)/`
/// without regex backreferences.
fn match_block_math(src: &str) -> Option<(usize, &str, bool)> {
    let (delim, display_mode) = if src.starts_with("$$\n") {
        ("$$", true)
    } else if src.starts_with("$\n") {
        ("$", false)
    } else {
        return None;
    };

    let start = delim.len() + 1;
    let bytes = src.as_bytes();
    let mut i = start;
    let mut has_unit = false;

    while i < bytes.len() {
        if has_unit && bytes[i] == b'\n' && src[i + 1..].starts_with(delim) {
            let after_delim = i + 1 + delim.len();
            if after_delim == bytes.len() {
                return Some((after_delim, &src[start..i], display_mode));
            }
            if bytes[after_delim] == b'\n' {
                return Some((after_delim + 1, &src[start..i], display_mode));
            }
        }

        if bytes[i] == b'\\' {
            if i + 1 >= bytes.len() {
                return None;
            }
            let next_ch = src[i + 1..].chars().next()?;
            i += 1 + next_ch.len_utf8();
            has_unit = true;
        } else {
            let ch = src[i..].chars().next()?;
            i += ch.len_utf8();
            has_unit = true;
        }
    }

    None
}

pub fn markdown_math() -> MarkedExtension {
    MarkedExtension {
        extensions: vec![
            MarkedExtensionItem {
                name: "inlineDollarKatex".to_owned(),
                level: ExtensionLevel::Inline,
                start: Some(Arc::new(|src: &str| src.find('$'))),
                tokenizer: Arc::new(|src: &str| {
                    let (raw_len, inner, display_mode) = match_inline_dollar_math(src)?;
                    Some(GenericToken {
                        kind: "inlineDollarKatex".to_owned(),
                        raw: src[..raw_len].to_owned(),
                        text: inner.trim().to_owned(),
                        display_mode,
                    })
                }),
                renderer: Arc::new(render_math),
            },
            MarkedExtensionItem {
                name: "inlineParenKatex".to_owned(),
                level: ExtensionLevel::Inline,
                // The inline lexer already stops at every backslash. Searching the
                // remaining paragraph for each dollar or code span is quadratic.
                start: None,
                tokenizer: Arc::new(|src: &str| {
                    let (raw_len, inner) = match_inline_paren_math(src)?;
                    Some(GenericToken {
                        kind: "inlineParenKatex".to_owned(),
                        raw: src[..raw_len].to_owned(),
                        text: inner.trim().to_owned(),
                        display_mode: false,
                    })
                }),
                renderer: Arc::new(render_math),
            },
            MarkedExtensionItem {
                name: "blockKatex".to_owned(),
                level: ExtensionLevel::Block,
                start: None,
                tokenizer: Arc::new(|src: &str| {
                    let (raw_len, inner, display_mode) = match_block_math(src)?;
                    Some(GenericToken {
                        kind: "blockKatex".to_owned(),
                        raw: src[..raw_len].to_owned(),
                        text: inner.trim().to_owned(),
                        display_mode,
                    })
                }),
                renderer: Arc::new(|token: &GenericToken| format!("{}\n", render_math(token))),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::ui::context::marked_base::parse_small_markdown;

    fn test_parser() -> Marked {
        create_markdown_parser(|code, language| {
            format!("<pre data-language=\"{language}\">{code}</pre>")
        })
    }

    // --- 1:1 port of packages/ui/src/context/marked-parser.test.ts ---

    #[test]
    fn renders_links_with_application_attributes() {
        let parser = test_parser();
        assert_eq!(
            parser.parse("[OpenCode](https://opencode.ai)"),
            "<p><a href=\"https://opencode.ai\" class=\"external-link\" target=\"_blank\" rel=\"noopener noreferrer\">OpenCode</a></p>\n"
        );
    }

    #[test]
    fn renders_inline_and_block_math() {
        let parser = test_parser();
        assert!(parser.parse("\\(x^2\\)").contains("<span class=\"katex\">"));
        let mixed = parser.parse("€5, $5 and `code` before \\(x^2\\) and $y$.");
        assert_eq!(mixed.matches("<span class=\"katex\">").count(), 2);
        assert!(mixed.contains("€5, $5 and <code>code</code> before "));
        assert!(
            parser
                .parse("$$\nx^2\n$$\n")
                .contains("<span class=\"katex-display\">")
        );
    }

    #[test]
    fn renders_dollar_inline_math() {
        let parser = test_parser();
        let cases = [
            "Energy is $E = mc^2$.",
            "因此 $x^2$ 是正数",
            "因此$x^2$是正数",
            "$a_1$ and $b_1$.",
            "where (i.e. $x$) holds",
            "the $x$-axis",
            "is $x$; y",
            "$x$'s value",
            "ack ($440\\text{ ms}$ IPC p50)",
        ];

        for text in cases {
            let html = parser.parse(text);
            assert!(
                html.contains("<span class=\"katex\">"),
                "expected katex for {text:?}, got {html:?}"
            );
            assert!(
                !html.contains('$'),
                "expected no $ for {text:?}, got {html:?}"
            );
        }
    }

    #[test]
    fn renders_every_dollar_span_in_a_line() {
        let parser = test_parser();
        let html = parser
            .parse("ack ($440\\text{ ms}$ IPC p50, $413\\text{ MB} \\rightarrow 98\\text{ MB}$)");
        assert_eq!(html.matches("<span class=\"katex\">").count(), 2);
        assert!(!html.contains('$'));
    }

    #[test]
    fn keeps_escaped_dollar_inside_dollar_math() {
        let parser = test_parser();
        let html = parser.parse("Escaped $a\\$b$ dollar");
        assert_eq!(html.matches("<span class=\"katex\">").count(), 1);
        assert!(html.contains("<annotation encoding=\"application/x-tex\">a\\$b</annotation>"));
    }

    #[test]
    fn renders_dollar_display_math() {
        let parser = test_parser();
        let cases = [
            "$$E = mc^2$$",
            "Inline $$x$$ display",
            "($$x$$)",
            "$$\na\n\nb\n$$\n",
        ];

        for text in cases {
            let html = parser.parse(text);
            assert!(
                html.contains("<span class=\"katex-display\">"),
                "expected katex-display for {text:?}, got {html:?}"
            );
            assert!(
                !html.contains("$$"),
                "expected no $$ for {text:?}, got {html:?}"
            );
        }
    }

    #[test]
    fn leaves_prices_shell_variables_and_code_as_text() {
        let parser = test_parser();
        let cases = [
            "It costs $5 and $10.",
            "From $5-$10 a month",
            "It costs $5, originally $10, ranging from $1,000 to $2,000.",
            "It costs $5 (or $6) now",
            "between $5 and $6 dollars",
            "paid $5/$6.",
            "Use $HOME and $PATH",
            "Use $HOME/$USER or $PATH:$HOME",
            "Use `$x$` as a placeholder",
            "An escaped \\$x$ dollar",
            "$ x $ has space inside its delimiters",
        ];

        for text in cases {
            let html = parser.parse(text);
            assert!(
                !html.contains("katex"),
                "unexpected katex for {text:?}, got {html:?}"
            );
        }
    }

    #[test]
    fn lexes_dollar_heavy_paragraphs_in_near_linear_time() {
        let parser = test_parser();
        let units = [
            "`a` $5 ",
            "$a ",
            "\\$$a",
            "$a\\\\\\ ",
            "It costs $5, ",
            "with `c` $x_1$ and ",
        ];
        let started_at = Instant::now();
        for unit in units {
            let repeats = 10_000usize.div_ceil(unit.len());
            let input = unit.repeat(repeats);
            let _ = parser.lexer(&input);
        }
        assert!(started_at.elapsed().as_millis() < 500);
    }

    #[test]
    fn uses_configured_code_highlighter() {
        let parser = test_parser();
        assert_eq!(
            parser.parse("```ts\nconst value = 1\n```\n"),
            "<pre data-language=\"ts\">const value = 1</pre>\n"
        );
    }

    #[test]
    fn recognizes_empty_fences_at_eof() {
        let parser = test_parser();
        for fence in ["```", "~~~"] {
            assert_eq!(
                parser.parse(&format!("foo\n{fence}")),
                "<p>foo</p>\n<pre data-language=\"\"></pre>\n"
            );
        }
    }

    #[test]
    fn preserves_emphasis_when_rejecting_outer_reference_link() {
        let parser = test_parser();
        assert_eq!(
            parser.parse("[foo *bar [baz](/url) qux*][ref]\n\n[ref]: /uri"),
            "<p>[foo <em>bar <a href=\"/url\" class=\"external-link\" target=\"_blank\" rel=\"noopener noreferrer\">baz</a> qux</em>]<a href=\"/uri\" class=\"external-link\" target=\"_blank\" rel=\"noopener noreferrer\">ref</a></p>\n"
        );
    }

    #[test]
    fn small_markdown_uses_same_rendering_rules() {
        let parser = test_parser();
        let cases = [
            "Plain text with **bold**, *emphasis*, ~~deleted~~, and `inline code`.",
            "## Heading\n\n> Quote\n\n- [x] Done\n- Nested\n  - item",
            "| A | B |\n| --- | ---: |\n| one | two |",
            "[link](https://example.com \"Title\") and <https://example.com>",
            "[reference][key]\n\n[key]: https://example.com",
            "[foo *bar [baz](/url) qux*][ref]\n\n[ref]: /uri",
            "<img src=\"image.png\" onerror=\"alert(1)\"><script>alert(2)</script>",
            "hello\r\n\r\nworld",
        ];

        for text in cases {
            assert_eq!(
                parse_small_markdown(text).as_deref(),
                Some(parser.parse(text).as_str()),
                "case: {text:?}"
            );
        }
    }

    #[test]
    fn leaves_code_math_and_large_markdown_to_worker() {
        let large = "a".repeat(1025);
        let cases = [
            "```ts\nconst answer = 42\n```",
            "~~~\ncode\n~~~",
            "    indented code",
            "> ```ts\n> const nested = true\n> ```",
            "- item\n\n      nested code",
            "foo\n```",
            "\\(x^2\\)",
            "$$\nx^2\n$$\n",
            "Energy is $E = mc^2$.",
            large.as_str(),
        ];

        for text in cases {
            assert_eq!(parse_small_markdown(text), None, "case: {text:?}");
        }
    }

    // --- 1:1 port of packages/ui/src/context/marked-regression.test.ts ---

    #[test]
    fn preserves_code_spans_adjacent_to_tildes() {
        let marked = Marked::new();

        assert_eq!(
            marked.parse("~`0.1576` to measurement-window-only `0.00092`"),
            "<p>~<code>0.1576</code> to measurement-window-only <code>0.00092</code></p>\n"
        );
        assert_eq!(
            marked.parse("`before`~`after`"),
            "<p><code>before</code>~<code>after</code></p>\n"
        );
        assert_eq!(
            marked.parse("~~`deleted code`~~"),
            "<p><del><code>deleted code</code></del></p>\n"
        );
    }
}
