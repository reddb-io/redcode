//! 1:1 port of `packages/session-ui/src/components/markdown-inline-code-kind.ts`.

use crate::util::path::parse_path_line_suffix;

// Common files with no extension. Anything else needs a `.` or `/` to look like a file.
const FILE_NAMES: [&str; 12] = [
    "CHANGELOG",
    "CODEOWNERS",
    "Containerfile",
    "Dockerfile",
    "Gemfile",
    "Justfile",
    "LICENSE",
    "Makefile",
    "Procfile",
    "README",
    "Rakefile",
    "Vagrantfile",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InlineCodeKind {
    Path,
    Url,
}

fn has_scheme_prefix(text: &str) -> bool {
    let Some(idx) = text.find("://") else {
        return false;
    };
    let scheme = &text[..idx];
    let mut bytes = scheme.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    first.is_ascii_alphabetic()
        && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-'))
}

/// `Url` for an http(s) URL, `Path` for anything that could name a file. A `Path` only becomes a
/// link once the host confirms the file exists, so this stays a cheap syntax check.
pub fn inline_code_kind(text: &str) -> Option<InlineCodeKind> {
    let lower_prefix = text.get(..8).unwrap_or(text).to_ascii_lowercase();
    if lower_prefix.starts_with("http://") || lower_prefix.starts_with("https://") {
        return Some(InlineCodeKind::Url);
    }

    if text.is_empty()
        || text.chars().any(char::is_whitespace)
        || has_scheme_prefix(text)
    {
        return None;
    }

    // Code, globs and markup, not paths.
    if text
        .bytes()
        .any(|b| matches!(b, b'{' | b'}' | b'<' | b'>' | b'"' | b'\'' | b'`' | b';' | b'=' | b'|' | b'&' | b'*' | b','))
    {
        return None;
    }

    // A network share (`\\host\share`) would make the server connect to the host just to check it.
    let bytes = text.as_bytes();
    if bytes.len() >= 2
        && matches!(bytes[0], b'\\' | b'/')
        && matches!(bytes[1], b'\\' | b'/')
    {
        return None;
    }

    let path = parse_path_line_suffix(text).path;
    if FILE_NAMES.contains(&path.as_str()) {
        return Some(InlineCodeKind::Path);
    }

    if path.bytes().any(|b| matches!(b, b'.' | b'/' | b'\\'))
        && path.bytes().any(|b| b.is_ascii_alphabetic())
    {
        return Some(InlineCodeKind::Path);
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn treats_possible_paths_as_path() {
        for text in [
            "app.tsx",
            "app.tsx:42",
            "app.tsx#L42-L55",
            "src/file.ts",
            "C:\\tmp\\out.html",
            "/etc/hosts",
            "app/(auth)/[id]/page.tsx",
            "console.log",
            "Dockerfile",
            "Makefile:12",
        ] {
            assert_eq!(inline_code_kind(text), Some(InlineCodeKind::Path), "text={text:?}");
        }
    }

    #[test]
    fn leaves_code_globs_and_network_shares_as_none() {
        for text in [
            "value",
            "readme",
            "1.2.3",
            "127.0.0.1:8080",
            "foo(bar)",
            "a = b",
            "<App />",
            "src/**/*.ts",
            "{ a: 1 }",
            "...",
            "ftp://x/y",
            "\\\\host\\share\\x.ts",
            "//host/share/x.ts",
        ] {
            assert_eq!(inline_code_kind(text), None, "text={text:?}");
        }
    }

    #[test]
    fn detects_http_urls() {
        assert_eq!(
            inline_code_kind("https://opencode.ai/docs"),
            Some(InlineCodeKind::Url)
        );
    }
}
