//! 1:1 port of `packages/session-ui/src/components/markdown-session-links.ts`.

use std::sync::{Arc, Mutex};

const SESSION_PREFIX: &str = "ses_";
const SESSION_ID_LEN: usize = 30; // "ses_" (4) + 26 alphanumeric chars

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

pub fn is_exact_session_id(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == SESSION_ID_LEN
        && bytes.starts_with(SESSION_PREFIX.as_bytes())
        && bytes[4..].iter().all(u8::is_ascii_alphanumeric)
}

fn find_session_id_matches(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut matches = Vec::new();
    let mut i = 0;
    while i + SESSION_ID_LEN <= bytes.len() {
        let Some(rel) = text[i..].find(SESSION_PREFIX) else {
            break;
        };
        let start = i + rel;
        let end = start + SESSION_ID_LEN;
        if end > bytes.len() {
            break;
        }
        let prev_ok = start == 0 || !is_ident_byte(bytes[start - 1]);
        let next_ok = end == bytes.len() || !is_ident_byte(bytes[end]);
        let suffix_ok = bytes[start + 4..end].iter().all(u8::is_ascii_alphanumeric);
        if prev_ok && next_ok && suffix_ok {
            matches.push((start, end));
            i = end;
        } else {
            i = start + SESSION_PREFIX.len();
        }
    }
    matches
}

fn session_button_html(id: &str, inner: &str) -> String {
    format!(
        "<button type=\"button\" class=\"markdown-session-link\" data-session-id=\"{id}\">{inner}</button>"
    )
}

fn has_markdown_block_element(html: &str) -> bool {
    const BLOCK_TAGS: &[&str] = &[
        "p",
        "li",
        "blockquote",
        "td",
        "th",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
    ];
    let bytes = html.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_alphabetic() {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end].is_ascii_alphanumeric() {
                end += 1;
            }
            let tag = html[start..end].to_ascii_lowercase();
            let boundary_ok = end < bytes.len()
                && matches!(bytes[end], b'>' | b'/' | b' ' | b'\t' | b'\n' | b'\r');
            if boundary_ok && BLOCK_TAGS.contains(&tag.as_str()) {
                return true;
            }
            i = end;
        } else {
            i += 1;
        }
    }
    false
}

/// Transforms rendered markdown HTML, wrapping complete `ses_...` IDs in prose and inline `<code>`
/// tags with `<button type="button" class="markdown-session-link" data-session-id="...">`,
/// while leaving fenced `<pre>`, existing `<a>`, `<button>`, and unparsed fallback HTML untouched.
pub fn mark_session_links(html: &str) -> String {
    if !html.contains(SESSION_PREFIX) {
        return html.to_string();
    }
    if !has_markdown_block_element(html) {
        return html.to_string();
    }

    let mut out = String::with_capacity(html.len() + 64);
    let mut stack: Vec<String> = Vec::new();
    let bytes = html.as_bytes();
    let mut i = 0;

    let in_tag = |stack: &[String], tags: &[&str]| {
        stack.iter().any(|t| tags.contains(&t.as_str()))
    };

    while i < bytes.len() {
        if bytes[i] == b'<' {
            let Some(rel_close) = html[i..].find('>') else {
                out.push_str(&html[i..]);
                break;
            };
            let tag_end = i + rel_close + 1;
            let tag_slice = &html[i..tag_end];
            let inner = tag_slice[1..tag_slice.len() - 1].trim();

            if let Some(closing) = inner.strip_prefix('/') {
                let name = closing
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if let Some(pos) = stack.iter().rposition(|t| t == &name) {
                    stack.truncate(pos);
                }
                out.push_str(tag_slice);
                i = tag_end;
                continue;
            }

            let self_closing = inner.ends_with('/');
            let name = inner
                .trim_end_matches('/')
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();

            // Inline `<code>ses_...</code>` outside `<pre>`, `<a>`, `<button>`.
            if name == "code"
                && !self_closing
                && !in_tag(&stack, &["pre", "a", "button"])
                && let Some(close_rel) = html[tag_end..].find("</code>")
            {
                let content = &html[tag_end..tag_end + close_rel];
                if !content.contains('<') && is_exact_session_id(content) {
                    let full_code = format!("{tag_slice}{content}</code>");
                    out.push_str(&session_button_html(content, &full_code));
                    i = tag_end + close_rel + "</code>".len();
                    continue;
                }
            }

            if !self_closing
                && !name.is_empty()
                && !name.starts_with('!')
                && !matches!(name.as_str(), "br" | "hr" | "img" | "input" | "meta" | "link")
            {
                stack.push(name);
            }
            out.push_str(tag_slice);
            i = tag_end;
        } else {
            let text_end = html[i..].find('<').map_or(html.len(), |rel| i + rel);
            let text = &html[i..text_end];
            if !in_tag(&stack, &["a", "button", "code", "pre"]) && text.contains(SESSION_PREFIX) {
                let matches = find_session_id_matches(text);
                if matches.is_empty() {
                    out.push_str(text);
                } else {
                    let mut start = 0;
                    for (m_start, m_end) in matches {
                        out.push_str(&text[start..m_start]);
                        let id = &text[m_start..m_end];
                        out.push_str(&session_button_html(id, id));
                        start = m_end;
                    }
                    out.push_str(&text[start..]);
                }
            } else {
                out.push_str(text);
            }
            i = text_end;
        }
    }

    out
}

pub type SessionLinkHandler = Arc<dyn Fn(&str) + Send + Sync>;

/// Delegated session-link click controller mirroring `setupSessionLinks`.
#[derive(Clone)]
pub struct SessionLinkController {
    active: Arc<Mutex<bool>>,
    open: Arc<dyn Fn() -> Option<SessionLinkHandler> + Send + Sync>,
}

impl SessionLinkController {
    /// Handles a click on an element with an optional closest `button[data-session-id]`.
    /// Returns `true` when the click was handled (stopPropagation).
    pub fn handle_click(&self, default_prevented: bool, session_id: Option<&str>) -> bool {
        if default_prevented || !*self.active.lock().unwrap() {
            return false;
        }
        let Some(id) = session_id.filter(|s| !s.is_empty()) else {
            return false;
        };
        let Some(handler) = (self.open)() else {
            return false;
        };
        handler(id);
        true
    }

    pub fn dispose(&self) {
        *self.active.lock().unwrap() = false;
    }
}

pub fn setup_session_links<F>(open: F) -> SessionLinkController
where
    F: Fn() -> Option<SessionLinkHandler> + Send + Sync + 'static,
{
    SessionLinkController {
        active: Arc::new(Mutex::new(true)),
        open: Arc::new(open),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST: &str = "ses_0123456789abcdefghijklmnop";
    const SECOND: &str = "ses_abcdefghijklmnopqrstuvwxyz";

    fn extract_buttons(html: &str) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let needle = "data-session-id=\"";
        let mut cursor = 0;
        while let Some(rel) = html[cursor..].find(needle) {
            let id_start = cursor + rel + needle.len();
            let id_end = id_start + html[id_start..].find('"').unwrap();
            let id = html[id_start..id_end].to_string();
            let content_start = id_end + html[id_end..].find('>').unwrap() + 1;
            let content_end = content_start + html[content_start..].find("</button>").unwrap();
            let content = html[content_start..content_end].to_string();
            out.push((id, content));
            cursor = content_end + "</button>".len();
        }
        out
    }

    fn strip_tags(html: &str) -> String {
        let mut out = String::new();
        let mut in_tag = false;
        for ch in html.chars() {
            match ch {
                '<' => in_tag = true,
                '>' => in_tag = false,
                _ if !in_tag => out.push(ch),
                _ => {}
            }
        }
        out
    }

    #[test]
    fn links_complete_ids_in_prose_and_inline_code_without_changing_fenced_code_or_existing_links() {
        let html = format!(
            "<p>Open {FIRST}, then <code>{SECOND}</code>. See <a href=\"/docs\">{FIRST}</a>.</p><pre><code>{FIRST}</code></pre>"
        );
        let marked = mark_session_links(&html);

        let buttons = extract_buttons(&marked);
        let ids: Vec<&str> = buttons.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, vec![FIRST, SECOND]);
        assert_eq!(buttons[0].1, FIRST);
        assert_eq!(buttons[1].1, format!("<code>{SECOND}</code>"));
        assert!(marked.contains(&format!("<pre><code>{FIRST}</code></pre>")));
        assert!(marked.contains(&format!("<a href=\"/docs\">{FIRST}</a>")));
        assert_eq!(
            strip_tags(&marked),
            format!("Open {FIRST}, then {SECOND}. See {FIRST}.{FIRST}")
        );
    }

    #[test]
    fn ignores_incomplete_ids_identifiers_code_snippets_and_ids_in_urls() {
        let html = format!(
            "<p>ses_123 and x{FIRST} and {FIRST}more and <code>{FIRST}extra</code> and <a href=\"https://example.com/{FIRST}\">{FIRST}</a></p>"
        );
        let marked = mark_session_links(&html);
        assert!(extract_buttons(&marked).is_empty());
    }

    #[test]
    fn does_not_link_an_unparsed_fenced_block_while_the_markdown_worker_is_pending() {
        let html = format!("```text<br>{FIRST}<br>```");
        let marked = mark_session_links(&html);
        assert!(extract_buttons(&marked).is_empty());
    }

    #[test]
    fn delegates_keyboard_activated_clicks_to_the_latest_rendered_id() {
        let opened = Arc::new(Mutex::new(Vec::<String>::new()));
        let opened_ref = opened.clone();
        let controller = setup_session_links(move || {
            let opened_ref = opened_ref.clone();
            Some(Arc::new(move |id: &str| {
                opened_ref.lock().unwrap().push(id.to_string());
            }))
        });

        let marked1 = mark_session_links(&format!("<p>{FIRST}</p>"));
        let buttons1 = extract_buttons(&marked1);
        assert!(controller.handle_click(false, Some(&buttons1[0].0)));

        let marked2 = mark_session_links(&format!("<p><code>{SECOND}</code></p>"));
        let buttons2 = extract_buttons(&marked2);
        assert!(marked2.contains("type=\"button\""));
        assert!(controller.handle_click(false, Some(&buttons2[0].0)));

        assert_eq!(*opened.lock().unwrap(), vec![FIRST, SECOND]);

        controller.dispose();
        assert!(!controller.handle_click(false, Some(&buttons2[0].0)));
        assert_eq!(*opened.lock().unwrap(), vec![FIRST, SECOND]);
    }
}
