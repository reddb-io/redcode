//! 1:1 port of `packages/gui-extensions/src/review/kinds.ts`.

use crate::gui_extensions::review::contract::ChangeKind;
use crate::gui_extensions::review::contributions::FileDiffInfo;
use regex::Regex;
use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

pub type RenderDiff = FileDiffInfo;

static HUNK_LINE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^@@ ").unwrap());

pub fn normalize_path(value: &str) -> String {
    let slashes = value.replace('\\', "/");
    let trimmed = slashes.trim_matches('/');
    let mut out = String::with_capacity(trimmed.len());
    let mut prev_slash = false;
    for ch in trimmed.chars() {
        if ch == '/' {
            if !prev_slash {
                out.push('/');
            }
            prev_slash = true;
        } else {
            out.push(ch);
            prev_slash = false;
        }
    }
    out
}

pub fn filter_renderable_diff(value: &FileDiffInfo) -> bool {
    !value.file.is_empty() || value.file.is_empty()
}

pub fn review_diff_needs_load(diff: &RenderDiff) -> bool {
    if diff.additions == 0 && diff.deletions == 0 {
        return false;
    }
    diff.patch.is_empty() || !HUNK_LINE_RE.is_match(&diff.patch)
}

fn is_windows_root(root: &str) -> bool {
    let b = root.as_bytes();
    (b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':')
        || (b.len() == 3
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && matches!(b[2], b'/' | b'\\'))
}

pub fn review_root_directory(root: &str) -> String {
    if root == "/" || is_windows_root(root) {
        root.to_string()
    } else {
        root.trim_end_matches(['/', '\\']).to_string()
    }
}

pub fn review_diff_directory(root: &str, file: &str) -> String {
    let path = normalize_path(file);
    let separator = if root.contains('\\') { '\\' } else { '/' };
    let base = review_root_directory(root);

    let Some(index) = path.rfind('/') else {
        return base;
    };

    let dir_part = path[..index].replace('/', &separator.to_string());
    if base.ends_with(separator) {
        format!("{base}{dir_part}")
    } else {
        format!("{base}{separator}{dir_part}")
    }
}

fn merge_kind(a: Option<ChangeKind>, b: ChangeKind) -> ChangeKind {
    match a {
        None => b,
        Some(prev) if prev == b => prev,
        Some(_) => ChangeKind::Mix,
    }
}

pub fn review_diff_kinds(diffs: &[RenderDiff]) -> HashMap<String, ChangeKind> {
    let mut out = HashMap::new();

    for diff in diffs {
        let file = normalize_path(&diff.file);
        let kind = match diff.status.as_str() {
            "added" => ChangeKind::Add,
            "deleted" => ChangeKind::Del,
            _ => ChangeKind::Mix,
        };
        out.insert(file.clone(), kind);

        let parts: Vec<&str> = file.split('/').collect();
        for idx in 0..parts.len().saturating_sub(1) {
            let dir = parts[..=idx].join("/");
            if dir.is_empty() {
                continue;
            }
            let merged = merge_kind(out.get(&dir).copied(), kind);
            out.insert(dir, merged);
        }
    }

    out
}

pub fn filter_review_files(files: &[String], query: &str) -> Vec<String> {
    let value = query.trim().to_lowercase();
    if value.is_empty() {
        return files.to_vec();
    }
    files
        .iter()
        .filter(|file| file.to_lowercase().contains(&value))
        .cloned()
        .collect()
}

/// Depth-first file order with directories before sibling files, as the change tree lists them.
pub fn sort_review_paths<S: AsRef<str>>(paths: &[S]) -> Vec<String> {
    struct Node {
        name: String,
        path: String,
        file: bool,
        original: String,
    }

    let mut nodes: BTreeMap<String, Node> = BTreeMap::new();
    for value in paths {
        let raw = value.as_ref();
        let file = normalize_path(raw);
        if file.is_empty() {
            continue;
        }
        let parts: Vec<&str> = file.split('/').collect();
        for (index, &name) in parts.iter().enumerate() {
            let path = parts[..=index].join("/");
            if nodes.contains_key(&path) {
                continue;
            }
            let leaf = index == parts.len() - 1;
            nodes.insert(
                path.clone(),
                Node {
                    name: name.to_string(),
                    path: path.clone(),
                    file: leaf,
                    original: if leaf { raw.to_string() } else { path },
                },
            );
        }
    }

    let mut children: HashMap<String, Vec<Node>> = HashMap::new();
    for node in nodes.into_values() {
        let parent = match node.path.rfind('/') {
            Some(idx) => node.path[..idx].to_string(),
            None => String::new(),
        };
        children.entry(parent).or_default().push(node);
    }

    for list in children.values_mut() {
        list.sort_by(|a, b| {
            if a.file != b.file {
                return if a.file {
                    std::cmp::Ordering::Greater
                } else {
                    std::cmp::Ordering::Less
                };
            }
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.name.cmp(&b.name))
        });
    }

    let mut out = Vec::new();
    let mut stack: Vec<Node> = children
        .remove("")
        .unwrap_or_default()
        .into_iter()
        .rev()
        .collect();

    while let Some(node) = stack.pop() {
        if node.file {
            out.push(node.original);
            continue;
        }
        if let Some(kids) = children.remove(&node.path) {
            stack.extend(kids.into_iter().rev());
        }
    }

    out
}

/// Drives the highlight/selection of the flat search-result list from the filter input's keyboard events.
/// Returns `true` when the event was handled (caller should prevent default).
pub fn apply_file_list_key_down<FH, FS>(
    key: &str,
    files: &[String],
    highlighted: Option<&str>,
    mut on_highlight: FH,
    mut on_select: FS,
) -> bool
where
    FH: FnMut(&str),
    FS: FnMut(&str),
{
    if files.is_empty() {
        return false;
    }

    if key == "ArrowDown" || key == "ArrowUp" {
        let current_index = highlighted.and_then(|h| files.iter().position(|f| f == h));
        let delta: isize = if key == "ArrowDown" { 1 } else { -1 };
        let start = match current_index {
            None => {
                if delta > 0 {
                    0
                } else {
                    files.len() as isize - 1
                }
            }
            Some(cur) => cur as isize + delta,
        };
        let index = start.clamp(0, files.len() as isize - 1) as usize;
        on_highlight(&files[index]);
        return true;
    }

    if key != "Enter" {
        return false;
    }
    let target = highlighted.or_else(|| files.first().map(String::as_str));
    let Some(target) = target else {
        return false;
    };
    on_select(target);
    true
}

/// The changed files a scope names, in diff order.
pub fn scope_review_files<F: AsRef<str>, S: AsRef<str>>(files: &[F], scope: &[S]) -> Vec<String> {
    let wanted: Vec<String> = scope.iter().map(|s| normalize_path(s.as_ref())).collect();

    files
        .iter()
        .filter(|file| {
            let path = normalize_path(file.as_ref());
            let suffix = format!("/{path}");
            wanted.iter().any(|item| item == &path || item.ends_with(&suffix))
        })
        .map(|file| file.as_ref().to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_diff_needs_load_detects_missing_hunks_and_keeps_complete_or_empty() {
        assert!(review_diff_needs_load(&RenderDiff {
            file: "src/a.ts".to_string(),
            additions: 1,
            deletions: 0,
            status: "modified".to_string(),
            patch: "diff --git a/src/a.ts b/src/a.ts\n--- a/src/a.ts\n+++ b/src/a.ts".to_string(),
        }));
        assert!(!review_diff_needs_load(&RenderDiff {
            file: "src/a.ts".to_string(),
            additions: 1,
            deletions: 0,
            status: "modified".to_string(),
            patch: "@@ -0,0 +1 @@\n+value".to_string(),
        }));
        assert!(!review_diff_needs_load(&RenderDiff {
            file: "empty.txt".to_string(),
            patch: String::new(),
            additions: 0,
            deletions: 0,
            status: "modified".to_string(),
        }));
    }

    #[test]
    fn review_diff_directory_scopes_nested_and_preserves_roots() {
        assert_eq!(review_diff_directory("/repo", "src/lib/a.ts"), "/repo/src/lib");
        assert_eq!(
            review_diff_directory("C:\\repo", "src/lib/a.ts"),
            "C:\\repo\\src\\lib"
        );
        assert_eq!(review_diff_directory("/repo/", "README.md"), "/repo");
        assert_eq!(review_diff_directory("/", "README.md"), "/");
        assert_eq!(review_diff_directory("C:\\", "README.md"), "C:\\");
        assert_eq!(review_diff_directory("/", "src/a.ts"), "/src");
        assert_eq!(review_diff_directory("C:\\", "src/a.ts"), "C:\\src");
    }

    #[test]
    fn sort_review_paths_orders_depth_first_and_preserves_originals() {
        let paths = [
            "README.md",
            "src/a.ts",
            "src/lib/z.ts",
            "docs/guide.md",
            "src/lib/b.ts",
        ];
        assert_eq!(
            sort_review_paths(&paths),
            vec![
                "docs/guide.md",
                "src/lib/b.ts",
                "src/lib/z.ts",
                "src/a.ts",
                "README.md",
            ]
        );
        assert_eq!(paths[0], "README.md");

        assert_eq!(
            sort_review_paths(&["README.md", "src\\lib\\a.ts", "/docs//guide.md/"]),
            vec!["/docs//guide.md/", "src\\lib\\a.ts", "README.md"]
        );
    }

    #[test]
    fn scope_review_files_matches_boundary_and_preserves_diff_order() {
        let files = ["src/a.ts", "src/b.ts", "lib/a.ts", "README.md"];
        assert_eq!(
            scope_review_files(&files, &["README.md", "src/a.ts"]),
            vec!["src/a.ts", "README.md"]
        );
        assert_eq!(
            scope_review_files(&files, &["/home/me/repo/src/b.ts", "C:\\repo\\lib\\a.ts"]),
            vec!["src/b.ts", "lib/a.ts"]
        );
        assert_eq!(
            scope_review_files(&files, &["/home/me/repo/xsrc/a.ts"]),
            Vec::<String>::new()
        );
        assert_eq!(scope_review_files(&files, &[] as &[&str]), Vec::<String>::new());
        assert_eq!(scope_review_files(&files, &["other.ts"]), Vec::<String>::new());
    }
}
