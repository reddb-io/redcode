//! 1:1 port of `packages/gui-extensions/src/browser/history.ts`.

use serde::{Deserialize, Serialize};

/// A page the browser showed, newest first in the history.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Visit {
    pub url: String,
    pub title: String,
    /// The page's icon as a data URL, when it was small enough to keep.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct History {
    pub visits: Vec<Visit>,
}

const MAX_VISITS: usize = 30;
const MAX_STORED_ICON: usize = 6_000;

/// The pages the history records: web pages and workspace files, not blank or internal ones.
pub fn recordable(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("file://")
}

fn storable(icon: Option<&str>) -> Option<&str> {
    icon.filter(|s| !s.is_empty() && s.len() <= MAX_STORED_ICON)
}

/// Puts a visit first, replacing an earlier visit of the same URL, and drops the oldest past the limit.
pub fn remember(visits: &[Visit], url: &str, title: &str, icon: Option<&str>) -> Vec<Visit> {
    let earlier = visits.iter().find(|item| item.url == url);
    let kept = storable(icon)
        .map(str::to_string)
        .or_else(|| earlier.and_then(|e| e.icon.clone()));
    let next_title = if !title.is_empty() {
        title.to_string()
    } else {
        earlier.map(|e| e.title.clone()).unwrap_or_default()
    };

    let mut out = Vec::with_capacity(visits.len().min(MAX_VISITS) + 1);
    out.push(Visit {
        url: url.to_string(),
        title: next_title,
        icon: kept,
    });
    for item in visits {
        if item.url != url {
            out.push(item.clone());
        }
        if out.len() >= MAX_VISITS {
            break;
        }
    }
    out
}

/// The visits with a newly loaded icon on the visit of `url`, or None when nothing would change.
pub fn with_icon(visits: &[Visit], url: &str, icon: &str) -> Option<Vec<Visit>> {
    let stored = storable(Some(icon))?;
    let would_change = visits
        .iter()
        .any(|visit| visit.url == url && visit.icon.as_deref() != Some(stored));
    if !would_change {
        return None;
    }
    Some(
        visits
            .iter()
            .map(|visit| {
                if visit.url == url {
                    Visit {
                        url: visit.url.clone(),
                        title: visit.title.clone(),
                        icon: Some(stored.to_string()),
                    }
                } else {
                    visit.clone()
                }
            })
            .collect(),
    )
}

/// The address without its web scheme or a leading `www.`, as people type it.
pub fn bare(url: &str) -> String {
    let without_scheme = if url.len() >= 8 && url[..8].eq_ignore_ascii_case("https://") {
        &url[8..]
    } else if url.len() >= 7 && url[..7].eq_ignore_ascii_case("http://") {
        &url[7..]
    } else {
        url
    };
    if without_scheme.len() >= 4 && without_scheme[..4].eq_ignore_ascii_case("www.") {
        without_scheme[4..].to_string()
    } else {
        without_scheme.to_string()
    }
}

/// Whether the visit's address begins with what the user typed, so Enter may open it in place of the typed text.
pub fn completes(visit: &Visit, query: &str) -> bool {
    let needle = query.trim().to_lowercase();
    !needle.is_empty() && bare(&visit.url).to_lowercase().starts_with(&needle)
}

/// Visits whose address or title contains the query, case-insensitively.
pub fn suggest(visits: &[Visit], query: &str, limit: usize) -> Vec<Visit> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let matches: Vec<&Visit> = visits
        .iter()
        .filter(|visit| {
            bare(&visit.url).to_lowercase().contains(&needle)
                || visit.title.to_lowercase().contains(&needle)
        })
        .collect();

    let mut out = Vec::with_capacity(limit.min(matches.len()));
    for visit in matches.iter().filter(|v| completes(v, &needle)) {
        if out.len() >= limit {
            break;
        }
        out.push((*visit).clone());
    }
    for visit in matches.iter().filter(|v| !completes(v, &needle)) {
        if out.len() >= limit {
            break;
        }
        out.push((*visit).clone());
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HighlightSegment {
    pub text: String,
    pub matched: bool,
}

/// Splits text around case-insensitive matches of the query, for drawing the matched parts.
pub fn highlight(text: &str, query: &str) -> Vec<HighlightSegment> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return vec![HighlightSegment {
            text: text.to_string(),
            matched: false,
        }];
    }
    let lower = text.to_lowercase();
    // Guard against Unicode case folding changing byte length relative to `text`.
    if lower.len() != text.len() {
        return vec![HighlightSegment {
            text: text.to_string(),
            matched: false,
        }];
    }

    let mut out = Vec::new();
    let mut cursor = 0;
    while cursor < lower.len() {
        let Some(rel) = lower[cursor..].find(&needle) else {
            break;
        };
        let start = cursor + rel;
        let end = start + needle.len();
        if start > cursor {
            out.push(HighlightSegment {
                text: text[cursor..start].to_string(),
                matched: false,
            });
        }
        out.push(HighlightSegment {
            text: text[start..end].to_string(),
            matched: true,
        });
        cursor = end;
    }
    if cursor < text.len() {
        out.push(HighlightSegment {
            text: text[cursor..].to_string(),
            matched: false,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_deduplicates_suggests_and_highlights_visits() {
        assert!(recordable("https://example.com"));
        assert!(recordable("file:///tmp/a.html"));
        assert!(!recordable("about:blank"));

        let v1 = remember(&[], "https://www.example.com/docs", "Docs", Some("data:icon"));
        let v2 = remember(&v1, "https://other.io", "Example Guide", None);
        assert_eq!(bare(&v1[0].url), "example.com/docs");
        assert!(completes(&v1[0], "exa"));
        let suggestions = suggest(&v2, "exa", 5);
        assert_eq!(suggestions[0].url, "https://www.example.com/docs");
        assert_eq!(suggestions[1].url, "https://other.io");

        let segs = highlight("Example Docs", "exa");
        assert_eq!(
            segs,
            vec![
                HighlightSegment {
                    text: "Exa".into(),
                    matched: true
                },
                HighlightSegment {
                    text: "mple Docs".into(),
                    matched: false
                },
            ]
        );
    }
}
