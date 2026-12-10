//! 1:1 port of `packages/gui-extensions/src/microsoft-office/links.ts`.

pub use crate::gui_extensions::microsoft_office::word_protocol::WordLink;
use url::Url;

/// A document's link address, normalized, when the host may open it; None otherwise, so the link stays text.
pub fn external_url(href: &str) -> Option<String> {
    let url = Url::parse(href).ok()?;
    match url.scheme() {
        "http" | "https" | "mailto" => Some(url.as_str().to_string()),
        _ => None,
    }
}

/// Where a Word link leads, if it is one a reader may follow: a bookmark in the document, or an `external_url`.
pub fn word_link(href: Option<&str>) -> Option<WordLink> {
    let href = href?;
    if href.is_empty() {
        return None;
    }

    if let Some(bookmark) = href.strip_prefix('#') {
        return if bookmark.is_empty() {
            None
        } else {
            Some(WordLink::Internal {
                bookmark: bookmark.to_string(),
            })
        };
    }

    external_url(href).map(|url| WordLink::External { url })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_url_allows_web_and_mail_addresses() {
        assert_eq!(
            external_url("https://example.com/a b").as_deref(),
            Some("https://example.com/a%20b")
        );
        assert_eq!(
            external_url("http://example.com").as_deref(),
            Some("http://example.com/")
        );
        assert_eq!(
            external_url("mailto:someone@example.com").as_deref(),
            Some("mailto:someone@example.com")
        );
        assert_eq!(
            external_url("HTTPS://EXAMPLE.COM/#Sheet2!A1").as_deref(),
            Some("https://example.com/#Sheet2!A1")
        );
    }

    #[test]
    fn external_url_refuses_other_schemes_and_non_urls() {
        for value in [
            "javascript:alert(1)",
            "file:///C:/Windows/System32/calc.exe",
            "data:text/html,<script>alert(1)</script>",
            "tel:+15550100",
            "vbscript:msgbox",
            "example.com/page",
        ] {
            assert_eq!(external_url(value), None, "value={value}");
        }
    }

    #[test]
    fn word_link_follows_bookmarks_and_allowed_addresses() {
        assert_eq!(
            word_link(Some("#_Toc123")),
            Some(WordLink::Internal {
                bookmark: "_Toc123".to_string()
            })
        );
        assert_eq!(
            word_link(Some("https://example.com")),
            Some(WordLink::External {
                url: "https://example.com/".to_string()
            })
        );
        assert_eq!(
            word_link(Some("mailto:someone@example.com")),
            Some(WordLink::External {
                url: "mailto:someone@example.com".to_string()
            })
        );
    }

    #[test]
    fn word_link_leaves_other_links_as_text() {
        assert_eq!(word_link(None), None);
        for value in [
            "",
            "#",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "data:text/plain,hi",
            "tel:+15550100",
        ] {
            assert_eq!(word_link(Some(value)), None, "value={value}");
        }
    }
}
