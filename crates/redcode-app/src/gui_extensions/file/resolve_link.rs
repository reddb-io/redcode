//! 1:1 port of `packages/gui-extensions/src/file/resolve-link.ts`.

use crate::gui_extensions::sdk::{AbortSignal, Files, LineRange};
use crate::util::path::parse_path_line_suffix;
use crate::workspaces::files::path::decode_file_path;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::future::Future;
use std::sync::LazyLock;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedFileLink {
    /// The normalized path: absolute, or relative with any leading `../` kept.
    pub path: String,
    pub selection: Option<LineRange>,
}

/// What a relative path names in the workspace: one file, or several to pick from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum FileLinkTarget {
    File { path: String },
    Picker { query: String },
}

static FRAGMENT_EXT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(\.[a-z0-9]+)#[^/.]*$").unwrap());

/// Extracts a normalized file path and optional 1-based line range from a markdown link or inline-code token.
/// Supports `:line`, `:line:col`, `:start-end`, `#Lstart`, and `#Lstart-Lend`.
pub fn parse_file_link(href: &str) -> ParsedFileLink {
    let raw = href.trim().replace('\\', "/");
    let is_file_url = raw.len() >= 7 && raw[..7].eq_ignore_ascii_case("file://");
    let (extracted_path, selection) = extract_line_selection(&raw, is_file_url);
    ParsedFileLink {
        path: normalize_relative_segments(&extracted_path, is_file_url),
        selection,
    }
}

pub fn is_absolute_link(path: &str) -> bool {
    let b = path.as_bytes();
    (path.len() >= 8 && path[..8].eq_ignore_ascii_case("skill://"))
        || (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'/')
        || path.starts_with('/')
}

pub trait FileLinkSearch {
    type Error;

    fn search(
        &self,
        query: &str,
        limit: usize,
        signal: &AbortSignal,
    ) -> impl Future<Output = Result<Vec<String>, Self::Error>>;
}

pub trait FileLinkChecker: FileLinkSearch + Files {
    fn exists(&self, path: &str) -> impl Future<Output = bool>;
}

/// The workspace files a relative path names: the literal path when it exists, else every file whose path ends with
/// it. One file opens; several open the picker.
pub async fn find_file_link<F: FileLinkSearch>(
    files: &F,
    path: &str,
    signal: &AbortSignal,
) -> Option<FileLinkTarget> {
    let mut query = path;
    while let Some(rest) = query.strip_prefix("../") {
        query = rest;
    }
    if query.is_empty() {
        return None;
    }

    let results = files.search(query, 200, signal).await.unwrap_or_default();
    let mut seen = HashSet::new();
    let suffix = format!("/{query}");
    let matches: Vec<String> = results
        .into_iter()
        .filter(|file| seen.insert(file.clone()))
        .filter(|file| file == query || file.ends_with(&suffix))
        .collect();

    if let Some(literal) = matches.iter().find(|file| file.as_str() == query) {
        return Some(FileLinkTarget::File {
            path: literal.clone(),
        });
    }
    if matches.len() == 1 {
        return Some(FileLinkTarget::File {
            path: matches.into_iter().next().unwrap(),
        });
    }
    if matches.len() > 1 {
        return Some(FileLinkTarget::Picker {
            query: query.to_string(),
        });
    }
    None
}

/// Whether a path named in a message is a file, without reading it: absolute paths by listing their directory,
/// workspace paths by the search index.
pub async fn check_file_link_exists<F: FileLinkChecker>(
    files: &F,
    href: &str,
    signal: &AbortSignal,
) -> bool {
    let parsed = parse_file_link(href);

    // `~` is the server's home folder, which the app cannot expand. A network share (`//host/share`) would make the
    // server connect to the host just to answer.
    if parsed.path.is_empty() || parsed.path.starts_with('~') || parsed.path.starts_with("//") {
        return false;
    }

    if is_absolute_link(&parsed.path) {
        return files.exists(&files.resolve(&parsed.path)).await;
    }

    find_file_link(files, &parsed.path, signal).await.is_some()
}

fn extract_line_selection(input: &str, is_file_url: bool) -> (String, Option<LineRange>) {
    let parsed = parse_path_line_suffix(input);
    if parsed.selection.is_some() || parsed.path != input {
        let path = if is_file_url {
            parsed.path.split('?').next().unwrap_or("").to_string()
        } else {
            parsed.path
        };
        return (path, parsed.selection);
    }

    if !is_file_url {
        return (input.to_string(), None);
    }

    let without_fragment = FRAGMENT_EXT_RE.replace(input, "$1");
    let without_query = without_fragment.split('?').next().unwrap_or("");
    let reparsed = parse_path_line_suffix(without_query);
    (reparsed.path, reparsed.selection)
}

fn strip_leading_slash_drive(value: &str) -> &str {
    let b = value.as_bytes();
    if b.len() >= 4 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' && b[3] == b'/' {
        &value[1..]
    } else {
        value
    }
}

fn normalize_relative_segments(input: &str, decode: bool) -> String {
    let without_protocol = if input.len() >= 7 && input[..7].eq_ignore_ascii_case("file://") {
        let after = &input[7..];
        let is_localhost_slash =
            after.len() >= 10 && after[..10].eq_ignore_ascii_case("localhost/");
        if !after.starts_with('/') && !is_localhost_slash && after.contains('/') {
            format!("//{after}")
        } else {
            let no_host = if is_localhost_slash {
                &after[9..]
            } else if after.eq_ignore_ascii_case("localhost") {
                ""
            } else {
                after
            };
            strip_leading_slash_drive(no_host).to_string()
        }
    } else {
        strip_leading_slash_drive(input).to_string()
    };

    let decoded = if decode {
        decode_file_path(&without_protocol)
    } else {
        without_protocol
    };

    let trimmed = decoded
        .strip_prefix("./")
        .unwrap_or(&decoded)
        .trim_end_matches('/');

    if trimmed.is_empty() {
        return String::new();
    }

    let skill = trimmed.len() >= 8 && trimmed[..8].eq_ignore_ascii_case("skill://");
    let unc = !skill && trimmed.starts_with("//");
    let b = trimmed.as_bytes();
    let is_drive =
        !skill && !unc && b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'/';

    let (prefix, rest): (String, &str) = if skill {
        ("skill://".to_string(), &trimmed[8..])
    } else if unc {
        ("//".to_string(), &trimmed[2..])
    } else if is_drive {
        (format!("{}/", &trimmed[..2]), &trimmed[3..])
    } else if let Some(r) = trimmed.strip_prefix('/') {
        ("/".to_string(), r)
    } else {
        (String::new(), trimmed)
    };

    let mut out: Vec<&str> = Vec::new();
    for part in rest.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            if !out.is_empty() && out.last() != Some(&"..") {
                out.pop();
            } else if prefix.is_empty() {
                out.push("..");
            }
            continue;
        }
        out.push(part);
    }

    format!("{prefix}{}", out.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORKSPACE_FILES: &[&str] = &[
        "src/index.ts",
        "packages/app/src/index.ts",
        "packages/app/src/session/timeline/interaction.ts",
        "packages/session-ui/src/index.ts",
        "packages/session-ui/src/components/markdown.tsx",
        "packages/util/src/path.ts",
        "packages/tui/src/util/path.ts",
    ];

    fn fuzzy_matches(query: &str, target: &str) -> bool {
        let q: Vec<char> = query.to_lowercase().chars().collect();
        let mut qi = 0;
        for ch in target.to_lowercase().chars() {
            if qi < q.len() && ch == q[qi] {
                qi += 1;
            }
        }
        qi == q.len()
    }

    struct MockFiles {
        on_disk: HashSet<String>,
    }

    impl Files for MockFiles {
        fn resolve(&self, path: &str) -> String {
            path.to_string()
        }
    }

    impl FileLinkSearch for MockFiles {
        type Error = ();

        async fn search(
            &self,
            query: &str,
            _limit: usize,
            _signal: &AbortSignal,
        ) -> Result<Vec<String>, ()> {
            Ok(WORKSPACE_FILES
                .iter()
                .filter(|item| fuzzy_matches(query, item))
                .map(|s| (*s).to_string())
                .collect())
        }
    }

    impl FileLinkChecker for MockFiles {
        async fn exists(&self, path: &str) -> bool {
            assert!(!path.starts_with("//"), "checked a network share: {path}");
            self.on_disk.contains(path)
        }
    }

    #[test]
    fn parse_file_link_handles_every_syntax() {
        type ParseCase = (&'static str, &'static str, Option<(u64, u64)>);
        let cases: &[ParseCase] = &[
            ("packages/app/src/app.tsx", "packages/app/src/app.tsx", None),
            (
                "session/timeline/interaction.ts:74",
                "session/timeline/interaction.ts",
                Some((74, 74)),
            ),
            (
                "packages/app/src/workspaces/files/model.tsx:164:11",
                "packages/app/src/workspaces/files/model.tsx",
                Some((164, 164)),
            ),
            (
                "src/components/markdown.tsx:398-410",
                "src/components/markdown.tsx",
                Some((398, 410)),
            ),
            (
                "src/components/markdown.tsx#L398",
                "src/components/markdown.tsx",
                Some((398, 398)),
            ),
            (
                "src/components/markdown.tsx#L398-L410",
                "src/components/markdown.tsx",
                Some((398, 410)),
            ),
            ("file:///C:/repo/a/b.ts?x=1#L3", "C:/repo/a/b.ts", Some((3, 3))),
            ("what?.md", "what?.md", None),
            ("a#b.md#L10", "a#b.md", Some((10, 10))),
            ("foo.ts:0", "foo.ts", None),
            ("./a/../b.ts", "b.ts", None),
            ("..", "..", None),
            ("C:12", "C:12", None),
            (
                "../timeline/interaction.ts:74",
                "../timeline/interaction.ts",
                Some((74, 74)),
            ),
            ("src/C#/a.cs", "src/C#/a.cs", None),
            ("foo#bar.ts", "foo#bar.ts", None),
            ("foo.ts:12:", "foo.ts", Some((12, 12))),
            ("foo.ts:99999999999999999999", "foo.ts", None),
            ("\\\\server\\share\\x.ts", "//server/share/x.ts", None),
            ("file://server/share/x%20y.ts", "//server/share/x y.ts", None),
            ("a%2520b.ts", "a%2520b.ts", None),
            ("C:/foo/../../x.ts", "C:/x.ts", None),
            (
                "file:///C:/tmp/demo%20file.ts:12",
                "C:/tmp/demo file.ts",
                Some((12, 12)),
            ),
            (
                "skill://review/references/style.md",
                "skill://review/references/style.md",
                None,
            ),
        ];

        for &(href, expected_path, expected_sel) in cases {
            let parsed = parse_file_link(href);
            assert_eq!(parsed.path, expected_path, "href={href}");
            assert_eq!(
                parsed.selection,
                expected_sel.map(|(start, end)| LineRange { start, end }),
                "href={href}"
            );
        }
    }

    #[tokio::test]
    async fn find_file_link_resolves_literal_unique_or_picker() {
        let files = MockFiles {
            on_disk: HashSet::new(),
        };
        let signal = AbortSignal::new();

        let cases = [
            (
                "src/index.ts",
                Some(FileLinkTarget::File {
                    path: "src/index.ts".to_string(),
                }),
            ),
            (
                "session/timeline/interaction.ts",
                Some(FileLinkTarget::File {
                    path: "packages/app/src/session/timeline/interaction.ts".to_string(),
                }),
            ),
            (
                "../timeline/interaction.ts",
                Some(FileLinkTarget::File {
                    path: "packages/app/src/session/timeline/interaction.ts".to_string(),
                }),
            ),
            (
                "markdown.tsx",
                Some(FileLinkTarget::File {
                    path: "packages/session-ui/src/components/markdown.tsx".to_string(),
                }),
            ),
            (
                "index.ts",
                Some(FileLinkTarget::Picker {
                    query: "index.ts".to_string(),
                }),
            ),
            (
                "util/path.ts",
                Some(FileLinkTarget::File {
                    path: "packages/tui/src/util/path.ts".to_string(),
                }),
            ),
            ("console.log", None),
            ("session-ui/markdown.tsx", None),
        ];

        for (path, expected) in cases {
            assert_eq!(find_file_link(&files, path, &signal).await, expected, "path={path}");
        }
    }

    #[tokio::test]
    async fn check_file_link_exists_confirms_indexed_and_absolute_files() {
        let files = MockFiles {
            on_disk: HashSet::from(["C:/tmp/out.html".to_string()]),
        };
        let signal = AbortSignal::new();

        assert!(check_file_link_exists(&files, "interaction.ts:74", &signal).await);
        assert!(check_file_link_exists(&files, "index.ts", &signal).await);
        assert!(!check_file_link_exists(&files, "Interaction.ts", &signal).await);
        assert!(check_file_link_exists(&files, "C:/tmp/out.html", &signal).await);
        assert!(!check_file_link_exists(&files, "C:/tmp/missing.html", &signal).await);
        assert!(!check_file_link_exists(&files, "~/README.md", &signal).await);
        assert!(!check_file_link_exists(&files, "\\\\host\\share\\x.ts", &signal).await);
        assert!(!check_file_link_exists(&files, "console.log", &signal).await);
    }
}
