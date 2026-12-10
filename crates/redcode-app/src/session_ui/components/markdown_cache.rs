//! 1:1 port of `packages/session-ui/src/components/markdown-cache.tsx`.

use crate::session_ui::components::markdown_image::{local_image_path, local_link_path};
use crate::session_ui::components::markdown_worker::MarkdownWorkerDisposedError;
use crate::util::encode::checksum;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::{LazyLock, Mutex};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkdownCacheEntry {
    pub raw: String,
    pub hash: String,
    pub html: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkdownBlockInput<'a> {
    pub raw: &'a str,
    pub src: &'a str,
}

pub const MAX_CACHE_ENTRIES: usize = 200;
pub const MAX_CACHE_BYTES: usize = 32 * 1024 * 1024;

struct CacheSlot {
    key: String,
    value: MarkdownCacheEntry,
    bytes: usize,
}

#[derive(Default)]
struct CacheState {
    entries: VecDeque<CacheSlot>,
    retained_bytes: usize,
}

impl CacheState {
    fn get(&self, key: &str) -> Option<MarkdownCacheEntry> {
        self.entries
            .iter()
            .find(|slot| slot.key == key)
            .map(|slot| slot.value.clone())
    }

    fn touch(&mut self, key: &str, value: MarkdownCacheEntry) {
        if let Some(pos) = self.entries.iter().position(|slot| slot.key == key)
            && let Some(prev) = self.entries.remove(pos)
        {
            self.retained_bytes = self.retained_bytes.saturating_sub(prev.bytes);
        }

        let bytes = 2
            * (key.encode_utf16().count()
                + value.raw.encode_utf16().count()
                + value.html.encode_utf16().count()
                + value.hash.encode_utf16().count());

        self.entries.push_back(CacheSlot {
            key: key.to_owned(),
            value,
            bytes,
        });
        self.retained_bytes += bytes;

        // Keep the newest entry even if it alone exceeds the estimate: preload
        // consumers may need to read it immediately after completion.
        while self.entries.len() > 1
            && (self.entries.len() > MAX_CACHE_ENTRIES || self.retained_bytes > MAX_CACHE_BYTES)
        {
            let Some(oldest) = self.entries.pop_front() else {
                break;
            };
            self.retained_bytes = self.retained_bytes.saturating_sub(oldest.bytes);
        }
    }

    #[cfg(test)]
    fn clear(&mut self) {
        self.entries.clear();
        self.retained_bytes = 0;
    }
}

static CACHE: LazyLock<Mutex<CacheState>> = LazyLock::new(|| Mutex::new(CacheState::default()));

static FORBIDDEN_TAG_BLOCK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<script\b[^>]*>.*?</script>|<style\b[^>]*>.*?</style>").unwrap()
});
static ANCHOR_TAG_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<a\b([^>]*)>").unwrap());
static IMG_TAG_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<img\b([^>]*?)/?>").unwrap());
static ATTR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)([a-z0-9:_-]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?"#).unwrap()
});

fn parse_attrs(raw: &str) -> Vec<(String, Option<String>)> {
    ATTR_RE
        .captures_iter(raw)
        .map(|cap| {
            let name = cap[1].to_ascii_lowercase();
            let value = cap
                .get(2)
                .or_else(|| cap.get(3))
                .or_else(|| cap.get(4))
                .map(|m| m.as_str().to_owned());
            (name, value)
        })
        .collect()
}

fn format_attrs(attrs: &[(String, Option<String>)]) -> String {
    let mut out = String::new();
    for (name, value) in attrs {
        out.push(' ');
        out.push_str(name);
        if let Some(v) = value {
            out.push_str("=\"");
            out.push_str(&v.replace('"', "&quot;"));
            out.push('"');
        }
    }
    out
}

/// Sanitizes rendered HTML, rewriting local links/images to inert `data-local-*` attributes
/// and adding `noopener noreferrer` to `target="_blank"` anchors.
pub fn sanitize_markdown(html: &str) -> String {
    let stripped = FORBIDDEN_TAG_BLOCK_RE.replace_all(html, "");
    let anchors_rewritten = ANCHOR_TAG_RE.replace_all(&stripped, |caps: &regex::Captures<'_>| {
        let mut attrs = parse_attrs(&caps[1]);
        attrs.retain(|(k, _)| k != "data-local-link" && !k.starts_with("on"));

        let href = attrs
            .iter()
            .find(|(k, _)| k == "href")
            .and_then(|(_, v)| v.as_deref())
            .unwrap_or("")
            .to_owned();

        if let Some(path) = local_link_path(&href) {
            attrs.retain(|(k, _)| k != "href" && k != "target" && k != "role" && k != "tabindex");
            attrs.push(("data-local-link".to_owned(), Some(path)));
            attrs.push(("role".to_owned(), Some("link".to_owned())));
            attrs.push(("tabindex".to_owned(), Some("0".to_owned())));
        } else if attrs
            .iter()
            .any(|(k, v)| k == "target" && v.as_deref() == Some("_blank"))
        {
            let mut rel_tokens: Vec<String> = attrs
                .iter()
                .find(|(k, _)| k == "rel")
                .and_then(|(_, v)| v.as_deref())
                .unwrap_or("")
                .split_whitespace()
                .map(str::to_owned)
                .collect();
            if !rel_tokens.iter().any(|t| t == "noopener") {
                rel_tokens.push("noopener".to_owned());
            }
            if !rel_tokens.iter().any(|t| t == "noreferrer") {
                rel_tokens.push("noreferrer".to_owned());
            }
            attrs.retain(|(k, _)| k != "rel");
            attrs.push(("rel".to_owned(), Some(rel_tokens.join(" "))));
        }

        format!("<a{}>", format_attrs(&attrs))
    });

    let images_rewritten =
        IMG_TAG_RE.replace_all(&anchors_rewritten, |caps: &regex::Captures<'_>| {
            let mut attrs = parse_attrs(&caps[1]);
            attrs.retain(|(k, _)| k != "data-local-image" && !k.starts_with("on"));

            let src = attrs
                .iter()
                .find(|(k, _)| k == "src")
                .and_then(|(_, v)| v.as_deref())
                .unwrap_or("")
                .to_owned();

            if let Some(path) = local_image_path(&src) {
                attrs.retain(|(k, _)| k != "src" && k != "srcset");
                attrs.push(("data-local-image".to_owned(), Some(path)));
            }

            format!("<img{}>", format_attrs(&attrs))
        });

    images_rewritten.into_owned()
}

pub fn get_cached_markdown(key: &str) -> Option<MarkdownCacheEntry> {
    CACHE.lock().unwrap().get(key)
}

pub fn touch_cached_markdown(key: &str, value: MarkdownCacheEntry) {
    CACHE.lock().unwrap().touch(key, value);
}

/// Fast-path prose parser matching `parseSmallMarkdown` for simple prose under 1024 chars without math/blocks.
fn parse_small_prose(text: &str) -> Option<String> {
    if text.len() > 1024 || text.contains(r"\(") || text.find('$') != text.rfind('$') {
        return None;
    }
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let is_plain = normalized.chars().all(|c| {
        c.is_alphanumeric()
            || matches!(
                c,
                ' ' | '\t'
                    | '\n'
                    | ','
                    | '.'
                    | ';'
                    | ':'
                    | '!'
                    | '?'
                    | '\''
                    | '"'
                    | '’'
                    | '“'
                    | '”'
                    | '('
                    | ')'
                    | '-'
                    | '–'
                    | '—'
                    | '…'
                    | '$'
                    | '%'
            )
    });
    if !is_plain || normalized.contains("www.") || normalized.contains("  \n") {
        return None;
    }
    for line in normalized.split('\n') {
        if let Some(first) = line.chars().next()
            && (first == ' ' || first == '\t' || first == '-' || first.is_ascii_digit())
        {
            return None;
        }
    }

    let trimmed = normalized.trim_matches('\n');
    let mut html = String::new();
    for para in trimmed.split("\n\n").filter(|p| !p.is_empty()) {
        html.push_str("<p>");
        for ch in para.chars() {
            match ch {
                '"' => html.push_str("&quot;"),
                '\'' => html.push_str("&#39;"),
                other => html.push(other),
            }
        }
        html.push_str("</p>\n");
    }
    Some(html)
}

pub fn get_ready_markdown(
    block: MarkdownBlockInput<'_>,
    key: Option<&str>,
) -> Option<MarkdownCacheEntry> {
    if let Some(k) = key
        && let Some(cached) = get_cached_markdown(k)
        && cached.raw == block.raw
    {
        touch_cached_markdown(k, cached.clone());
        return Some(cached);
    }

    let html = parse_small_prose(block.src)?;
    let hash = checksum(block.raw);
    let result = MarkdownCacheEntry {
        raw: block.raw.to_owned(),
        hash: hash.clone().unwrap_or_default(),
        html: sanitize_markdown(&html),
    };

    if let (Some(k), Some(_)) = (key, hash) {
        touch_cached_markdown(k, result.clone());
    }

    Some(result)
}

pub fn render_cached_markdown<F>(
    block: MarkdownBlockInput<'_>,
    key: Option<&str>,
    aborted: bool,
    parse: F,
) -> Result<MarkdownCacheEntry, MarkdownWorkerDisposedError>
where
    F: FnOnce(&str) -> Result<String, MarkdownWorkerDisposedError>,
{
    if aborted {
        return Err(MarkdownWorkerDisposedError);
    }
    if let Some(k) = key
        && let Some(cached) = get_cached_markdown(k)
        && cached.raw == block.raw
    {
        touch_cached_markdown(k, cached.clone());
        return Ok(cached);
    }

    let raw_html = parse(block.src)?;
    let hash = checksum(block.raw);
    let result = MarkdownCacheEntry {
        raw: block.raw.to_owned(),
        hash: hash.clone().unwrap_or_default(),
        html: sanitize_markdown(&raw_html),
    };

    if let (Some(k), Some(_)) = (key, hash) {
        touch_cached_markdown(k, result.clone());
    }

    Ok(result)
}

pub fn preload_markdown<F>(
    text: &str,
    cache_key: &str,
    aborted: bool,
    parse: F,
) -> Result<(), MarkdownWorkerDisposedError>
where
    F: FnOnce(&str) -> Result<String, MarkdownWorkerDisposedError>,
{
    if aborted {
        return Err(MarkdownWorkerDisposedError);
    }
    let block = MarkdownBlockInput {
        raw: text,
        src: text,
    };
    let key = format!("{cache_key}:0:full");
    if get_ready_markdown(block.clone(), Some(&key)).is_some() {
        return Ok(());
    }
    let _ = render_cached_markdown(block, Some(&key), aborted, parse)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn clear_cache() {
        CACHE.lock().unwrap().clear();
    }

    #[test]
    fn bounds_markdown_cache_by_size_and_retains_recently_used_entries() {
        let _guard = TEST_LOCK.lock().unwrap();
        clear_cache();

        let block = "x".repeat(6 * 1024 * 1024);
        let entry = MarkdownCacheEntry {
            raw: block,
            html: String::new(),
            hash: "hash".to_owned(),
        };
        touch_cached_markdown("budget-a", entry.clone());
        touch_cached_markdown("budget-b", entry.clone());
        touch_cached_markdown("budget-a", entry.clone());
        touch_cached_markdown("budget-c", entry.clone());

        assert_eq!(get_cached_markdown("budget-b"), None);
        assert_eq!(get_cached_markdown("budget-a"), Some(entry.clone()));
        assert_eq!(get_cached_markdown("budget-c"), Some(entry));
    }

    #[test]
    fn replacing_key_updates_size_and_oversized_newest_entry_remains_readable() {
        let _guard = TEST_LOCK.lock().unwrap();
        clear_cache();

        let small = MarkdownCacheEntry {
            raw: "small".to_owned(),
            html: String::new(),
            hash: "hash".to_owned(),
        };
        let oversized = MarkdownCacheEntry {
            raw: "x".repeat(17 * 1024 * 1024),
            html: String::new(),
            hash: "hash".to_owned(),
        };
        touch_cached_markdown("budget-replace", small.clone());
        touch_cached_markdown("budget-replace", oversized.clone());
        assert_eq!(get_cached_markdown("budget-replace"), Some(oversized));

        touch_cached_markdown("budget-next", small.clone());
        assert_eq!(get_cached_markdown("budget-replace"), None);
        assert_eq!(get_cached_markdown("budget-next"), Some(small));
    }

    #[test]
    fn evicts_oldest_entry_when_entry_count_exceeds_200() {
        let _guard = TEST_LOCK.lock().unwrap();
        clear_cache();

        let small = MarkdownCacheEntry {
            raw: "x".to_owned(),
            html: "y".to_owned(),
            hash: "z".to_owned(),
        };
        for index in 0..201 {
            touch_cached_markdown(&format!("count-{index}"), small.clone());
        }
        assert_eq!(get_cached_markdown("count-0"), None);
        assert_eq!(get_cached_markdown("count-200"), Some(small));
    }
}
