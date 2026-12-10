//! 1:1 port of `packages/schema/src/design-notice.ts`.

use crate::schema::design;
use crate::schema::session_message;
use regex::Regex;
use serde_json::{Map, Value};
use std::sync::LazyLock;

/// Closes the envelope; user text that would reproduce it is neutralised by `user_text`.
pub const CLOSE: &str = "</design-review>";

/// Column-0 section headings of a rendered review, without their `## ` prefix.
pub struct SectionNames {
    pub operation: &'static str,
    pub message: &'static str,
    pub notes: &'static str,
    pub whiteboards: &'static str,
    pub preview: &'static str,
    pub attachments: &'static str,
    pub next: &'static str,
}

pub const SECTION: SectionNames = SectionNames {
    operation: "Variant operation",
    message: "Message",
    notes: "Notes",
    whiteboards: "Whiteboards",
    preview: "Preview parameters",
    attachments: "Attachments",
    next: "Next step",
};

/// Column-0 labels inside the sections the compact card reads.
pub struct LabelNames {
    pub note: &'static str,
    pub operation: &'static str,
}

pub const LABEL: LabelNames = LabelNames {
    note: "Note: ",
    operation: "Operation: ",
};

const INDENT: &str = "    ";
const ATTACHED: &str = " (attached as a file)";
const APPROVAL_PREFIX: &str = "Design ";
const APPROVAL_SUFFIX: &str = ", approved. Continue in Plan.";

static HEAD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"^<design-review id="([^"]+)" revision="([^"]*)" feedback="([^"]+)"(?: variant="([^"]*)")? ended="(true|false)">"#,
    )
    .unwrap()
});
static NOTES_HEADING_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^Notes \((\d+)\)$").unwrap());
static OPERATION_LINE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^Operation: (.+)$").unwrap());
static ROUND_SUMMARY_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^Round (\d+): ").unwrap());
static ROUND_NEXT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^Feedback round (\d+):").unwrap());
static NOTE_ITEM_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^### \d+\. (.*(?:\n    .*)*)\nNote: (.*(?:\n    .*)*)").unwrap()
});
static ATTACHMENT_LINE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^- image \d+: (.*) \(attached as a file\)$").unwrap());
static APPROVAL_VARIANT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^, variant (.+) \(([a-zA-Z0-9_-]{1,64})\), approved\. Continue in Plan\.$")
        .unwrap()
});

pub struct OpenInput<'a> {
    pub id: &'a str,
    pub revision: &'a str,
    pub feedback: &'a str,
    pub variant: Option<&'a str>,
    pub ended: bool,
}

/// The opening tag; attribute values are expected to be free of quotes and line breaks.
pub fn open(input: OpenInput<'_>) -> String {
    let variant = match input.variant {
        Some(v) if !v.is_empty() => format!(" variant=\"{v}\""),
        _ => String::new(),
    };
    format!(
        "<design-review id=\"{}\" revision=\"{}\" feedback=\"{}\"{variant} ended=\"{}\">",
        input.id, input.revision, input.feedback, input.ended
    )
}

/// Neutralises closing tags and indents continuation lines so user text never sits at column 0.
pub fn user_text(text: &str) -> String {
    let neutralised = text.trim().replace("</design-review", "[/design-review");
    let mut out = String::with_capacity(neutralised.len());
    let mut chars = neutralised.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' && chars.peek() == Some(&'\n') {
            chars.next();
            out.push('\n');
            out.push_str(INDENT);
        } else if ch == '\n' {
            out.push('\n');
            out.push_str(INDENT);
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn notes_heading(count: usize) -> String {
    format!("## {} ({count})", SECTION.notes)
}

/// The line directly under the notes heading.
pub fn notes_summary(count: usize, round: Option<usize>) -> String {
    let prefix = match round {
        Some(r) => format!("Round {r}: "),
        None => String::new(),
    };
    let plural = if count == 1 { "" } else { "s" };
    format!("{prefix}{count} note{plural}, all listed below.")
}

pub fn note_heading(position: usize, label: &str) -> String {
    format!("### {position}. {label}")
}

/// One attached image; `position` counts from 1.
pub fn attachment(position: usize, name: &str) -> String {
    format!("- image {position}: {name}{ATTACHED}")
}

/// The tool call that fetches a review's page-text snapshot; its presence marks a captured snapshot.
pub fn snapshot_request(id: &str, feedback: &str) -> String {
    format!("design_read {{\"id\":\"{id}\",\"section\":\"snapshot\",\"feedback\":\"{feedback}\"}}")
}

pub struct ApprovalLineInput<'a> {
    pub name: &'a str,
    pub revision: &'a str,
    pub variant: Option<&'a design::Variant>,
}

/// The first line of the approval handoff message.
pub fn approval_line(input: ApprovalLineInput<'_>) -> String {
    let variant = match input.variant {
        Some(v) => format!(", variant {} ({})", v.name, v.id),
        None => String::new(),
    };
    format!(
        "{APPROVAL_PREFIX}{}, revision {}{variant}{APPROVAL_SUFFIX}",
        input.name, input.revision
    )
}

fn dedent(value: &str) -> String {
    value.replace(&format!("\n{INDENT}"), "\n")
}

/// Finds a structural section body whose `## <heading>\n` starts either on line 2 (right after the
/// opening tag) or immediately after a blank line (`\n\n## `).
fn find_section(text: &str, matcher: impl Fn(&str) -> bool) -> Option<(&str, &str)> {
    let first_nl = text.find('\n')?;
    let close_marker = format!("\n{CLOSE}");
    let mut search_from = first_nl + 1;

    while search_from <= text.len() {
        let candidate_start = if search_from == first_nl + 1 && text[search_from..].starts_with("## ")
        {
            Some(search_from)
        } else {
            text[search_from.saturating_sub(2)..]
                .find("\n\n## ")
                .map(|rel| search_from.saturating_sub(2) + rel + 2)
        };

        let Some(heading_start) = candidate_start else {
            break;
        };

        let after_hashes = heading_start + 3;
        let Some(line_end_rel) = text[after_hashes..].find('\n') else {
            break;
        };
        let heading_text = &text[after_hashes..after_hashes + line_end_rel];
        let body_start = after_hashes + line_end_rel + 1;

        if matcher(heading_text) {
            let rest = &text[body_start..];
            let end_next_section = rest.find("\n\n## ");
            let end_close = rest.find(&close_marker);
            let body_end = match (end_next_section, end_close) {
                (Some(a), Some(b)) => a.min(b),
                (Some(a), None) => a,
                (None, Some(b)) => b,
                (None, None) => rest.len(),
            };
            return Some((heading_text, &rest[..body_end]));
        }

        search_from = body_start;
    }

    None
}

/// The compact summary of a rendered review message; `None` for any other text.
pub fn feedback(text: &str) -> Option<design::FeedbackNotice> {
    let head = HEAD_RE.captures(text)?;
    let id = design::ID::parse(head.get(1)?.as_str()).ok()?;
    let revision = head.get(2)?.as_str().to_string();
    let feedback_id = session_message::ID::parse(head.get(3)?.as_str()).ok()?;
    let variant = head.get(4).map(|m| m.as_str().to_string());
    let ended = head.get(5)?.as_str() == "true";

    let section = |name: &str| -> &str {
        find_section(text, |h| h == name)
            .map(|(_, body)| body)
            .unwrap_or("")
    };

    let operation = OPERATION_LINE_RE
        .captures(section(SECTION.operation))
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string());

    let (sent, notes_body) = match find_section(text, |h| NOTES_HEADING_RE.is_match(h)) {
        Some((heading_text, body)) => {
            let count = NOTES_HEADING_RE
                .captures(heading_text)
                .and_then(|c| c.get(1))
                .and_then(|m| m.as_str().parse::<i64>().ok());
            (count, body)
        }
        None => (None, ""),
    };

    let round = ROUND_SUMMARY_RE
        .captures(notes_body)
        .and_then(|c| c.get(1))
        .or_else(|| {
            ROUND_NEXT_RE
                .captures(section(SECTION.next))
                .and_then(|c| c.get(1))
        })
        .and_then(|m| m.as_str().parse::<i64>().ok());

    let notes = NOTE_ITEM_RE
        .captures_iter(notes_body)
        .map(|cap| design::FeedbackNoticeNote {
            label: dedent(&cap[1]),
            text: dedent(&cap[2]),
        })
        .collect();

    let attachments = ATTACHMENT_LINE_RE
        .captures_iter(section(SECTION.attachments))
        .map(|cap| cap[1].to_string())
        .collect();

    let snapshot = text.contains(&snapshot_request(id.as_str(), feedback_id.as_str()));

    Some(design::FeedbackNotice {
        id,
        feedback: feedback_id,
        revision,
        variant,
        ended,
        text: dedent(section(SECTION.message)),
        notes,
        sent,
        round,
        attachments,
        snapshot,
        operation,
        target: None,
    })
}

/// The approval card of a Design handoff message; `None` for any other message.
pub fn approval(
    text: &str,
    metadata: Option<&Map<String, Value>>,
) -> Option<design::ApprovalNotice> {
    let meta = metadata?;
    if meta.get("source").and_then(Value::as_str) != Some("design.approval") {
        return None;
    }
    let id = design::ID::parse(meta.get("designID").and_then(Value::as_str)?).ok()?;
    let revision = meta.get("revision").and_then(Value::as_str)?.to_string();

    let line = text.split('\n').next().unwrap_or("");
    let marker = format!(", revision {revision}");
    if !line.starts_with(APPROVAL_PREFIX) {
        return None;
    }
    let at = line.find(&marker)?;
    let rest = &line[at + marker.len()..];
    let variant = if let Some(caps) = APPROVAL_VARIANT_RE.captures(rest) {
        Some(design::Variant {
            id: caps[2].to_string(),
            name: caps[1].to_string(),
        })
    } else if rest == APPROVAL_SUFFIX {
        None
    } else {
        return None;
    };

    Some(design::ApprovalNotice {
        id,
        name: line[APPROVAL_PREFIX.len()..at].to_string(),
        revision,
        variant,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn checkout_id() -> design::ID {
        design::ID::make("design_checkout")
    }

    fn sample_review() -> String {
        [
            r#"<design-review id="design_checkout" revision="rev_1" feedback="msg_review" variant="stone" ended="true">"#,
            "## Message",
            "Looks close",
            "    and nearly done.",
            "",
            "## Notes (2)",
            r#"### 1. h1 "Checkout" — main > h1"#,
            "Note: Make this title more prominent",
            "Context: header",
            "",
            "### 2. page",
            "Note: Add a footer",
            "",
            "## Attachments",
            "- image 1: reference.png (attached as a file)",
            "",
            "## Next step",
            r#"A page-text snapshot was captured; fetch it with design_read {"id":"design_checkout","section":"snapshot","feedback":"msg_review"} if you need page context."#,
            "</design-review>",
        ]
        .join("\n")
    }

    #[test]
    fn recovers_the_compact_card_from_a_rendered_review() {
        assert_eq!(
            feedback(&sample_review()),
            Some(design::FeedbackNotice {
                id: checkout_id(),
                feedback: session_message::ID::make("msg_review"),
                revision: "rev_1".to_string(),
                variant: Some("stone".to_string()),
                ended: true,
                text: "Looks close\nand nearly done.".to_string(),
                notes: vec![
                    design::FeedbackNoticeNote {
                        label: r#"h1 "Checkout" — main > h1"#.to_string(),
                        text: "Make this title more prominent".to_string(),
                    },
                    design::FeedbackNoticeNote {
                        label: "page".to_string(),
                        text: "Add a footer".to_string(),
                    },
                ],
                sent: Some(2),
                round: None,
                attachments: vec!["reference.png".to_string()],
                snapshot: true,
                operation: None,
                target: None,
            })
        );
    }

    #[test]
    fn reads_the_round_and_the_lines_that_say_what_a_long_message_left_out() {
        let rendered = [
            r#"<design-review id="design_checkout" revision="rev_1" feedback="msg_review" variant="stone" ended="false">"#,
            &notes_heading(2),
            &notes_summary(2, Some(9)),
            r#"Backup locators (Context, XPath, Parent) left out to fit; one note in full: design_read {"id":"design_checkout","section":"notes","feedback":"msg_review","note":<n>}"#,
            "",
            &note_heading(1, r#"button[data-design-id="pay"] "Pay""#),
            "Note: Round 3: this label is wrong",
            "    Round 4: so is this one",
            r#"Selected text: "Pay now…" (+1760 more characters; whole note: design_read {"id":"design_checkout","section":"notes","feedback":"msg_review","note":1})"#,
            "",
            &note_heading(2, "svg in button — button > svg:nth-of-type(1)"),
            "Note: Bigger",
            "",
            "## Next step",
            "Feedback round 2: fix everything in this round.",
            "</design-review>",
        ]
        .join("\n");

        let notice = feedback(&rendered).unwrap();
        assert_eq!(
            notice.notes,
            vec![
                design::FeedbackNoticeNote {
                    label: r#"button[data-design-id="pay"] "Pay""#.to_string(),
                    text: "Round 3: this label is wrong\nRound 4: so is this one".to_string(),
                },
                design::FeedbackNoticeNote {
                    label: "svg in button — button > svg:nth-of-type(1)".to_string(),
                    text: "Bigger".to_string(),
                },
            ]
        );
        assert_eq!(notice.sent, Some(2));
        assert_eq!(notice.round, Some(9));
        assert_eq!(
            notes_summary(1, Some(9)),
            "Round 9: 1 note, all listed below."
        );
        assert_eq!(notes_summary(14, None), "14 notes, all listed below.");
    }

    #[test]
    fn a_message_cut_short_by_an_older_renderer_reports_fewer_notes_than_sent() {
        let rendered = [
            r#"<design-review id="design_checkout" revision="rev_1" feedback="msg_review" ended="false">"#,
            "## Notes (14)",
            "",
            r#"### 1. h1 "Checkout" — main > h1"#,
            "Note: Make this title more prominent",
            "Context: header",
            "",
            "### 2. page",
            "Note: Add a foo",
            "[Truncated: 3487 characters omitted; the full notes are stored with feedback msg_review.]",
            "",
            "## Next step",
            "Feedback round 9: fix everything in this round, publish one revision with design_preview.",
            "</design-review>",
        ]
        .join("\n");

        let notice = feedback(&rendered).unwrap();
        assert_eq!(
            notice.notes,
            vec![
                design::FeedbackNoticeNote {
                    label: r#"h1 "Checkout" — main > h1"#.to_string(),
                    text: "Make this title more prominent".to_string(),
                },
                design::FeedbackNoticeNote {
                    label: "page".to_string(),
                    text: "Add a foo".to_string(),
                },
            ]
        );
        assert_eq!(notice.sent, Some(14));
        assert_eq!(notice.round, Some(9));
    }

    #[test]
    fn a_message_without_notes_names_no_count_and_no_round() {
        let rendered = [
            r#"<design-review id="design_checkout" revision="rev_1" feedback="msg_review" ended="false">"#,
            "## Message",
            "Round 5: looks good",
            "    ## Notes (3)",
            "",
            "## Next step",
            "Publish one revision with design_preview.",
            "</design-review>",
        ]
        .join("\n");

        let notice = feedback(&rendered).unwrap();
        assert_eq!(notice.text, "Round 5: looks good\n## Notes (3)");
        assert!(notice.notes.is_empty());
        assert_eq!(notice.sent, None);
        assert_eq!(notice.round, None);
    }

    #[test]
    fn a_heading_on_the_first_line_of_the_message_is_user_text_not_a_section() {
        let parse = |message: &[&str], rest: &[&str]| {
            let mut lines = vec![
                r#"<design-review id="design_checkout" revision="rev_1" feedback="msg_review" ended="false">"#,
                "## Message",
            ];
            lines.extend_from_slice(message);
            lines.push("");
            lines.extend_from_slice(rest);
            lines.push("</design-review>");
            feedback(&lines.join("\n"))
        };

        let h_notes = notes_heading(2);
        let s_notes = notes_summary(2, Some(4));
        let nh1 = note_heading(1, "#a");
        let nh2 = note_heading(2, "#b");
        let notes = [
            h_notes.as_str(),
            s_notes.as_str(),
            "",
            nh1.as_str(),
            "Note: First",
            "",
            nh2.as_str(),
            "Note: Second",
            "",
        ];
        let next = ["## Next step", "Publish one revision with design_preview."];

        let alone = parse(&["## Notes (7)", "    please fix all"], &next).unwrap();
        assert_eq!(alone.text, "## Notes (7)\nplease fix all");
        assert!(alone.notes.is_empty());
        assert_eq!(alone.sent, None);
        assert_eq!(alone.round, None);

        let mut notes_and_next = notes.to_vec();
        notes_and_next.extend_from_slice(&next);
        for message in [
            vec!["## Notes (7)", "    please fix all"],
            vec!["## Notes (7)"],
        ] {
            let notice = parse(&message, &notes_and_next).unwrap();
            assert_eq!(
                notice.notes,
                vec![
                    design::FeedbackNoticeNote {
                        label: "#a".to_string(),
                        text: "First".to_string(),
                    },
                    design::FeedbackNoticeNote {
                        label: "#b".to_string(),
                        text: "Second".to_string(),
                    },
                ]
            );
            assert_eq!(notice.round, Some(4));
            assert!(notice.text.starts_with("## Notes (7)"));
            assert_eq!(notice.sent, Some(notice.notes.len() as i64));
        }

        let mut att_and_next = vec![
            "## Attachments",
            "- image 1: shot.png (attached as a file)",
            "",
        ];
        att_and_next.extend_from_slice(&next);
        let with_att = parse(&["## Attachments", "    see the png"], &att_and_next).unwrap();
        assert_eq!(with_att.text, "## Attachments\nsee the png");
        assert_eq!(with_att.attachments, vec!["shot.png"]);

        let legacy_round = parse(
            &["## Next step", "    Feedback round 12: none"],
            &[
                "## Notes (1)",
                "",
                "### 1. #a",
                "Note: First",
                "",
                "## Next step",
                "Feedback round 9: fix everything in this round.",
            ],
        )
        .unwrap();
        assert_eq!(
            legacy_round.notes,
            vec![design::FeedbackNoticeNote {
                label: "#a".to_string(),
                text: "First".to_string(),
            }]
        );
        assert_eq!(legacy_round.sent, Some(1));
        assert_eq!(legacy_round.round, Some(9));
    }

    #[test]
    fn names_a_variant_operation_and_ignores_other_prompts() {
        let rendered = [
            r#"<design-review id="design_checkout" revision="rev_2" feedback="msg_merge" ended="false">"#,
            "## Variant operation",
            "Operation: merge Spacious + Compact",
            "Kind: merge",
            "</design-review>",
        ]
        .join("\n");
        let notice = feedback(&rendered).unwrap();
        assert_eq!(
            notice.operation.as_deref(),
            Some("merge Spacious + Compact")
        );
        assert_eq!(notice.variant, None);
        assert!(!notice.ended);
        assert!(notice.notes.is_empty());

        assert!(feedback("Please review the checkout page").is_none());
        assert!(
            feedback(r#"<design-review id="checkout" revision="r" feedback="msg_a" ended="false">"#)
                .is_none()
        );
    }

    #[test]
    fn approval_reads_variant_handles_commas_round_trips_and_ignores_malformed() {
        let mut meta = Map::new();
        meta.insert("source".to_string(), json!("design.approval"));
        meta.insert("designID".to_string(), json!("design_checkout"));
        meta.insert("revision".to_string(), json!("rev_4"));

        assert_eq!(
            approval(
                "Design Checkout, revision rev_4, variant Stone (stone), approved. Continue in Plan.\n\nDesign plan: /tmp/plan.md",
                Some(&meta)
            ),
            Some(design::ApprovalNotice {
                id: checkout_id(),
                name: "Checkout".to_string(),
                revision: "rev_4".to_string(),
                variant: Some(design::Variant {
                    id: "stone".to_string(),
                    name: "Stone".to_string(),
                }),
            })
        );

        assert_eq!(
            approval(
                "Design Checkout, mobile, revision rev_4, approved. Continue in Plan.",
                Some(&meta)
            ),
            Some(design::ApprovalNotice {
                id: checkout_id(),
                name: "Checkout, mobile".to_string(),
                revision: "rev_4".to_string(),
                variant: None,
            })
        );

        let stone_warm = design::Variant {
            id: "stone".to_string(),
            name: "Stone, warm".to_string(),
        };
        for variant in [None, Some(stone_warm)] {
            let line = approval_line(ApprovalLineInput {
                name: "Checkout, mobile",
                revision: "rev_4",
                variant: variant.as_ref(),
            });
            let handoff = format!("{line}\n\nDesign plan: /tmp/plan.md");
            assert_eq!(
                approval(&handoff, Some(&meta)),
                Some(design::ApprovalNotice {
                    id: checkout_id(),
                    name: "Checkout, mobile".to_string(),
                    revision: "rev_4".to_string(),
                    variant,
                })
            );
        }

        assert!(
            approval(
                "Design Checkout, revision rev_4, approved. Continue in Plan.",
                None
            )
            .is_none()
        );
        let mut shell_meta = meta.clone();
        shell_meta.insert("source".to_string(), json!("shell"));
        assert!(approval("Shell finished", Some(&shell_meta)).is_none());
        assert!(
            approval(
                "Design Checkout, revision rev_5, approved. Continue in Plan.",
                Some(&meta)
            )
            .is_none()
        );
    }
}
