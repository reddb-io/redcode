//! 1:1 port of `packages/session-ui/src/components/markdown-image.ts`.

use crate::util::path::{is_line_range_hash, parse_path_line_suffix};
use url::Url;

fn replace_backslashes_and_encoded(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let bytes = value.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            out.push('/');
            i += 1;
        } else if i + 2 < bytes.len()
            && bytes[i] == b'%'
            && bytes[i + 1] == b'5'
            && matches!(bytes[i + 2], b'c' | b'C')
        {
            out.push('/');
            i += 3;
        } else {
            let ch = value[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn has_control_chars(s: &str) -> bool {
    s.bytes().any(|b| b <= 0x1f || b == 0x7f)
}

fn decode_uri_component_strict(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = (bytes[i + 1] as char).to_digit(16)?;
            let lo = (bytes[i + 2] as char).to_digit(16)?;
            out.push(((hi << 4) | lo) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn decode_path(value: &str) -> Option<String> {
    let path = decode_uri_component_strict(value)?;
    if has_control_chars(&path) || path.starts_with("//") || path.starts_with("\\\\") {
        return None;
    }
    Some(path)
}

fn has_scheme_prefix(value: &str) -> bool {
    let Some(colon) = value.find(':') else {
        return false;
    };
    let scheme = &value[..colon];
    let mut bytes = scheme.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    first.is_ascii_alphabetic()
        && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-'))
}

fn is_windows_drive_prefix(value: &str) -> bool {
    let b = value.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'/'
}

pub fn local_image_path(source: &str) -> Option<String> {
    // Marked percent-encodes image sources, so `C:\tmp\chart.png` arrives as `C:%5Ctmp%5Cchart.png`.
    let value = replace_backslashes_and_encoded(source.trim());

    if value.is_empty() || has_control_chars(&value) || value.starts_with("//") {
        return None;
    }

    if value
        .get(..5)
        .is_some_and(|p| p.eq_ignore_ascii_case("file:"))
    {
        let url = Url::parse(&value).ok()?;
        if let Some(host) = url.host_str()
            && !host.is_empty()
            && host != "localhost"
        {
            return None;
        }
        let path = url.path();
        let stripped = if path.starts_with('/') && is_windows_drive_prefix(&path[1..]) {
            &path[1..]
        } else {
            path
        };
        return decode_path(stripped);
    }

    if has_scheme_prefix(&value) && !is_windows_drive_prefix(&value) {
        return None;
    }

    decode_path(&value)
}

/// A link is local when it names a file on disk instead of a web resource. Fragment-only and
/// query-only hrefs stay in-page; mailto and other schemes stay external. Line-range fragments
/// such as `#L42` and `#L42-L58` stay attached so the file viewer can select the target lines.
pub fn local_link_path(href: &str) -> Option<String> {
    let value = href.trim();

    if value.is_empty() || value.starts_with('#') || value.starts_with('?') {
        return None;
    }

    let hash = match value.find('#') {
        Some(idx) => &value[idx..],
        None => "",
    };
    let before_qh = value.split(['?', '#']).next().unwrap_or("");
    let target = replace_backslashes_and_encoded(before_qh);

    // `app.tsx:42` is a file and line, not a URL scheme. The `.` or `/` keeps `tel:5551234` external.
    let cited = parse_path_line_suffix(&target);
    let line = if cited.path != target && (cited.path.contains('.') || cited.path.contains('/')) {
        Some(cited)
    } else {
        None
    };

    let base = local_image_path(line.as_ref().map(|l| l.path.as_str()).unwrap_or(&target))?;

    if let Some(sel) = line.and_then(|l| l.selection) {
        if sel.end == sel.start {
            return Some(format!("{base}#L{}", sel.start));
        }
        return Some(format!("{base}#L{}-L{}", sel.start, sel.end));
    }

    if is_line_range_hash(hash) {
        Some(format!("{base}{hash}"))
    } else {
        Some(base)
    }
}

/// Pure host-agnostic image cache state corresponding to `createMarkdownImages`.
pub struct MarkdownImageCache {
    loaded: std::collections::HashMap<String, String>,
}

impl MarkdownImageCache {
    pub fn new() -> Self {
        Self {
            loaded: std::collections::HashMap::new(),
        }
    }

    pub fn sync<F>(&mut self, active_paths: &[&str], mut read: F)
    where
        F: FnMut(&str) -> Option<String>,
    {
        let active: std::collections::HashSet<&str> = active_paths.iter().copied().collect();
        self.loaded.retain(|k, _| active.contains(k.as_str()));
        for &path in active_paths {
            if !self.loaded.contains_key(path)
                && let Some(url) = read(path)
            {
                self.loaded.insert(path.to_owned(), url);
            }
        }
    }

    pub fn get(&self, path: &str) -> Option<&str> {
        self.loaded.get(path).map(String::as_str)
    }

    pub fn dispose(&mut self) {
        self.loaded.clear();
    }
}

impl Default for MarkdownImageCache {
    fn default() -> Self {
        Self::new()
    }
}

pub fn create_markdown_images() -> MarkdownImageCache {
    MarkdownImageCache::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_local_links() {
        let cases = [
            ("./out/report.html", "./out/report.html"),
            ("docs/guide.md#usage", "docs/guide.md"),
            ("src/app.ts#L42", "src/app.ts#L42"),
            ("src/app.ts#L42-L58", "src/app.ts#L42-L58"),
            ("file:///tmp/demo.mp4", "/tmp/demo.mp4"),
            ("file:///C:/tmp/demo%20clip.mp4", "C:/tmp/demo clip.mp4"),
            ("src/app.ts?plain=1", "src/app.ts"),
            ("app.tsx:42", "app.tsx#L42"),
            ("app.tsx:42-50", "app.tsx#L42-L50"),
            ("foo.ts:0", "foo.ts"),
            ("src\\Makefile:10", "src/Makefile#L10"),
        ];
        for (href, expected) in cases {
            assert_eq!(local_link_path(href).as_deref(), Some(expected), "href={href:?}");
        }
    }

    #[test]
    fn keeps_non_local_links_none() {
        for href in [
            "#section",
            "?query",
            "https://example.com/report.html",
            "mailto:dev@example.com",
            "tel:5551234",
            "",
            "  ",
        ] {
            assert_eq!(local_link_path(href), None, "href={href:?}");
        }
    }

    #[test]
    fn recognizes_local_images() {
        let cases = [
            ("C:/tmp/chart.png", "C:/tmp/chart.png"),
            ("C:\\tmp\\chart.png", "C:/tmp/chart.png"),
            ("D:/charts/chart.png", "D:/charts/chart.png"),
            ("Z:\\charts\\chart.png", "Z:/charts/chart.png"),
            ("file:///C:/tmp/chart%20one.png", "C:/tmp/chart one.png"),
            ("file:///d:/charts/chart%20one.png", "d:/charts/chart one.png"),
            ("file:///tmp/chart.png", "/tmp/chart.png"),
            ("file://localhost/tmp/chart.png", "/tmp/chart.png"),
            ("/tmp/chart.png", "/tmp/chart.png"),
            ("./images/chart%20one.svg", "./images/chart one.svg"),
            ("chart.png", "chart.png"),
            ("./chart%25.png", "./chart%.png"),
        ];
        for (source, expected) in cases {
            assert_eq!(
                local_image_path(source).as_deref(),
                Some(expected),
                "source={source:?}"
            );
        }
    }

    #[test]
    fn rejects_non_local_or_invalid_image_sources() {
        for source in [
            "https://example.com/chart.png",
            "http://example.com/chart.png",
            "//example.com/chart.png",
            "\\\\server\\share\\chart.png",
            "file://server/share/chart.png",
            "data:image/png;base64,AA==",
            "blob:https://example.com/image",
            "javascript:alert(1)",
            "custom:image.png",
            "C:chart.png",
            "chart%00.png",
            "chart%ZZ.png",
            "",
        ] {
            assert_eq!(local_image_path(source), None, "source={source:?}");
        }
    }
}
