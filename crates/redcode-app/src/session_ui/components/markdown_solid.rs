//! 1:1 port of `packages/session-ui/src/components/markdown-solid.tsx`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum MarkdownNode {
    Element {
        key: String,
        tag: String,
        attributes: BTreeMap<String, String>,
        children: Vec<MarkdownNode>,
        #[serde(skip_serializing_if = "Option::is_none")]
        animate: Option<bool>,
    },
    Text {
        key: String,
        text: String,
    },
    Word {
        key: String,
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        animate: Option<bool>,
    },
}

impl MarkdownNode {
    pub fn key(&self) -> &str {
        match self {
            Self::Element { key, .. } | Self::Text { key, .. } | Self::Word { key, .. } => key,
        }
    }
}

/// Stateful host-independent counterpart to `createMarkdownRenderer`.
#[derive(Clone, Debug)]
pub struct MarkdownRenderer {
    nodes: Vec<MarkdownNode>,
    disposed: bool,
}

impl MarkdownRenderer {
    pub fn nodes(&self) -> &[MarkdownNode] {
        &self.nodes
    }

    pub fn update(&mut self, next: &str, next_words: bool, animate: bool) {
        if self.disposed {
            return;
        }
        self.nodes = parse_markdown_nodes(next, next_words, animate);
    }

    pub fn dispose(&mut self) {
        self.disposed = true;
        self.nodes.clear();
    }

    pub fn is_disposed(&self) -> bool {
        self.disposed
    }
}

pub fn create_markdown_renderer(html: &str, words: bool) -> MarkdownRenderer {
    MarkdownRenderer {
        nodes: parse_markdown_nodes(html, words, false),
        disposed: false,
    }
}

pub fn parse_markdown_nodes(html: &str, words: bool, animate: bool) -> Vec<MarkdownNode> {
    let dom = parse_html_fragment(html);
    dom.into_iter()
        .enumerate()
        .flat_map(|(index, node)| parse_node(&node, &index.to_string(), words, animate, false, None))
        .collect()
}

#[derive(Debug)]
enum DomNode {
    Text(String),
    Element {
        tag: String,
        attributes: BTreeMap<String, String>,
        children: Vec<DomNode>,
    },
}

fn parse_node(
    node: &DomNode,
    key: &str,
    words: bool,
    animate: bool,
    inline_code: bool,
    parent_tag: Option<&str>,
) -> Vec<MarkdownNode> {
    match node {
        DomNode::Text(data) => {
            if !words {
                return vec![MarkdownNode::Text {
                    key: key.to_owned(),
                    text: data.clone(),
                }];
            }

            let pieces: Vec<String> = if inline_code {
                data.chars().map(|c| c.to_string()).collect()
            } else {
                split_preserving_whitespace_captures(data)
            };

            pieces
                .into_iter()
                .enumerate()
                .filter_map(|(index, text)| {
                    if text.is_empty() {
                        return None;
                    }
                    let piece_key = format!("{key}:{index}");
                    if text.chars().all(char::is_whitespace) {
                        Some(MarkdownNode::Text {
                            key: piece_key,
                            text,
                        })
                    } else {
                        Some(MarkdownNode::Word {
                            key: piece_key,
                            text,
                            animate: if animate { Some(true) } else { None },
                        })
                    }
                })
                .collect()
        }
        DomNode::Element {
            tag,
            attributes,
            children,
        } => {
            let is_inline_code_el = tag == "code" && parent_tag != Some("pre");
            let child_inline_code = inline_code || is_inline_code_el;
            let parsed_children = children
                .iter()
                .enumerate()
                .flat_map(|(index, child)| {
                    parse_node(
                        child,
                        &format!("{key}.{index}"),
                        words,
                        animate,
                        child_inline_code,
                        Some(tag.as_str()),
                    )
                })
                .collect();

            vec![MarkdownNode::Element {
                key: key.to_owned(),
                tag: tag.clone(),
                attributes: attributes.clone(),
                children: parsed_children,
                animate: if words && animate && is_inline_code_el {
                    Some(true)
                } else {
                    None
                },
            }]
        }
    }
}

/// Exact equivalent of JS `str.split(/(\s+)/)`:
/// alternates non-whitespace and whitespace chunks, keeping empty leading/trailing
/// chunks when the string starts or ends with whitespace so capture indices match JS.
fn split_preserving_whitespace_captures(text: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut cursor = 0usize;
    let bytes = text.as_bytes();
    let len = bytes.len();

    while cursor < len {
        // Find next whitespace run.
        let mut ws_start = None;
        for (offset, ch) in text[cursor..].char_indices() {
            if ch.is_whitespace() {
                ws_start = Some(cursor + offset);
                break;
            }
        }

        let Some(ws_start) = ws_start else {
            parts.push(text[cursor..].to_owned());
            return parts;
        };

        // Push non-whitespace prefix (may be empty if string starts with whitespace!).
        parts.push(text[cursor..ws_start].to_owned());

        let mut ws_end = len;
        for (offset, ch) in text[ws_start..].char_indices() {
            if !ch.is_whitespace() {
                ws_end = ws_start + offset;
                break;
            }
        }

        parts.push(text[ws_start..ws_end].to_owned());
        cursor = ws_end;
        if cursor == len {
            parts.push(String::new());
        }
    }

    parts
}

fn is_void_tag(tag: &str) -> bool {
    matches!(
        tag,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

fn decode_html_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        if let Some(semi) = rest.find(';') {
            let entity = &rest[1..semi];
            let decoded = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" | "#39" | "#x27" | "#X27" => Some('\''),
                "nbsp" => Some('\u{00A0}'),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => entity[1..]
                    .parse::<u32>()
                    .ok()
                    .and_then(char::from_u32),
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &rest[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &rest[1..];
    }
    out.push_str(rest);
    out
}

fn parse_html_fragment(html: &str) -> Vec<DomNode> {
    let mut stack: Vec<(String, BTreeMap<String, String>, Vec<DomNode>)> = Vec::new();
    let mut roots: Vec<DomNode> = Vec::new();
    let bytes = html.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    let push_node = |node: DomNode,
                     stack: &mut [(String, BTreeMap<String, String>, Vec<DomNode>)],
                     roots: &mut Vec<DomNode>| {
        if let Some(parent) = stack.last_mut() {
            parent.2.push(node);
        } else {
            roots.push(node);
        }
    };

    while i < len {
        if bytes[i] == b'<' {
            // Comment `<!-- ... -->`
            if html[i..].starts_with("<!--") {
                if let Some(end) = html[i + 4..].find("-->") {
                    i = i + 4 + end + 3;
                } else {
                    break;
                }
                continue;
            }

            // Closing tag `</tag>`
            if i + 1 < len
                && bytes[i + 1] == b'/'
                && let Some(gt) = html[i + 2..].find('>')
            {
                let close_name = html[i + 2..i + 2 + gt].trim().to_ascii_lowercase();
                i = i + 2 + gt + 1;
                if let Some(pos) = stack.iter().rposition(|(tag, _, _)| *tag == close_name) {
                    while stack.len() > pos {
                        let (tag, attributes, children) = stack.pop().unwrap();
                        push_node(
                            DomNode::Element {
                                tag,
                                attributes,
                                children,
                            },
                            &mut stack,
                            &mut roots,
                        );
                    }
                }
                continue;
            }

            // Opening tag `<tag attr="val" ...>`
            if let Some((tag, attributes, self_closing, next_i)) = parse_open_tag(html, i) {
                i = next_i;
                if self_closing || is_void_tag(&tag) {
                    push_node(
                        DomNode::Element {
                            tag,
                            attributes,
                            children: Vec::new(),
                        },
                        &mut stack,
                        &mut roots,
                    );
                } else {
                    stack.push((tag, attributes, Vec::new()));
                }
                continue;
            }
        }

        // Text until next `<`
        let start = i;
        i += 1;
        while i < len && bytes[i] != b'<' {
            i += 1;
        }
        let text = decode_html_entities(&html[start..i]);
        if !text.is_empty() {
            push_node(DomNode::Text(text), &mut stack, &mut roots);
        }
    }

    while let Some((tag, attributes, children)) = stack.pop() {
        push_node(
            DomNode::Element {
                tag,
                attributes,
                children,
            },
            &mut stack,
            &mut roots,
        );
    }

    roots
}

fn parse_open_tag(
    html: &str,
    start: usize,
) -> Option<(String, BTreeMap<String, String>, bool, usize)> {
    let bytes = html.as_bytes();
    let len = bytes.len();
    let mut i = start + 1;
    if i >= len || !bytes[i].is_ascii_alphabetic() {
        return None;
    }

    let name_start = i;
    while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b':') {
        i += 1;
    }
    let tag = html[name_start..i].to_ascii_lowercase();
    let mut attributes = BTreeMap::new();
    let mut self_closing = false;

    loop {
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len {
            return None;
        }
        if bytes[i] == b'>' {
            return Some((tag, attributes, self_closing, i + 1));
        }
        if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'>' {
            self_closing = true;
            return Some((tag, attributes, self_closing, i + 2));
        }

        let attr_start = i;
        while i < len
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'>'
            && bytes[i] != b'/'
        {
            i += 1;
        }
        if i == attr_start {
            i += 1;
            continue;
        }
        let attr_name = html[attr_start..i].to_ascii_lowercase();

        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let value = if i < len && bytes[i] == b'=' {
            i += 1;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < len && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                i += 1;
                let val_start = i;
                while i < len && bytes[i] != quote {
                    i += 1;
                }
                let val = decode_html_entities(&html[val_start..i]);
                if i < len {
                    i += 1;
                }
                val
            } else {
                let val_start = i;
                while i < len && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                    i += 1;
                }
                decode_html_entities(&html[val_start..i])
            }
        } else {
            String::new()
        };

        attributes.insert(attr_name, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attrs(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    #[test]
    fn assigns_stable_paths_to_elements_and_individual_words() {
        assert_eq!(
            parse_markdown_nodes(
                r#"<p class="lead">Hello <strong>streaming</strong> world</p>"#,
                true,
                false
            ),
            vec![MarkdownNode::Element {
                key: "0".to_owned(),
                tag: "p".to_owned(),
                attributes: attrs(&[("class", "lead")]),
                children: vec![
                    MarkdownNode::Word {
                        key: "0.0:0".to_owned(),
                        text: "Hello".to_owned(),
                        animate: None,
                    },
                    MarkdownNode::Text {
                        key: "0.0:1".to_owned(),
                        text: " ".to_owned(),
                    },
                    MarkdownNode::Element {
                        key: "0.1".to_owned(),
                        tag: "strong".to_owned(),
                        attributes: BTreeMap::new(),
                        children: vec![MarkdownNode::Word {
                            key: "0.1.0:0".to_owned(),
                            text: "streaming".to_owned(),
                            animate: None,
                        }],
                        animate: None,
                    },
                    MarkdownNode::Text {
                        key: "0.2:1".to_owned(),
                        text: " ".to_owned(),
                    },
                    MarkdownNode::Word {
                        key: "0.2:2".to_owned(),
                        text: "world".to_owned(),
                        animate: None,
                    },
                ],
                animate: None,
            }]
        );
    }

    #[test]
    fn keeps_completed_block_text_compact() {
        assert_eq!(
            parse_markdown_nodes("<p>Hello world</p>", false, false),
            vec![MarkdownNode::Element {
                key: "0".to_owned(),
                tag: "p".to_owned(),
                attributes: BTreeMap::new(),
                children: vec![MarkdownNode::Text {
                    key: "0.0".to_owned(),
                    text: "Hello world".to_owned(),
                }],
                animate: None,
            }]
        );
    }

    #[test]
    fn marks_streamed_inline_code_for_animation() {
        let expected_chars: Vec<MarkdownNode> = "file.ts:29-43"
            .chars()
            .enumerate()
            .map(|(index, ch)| MarkdownNode::Word {
                key: format!("0.0.0:{index}"),
                text: ch.to_string(),
                animate: Some(true),
            })
            .collect();

        assert_eq!(
            parse_markdown_nodes("<p><code>file.ts:29-43</code></p>", true, true),
            vec![MarkdownNode::Element {
                key: "0".to_owned(),
                tag: "p".to_owned(),
                attributes: BTreeMap::new(),
                children: vec![MarkdownNode::Element {
                    key: "0.0".to_owned(),
                    tag: "code".to_owned(),
                    attributes: BTreeMap::new(),
                    children: expected_chars,
                    animate: Some(true),
                }],
                animate: None,
            }]
        );
    }

    #[test]
    fn marks_words_for_animation_only_when_requested() {
        let first_word = |nodes: Vec<MarkdownNode>| -> MarkdownNode {
            nodes
                .into_iter()
                .flat_map(|node| match node {
                    MarkdownNode::Element { children, .. } => children,
                    other => vec![other],
                })
                .next()
                .unwrap()
        };

        assert_eq!(
            first_word(parse_markdown_nodes("<p>Hello</p>", true, false)),
            MarkdownNode::Word {
                key: "0.0:0".to_owned(),
                text: "Hello".to_owned(),
                animate: None,
            }
        );
        assert_eq!(
            first_word(parse_markdown_nodes("<p>Hello</p>", true, true)),
            MarkdownNode::Word {
                key: "0.0:0".to_owned(),
                text: "Hello".to_owned(),
                animate: Some(true),
            }
        );
    }
}
