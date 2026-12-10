//! Lightweight streaming Markdown + `ReviewReport` block parser and GPUI renderer.

use redcode_client::{ReviewReport, ReviewSeverity, ReviewVerdict};
use reddb_design_system_gpui::{
    Appearance, TextRole,
    app::Pill,
    base::{Badge, Card, CodeBlock, Eyebrow, Heading, Text, Tone},
    gpui::{AnyElement, IntoElement as _, ParentElement as _, SharedString, Styled as _, div, px},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkdownBlock {
    Heading { level: u8, text: String },
    Code { language: Option<String>, code: String },
    Review(ReviewReport),
    BulletList(Vec<String>),
    Quote(String),
    Paragraph(String),
}

/// Parses assistant Markdown text into structured blocks, promoting valid fenced `ReviewReport`
/// JSON blocks into native review cards.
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

        // Fenced code block
        if let Some(rest) = trimmed.strip_prefix("```") {
            let lang = rest.trim();
            let language = if lang.is_empty() {
                None
            } else {
                Some(lang.to_owned())
            };
            i += 1;
            let mut code_lines = Vec::new();
            while i < lines.len() && !lines[i].trim().starts_with("```") {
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

        // ATX Heading (# .. ###)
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

        // Blockquote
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

        // Bullet or numbered list
        if is_list_item(trimmed).is_some() {
            let mut items = Vec::new();
            while i < lines.len() {
                if let Some(item) = is_list_item(lines[i].trim()) {
                    items.push(item.to_owned());
                    i += 1;
                } else {
                    break;
                }
            }
            blocks.push(MarkdownBlock::BulletList(items));
            continue;
        }

        // Paragraph until next blank line or block opener
        let mut para = Vec::new();
        while i < lines.len() {
            let t = lines[i].trim();
            if t.is_empty()
                || t.starts_with("```")
                || t.starts_with("# ")
                || t.starts_with("## ")
                || t.starts_with("### ")
                || t.starts_with("> ")
                || is_list_item(t).is_some()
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

fn is_list_item(line: &str) -> Option<&str> {
    if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
        return Some(rest.trim());
    }
    let bytes = line.as_bytes();
    let mut digits = 0;
    while digits < bytes.len() && bytes[digits].is_ascii_digit() {
        digits += 1;
    }
    if digits > 0 && bytes.get(digits) == Some(&b'.') && bytes.get(digits + 1) == Some(&b' ') {
        return Some(line[digits + 2..].trim());
    }
    None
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
    let s = a.spatial();
    let p = a.palette();
    let blocks = parse_markdown_blocks(text);
    let mut col = div().w_full().flex().flex_col().gap(s.gap_sm());

    for (idx, block) in blocks.into_iter().enumerate() {
        match block {
            MarkdownBlock::Heading { level, text } => {
                if level == 1 {
                    col = col.child(Heading::new(a, text));
                } else if level == 2 {
                    col = col.child(Text::new(a, text).role(TextRole::Heading).medium(true));
                } else {
                    col = col.child(Eyebrow::new(a, text));
                }
            }
            MarkdownBlock::Code { language, code } => {
                let mut cb = CodeBlock::new(
                    a,
                    SharedString::from(format!("{id_prefix}-code-{idx}")),
                    code,
                );
                if let Some(lang) = language {
                    cb = cb.language(lang);
                }
                col = col.child(cb);
            }
            MarkdownBlock::Review(report) => {
                col = col.child(render_review_card(a, id_prefix, idx, report));
            }
            MarkdownBlock::BulletList(items) => {
                let mut list = div().w_full().flex().flex_col().gap(px(3.));
                for item in items {
                    list = list.child(
                        div()
                            .flex()
                            .flex_row()
                            .items_start()
                            .gap(s.gap_sm())
                            .child(Text::new(a, "•").role(TextRole::Body).muted(true))
                            .child(div().flex_1().min_w_0().child(Text::new(a, item).role(TextRole::Body))),
                    );
                }
                col = col.child(list);
            }
            MarkdownBlock::Quote(text) => {
                col = col.child(
                    div()
                        .w_full()
                        .pl(s.inset_sm())
                        .border_l_2()
                        .border_color(p.border.gpui())
                        .child(Text::new(a, text).role(TextRole::Body).muted(true)),
                );
            }
            MarkdownBlock::Paragraph(text) => {
                col = col.child(Text::new(a, text).role(TextRole::Body));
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

    for (f_idx, finding) in report.findings.into_iter().enumerate() {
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
                Text::new(a, format!("Suggestion: {suggestion}"))
                    .role(TextRole::Caption),
            );
        }
        let _ = f_idx;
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
- Checked worker tunnel
- Verified tests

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
}
