//! 1:1 port of `packages/app/src/composer/editor/dom.ts`.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditorNode {
    Text(String),
    MentionPill { mention: String, text: String },
    Break,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaretAnchor {
    /// Child node index when anchored inside a text node, or `None` when anchored on the parent container.
    pub child: Option<usize>,
    /// Character offset inside the text node (UTF-16 units) or child index on the container.
    pub offset: usize,
}

fn strip_zwsp_utf16_len(s: &str) -> usize {
    s.chars()
        .filter(|&c| c != '\u{200B}')
        .map(char::len_utf16)
        .sum()
}

fn node_length(node: &EditorNode) -> usize {
    match node {
        EditorNode::Break => 1,
        EditorNode::Text(text) | EditorNode::MentionPill { text, .. } => strip_zwsp_utf16_len(text),
    }
}

/// Computes the total logical character length across composer editor nodes,
/// counting `<br>` as 1 and stripping zero-width spaces (`\u{200B}`).
pub fn get_text_length(nodes: &[EditorNode]) -> usize {
    nodes.iter().map(node_length).sum()
}

/// Computes the logical character offset from the start of `nodes` to `anchor`.
pub fn get_cursor_position(nodes: &[EditorNode], anchor: Option<CaretAnchor>) -> usize {
    let Some(anchor) = anchor else {
        return 0;
    };
    match anchor.child {
        None => {
            let end = anchor.offset.min(nodes.len());
            nodes[..end].iter().map(node_length).sum()
        }
        Some(child_idx) => {
            if child_idx >= nodes.len() {
                return 0;
            }
            let prefix: usize = nodes[..child_idx].iter().map(node_length).sum();
            let inside = match &nodes[child_idx] {
                EditorNode::Text(text) => {
                    // Take the first `anchor.offset` UTF-16 code units of `text`, then strip ZWSP.
                    let mut utf16 = 0;
                    let mut taken = String::new();
                    for ch in text.chars() {
                        if utf16 >= anchor.offset {
                            break;
                        }
                        utf16 += ch.len_utf16();
                        taken.push(ch);
                    }
                    strip_zwsp_utf16_len(&taken)
                }
                EditorNode::MentionPill { text, .. } => {
                    if anchor.offset == 0 {
                        0
                    } else {
                        strip_zwsp_utf16_len(text)
                    }
                }
                EditorNode::Break => usize::from(anchor.offset > 0),
            };
            prefix + inside
        }
    }
}

/// Maps a logical character offset `position` back to a DOM-compatible `CaretAnchor`.
pub fn set_cursor_position(nodes: &[EditorNode], position: usize) -> CaretAnchor {
    let mut remaining = position;

    for (index, node) in nodes.iter().enumerate() {
        let length = node_length(node);
        match node {
            EditorNode::Text(_) if remaining <= length => {
                return CaretAnchor {
                    child: Some(index),
                    offset: remaining,
                };
            }
            EditorNode::MentionPill { .. } if remaining <= length => {
                if remaining == 0 {
                    return CaretAnchor {
                        child: None,
                        offset: index,
                    };
                }
                return CaretAnchor {
                    child: None,
                    offset: index + 1,
                };
            }
            EditorNode::Break if remaining <= length => {
                if remaining == 0 {
                    return CaretAnchor {
                        child: None,
                        offset: index,
                    };
                }
                if matches!(nodes.get(index + 1), Some(EditorNode::Text(_))) {
                    return CaretAnchor {
                        child: Some(index + 1),
                        offset: 0,
                    };
                }
                return CaretAnchor {
                    child: None,
                    offset: index + 1,
                };
            }
            _ => {
                remaining = remaining.saturating_sub(length);
            }
        }
    }

    match nodes.last() {
        Some(EditorNode::Text(text)) => CaretAnchor {
            child: Some(nodes.len() - 1),
            offset: text.encode_utf16().count(),
        },
        _ => CaretAnchor {
            child: None,
            offset: nodes.len(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn br() -> EditorNode {
        EditorNode::Break
    }

    fn text(value: &str) -> EditorNode {
        EditorNode::Text(value.to_string())
    }

    fn pill() -> EditorNode {
        EditorNode::MentionPill {
            mention: "file".into(),
            text: "@file".into(),
        }
    }

    #[test]
    fn maps_text_length_and_the_caret_across_zero_width_pills_breaks_and_blank_lines() {
        type CaretCase = (
            &'static str,
            Vec<EditorNode>,
            usize,
            &'static [(usize, Option<usize>, usize)],
        );
        let cases: &[CaretCase] = &[
            (
                "zero-width characters",
                vec![text("ab\u{200B}"), br(), text("cd")],
                5,
                &[(3, Some(2), 0), (4, Some(2), 1)],
            ),
            (
                "pills and breaks",
                vec![text("ab"), pill(), br(), text("cd")],
                10,
                &[(2, Some(0), 2), (7, None, 2), (8, Some(3), 0)],
            ),
            (
                "blank lines",
                vec![text("a"), br(), br(), text("b")],
                4,
                &[(2, None, 2), (3, Some(3), 0)],
            ),
        ];

        for (name, nodes, expected_len, carets) in cases {
            assert_eq!(get_text_length(nodes), *expected_len, "length for {name}");
            for &(position, child, offset) in *carets {
                let anchor = set_cursor_position(nodes, position);
                assert_eq!(
                    anchor,
                    CaretAnchor { child, offset },
                    "anchor for {name} @ {position}"
                );
                assert_eq!(
                    get_cursor_position(nodes, Some(anchor)),
                    position,
                    "round-trip position for {name} @ {position}"
                );
            }
        }
    }
}
