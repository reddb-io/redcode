//! 1:1 port of `packages/session-ui/src/components/apply-patch-file.ts`.

use crate::session_ui::components::session_diff::{
    CompletePatchContents, DiffStatus, ReviewDiff, ViewDiff, complete_patch_contents, normalize,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cell::OnceCell;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ApplyPatchKind {
    Add,
    Update,
    Delete,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDiffInfo {
    pub file: String,
    pub patch: String,
    pub additions: usize,
    pub deletions: usize,
    pub status: DiffStatus,
}

#[derive(Clone, Debug)]
pub struct ApplyPatchFile {
    pub path: String,
    pub r#type: ApplyPatchKind,
    pub additions: usize,
    pub deletions: usize,
    source: ReviewDiff,
    view: OnceCell<ViewDiff>,
    pub contents: Option<CompletePatchContents>,
}

impl ApplyPatchFile {
    pub fn view(&self) -> &ViewDiff {
        self.view.get_or_init(|| normalize(&self.source))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyPatchFileGroup {
    pub path: String,
    pub r#type: ApplyPatchKind,
    pub additions: usize,
    pub deletions: usize,
    pub views: Vec<ViewDiff>,
}

pub fn changed_file_diff(value: &Value) -> Option<FileDiffInfo> {
    let obj = value.as_object()?;
    let file = obj.get("file")?.as_str()?.to_string();
    let patch = obj.get("patch")?.as_str()?.to_string();
    let additions = obj.get("additions")?.as_u64()? as usize;
    let deletions = obj.get("deletions")?.as_u64()? as usize;
    let status = match obj.get("status")?.as_str()? {
        "added" => DiffStatus::Added,
        "deleted" => DiffStatus::Deleted,
        "modified" => DiffStatus::Modified,
        _ => return None,
    };

    if additions == 0 && deletions == 0 {
        return None;
    }

    Some(FileDiffInfo {
        file,
        patch,
        additions,
        deletions,
        status,
    })
}

pub fn patch_file(value: &Value) -> Option<ApplyPatchFile> {
    let info = changed_file_diff(value)?;
    let kind = match info.status {
        DiffStatus::Added => ApplyPatchKind::Add,
        DiffStatus::Deleted => ApplyPatchKind::Delete,
        DiffStatus::Modified => ApplyPatchKind::Update,
    };
    let contents = complete_patch_contents(&info.patch);
    let source = ReviewDiff {
        file: info.file.clone(),
        patch: Some(info.patch),
        before: None,
        after: None,
        additions: info.additions,
        deletions: info.deletions,
        status: Some(info.status),
    };

    Some(ApplyPatchFile {
        path: info.file,
        r#type: kind,
        additions: info.additions,
        deletions: info.deletions,
        source,
        view: OnceCell::new(),
        contents,
    })
}

pub fn patch_files(value: &Value) -> Vec<ApplyPatchFile> {
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    items.iter().filter_map(patch_file).collect()
}

pub fn patch_file_groups(value: &Value) -> Vec<ApplyPatchFileGroup> {
    let mut order: Vec<String> = Vec::new();
    let mut grouped: HashMap<String, Vec<ApplyPatchFile>> = HashMap::new();

    for file in patch_files(value) {
        if !grouped.contains_key(&file.path) {
            order.push(file.path.clone());
        }
        grouped.entry(file.path.clone()).or_default().push(file);
    }

    order
        .into_iter()
        .map(|path| {
            let files = grouped.remove(&path).unwrap();
            let first = &files[0];
            let last = files.last().unwrap();
            let kind = if last.r#type == ApplyPatchKind::Delete {
                ApplyPatchKind::Delete
            } else if first.r#type == ApplyPatchKind::Add {
                ApplyPatchKind::Add
            } else {
                ApplyPatchKind::Update
            };

            let chained = files.iter().enumerate().all(|(index, file)| {
                let Some(ref current) = file.contents else {
                    return false;
                };
                index == 0
                    || files[index - 1]
                        .contents
                        .as_ref()
                        .is_some_and(|prev| prev.after == current.before)
            });

            if !chained {
                return ApplyPatchFileGroup {
                    path,
                    r#type: kind,
                    additions: files.iter().map(|f| f.additions).sum(),
                    deletions: files.iter().map(|f| f.deletions).sum(),
                    views: files.iter().map(|f| f.view().clone()).collect(),
                };
            }

            let mut view = if files.len() == 1 {
                first.view().clone()
            } else {
                normalize(&ReviewDiff {
                    file: path.clone(),
                    patch: None,
                    before: Some(first.contents.as_ref().unwrap().before.clone()),
                    after: Some(last.contents.as_ref().unwrap().after.clone()),
                    status: Some(match kind {
                        ApplyPatchKind::Add => DiffStatus::Added,
                        ApplyPatchKind::Delete => DiffStatus::Deleted,
                        ApplyPatchKind::Update => DiffStatus::Modified,
                    }),
                    additions: 0,
                    deletions: 0,
                })
            };

            // Parsed hunks already contain net change counts, excluding unchanged context.
            let additions: usize = view
                .file_diff
                .hunks
                .iter()
                .map(|h| h.addition_lines)
                .sum();
            let deletions: usize = view
                .file_diff
                .hunks
                .iter()
                .map(|h| h.deletion_lines)
                .sum();
            view.additions = additions;
            view.deletions = deletions;

            ApplyPatchFileGroup {
                path,
                r#type: kind,
                additions,
                deletions,
                views: vec![view],
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_ui::components::session_diff::{
        DiffSide, create_full_context_patch, text,
    };
    use serde_json::json;

    fn git_patch(old_text: &str, new_text: &str) -> String {
        let raw = create_full_context_patch("a/src/a.ts", "b/src/a.ts", old_text, new_text);
        let mut lines = raw.splitn(3, '\n');
        let _index = lines.next();
        let _eq = lines.next();
        let rest = lines.next().unwrap_or("");
        format!("diff --git a/src/a.ts b/src/a.ts\n{rest}")
    }

    #[test]
    fn parses_current_file_diffs() {
        let file = patch_file(&json!({
            "file": "src/session.ts",
            "patch": "@@ -1 +1 @@\n-old\n+new",
            "additions": 1,
            "deletions": 1,
            "status": "modified",
        }))
        .unwrap();

        assert_eq!(file.path, "src/session.ts");
        assert_eq!(file.r#type, ApplyPatchKind::Update);
        assert_eq!(file.view().additions, 1);
    }

    #[test]
    fn keeps_only_current_file_diff_values() {
        let parsed: Vec<(String, ApplyPatchKind)> = patch_files(&json!([
            { "file": "src/new.ts", "patch": "@@ -0,0 +1 @@\n+new", "additions": 1, "deletions": 0, "status": "added" },
            { "file": "src/old.ts", "patch": "@@ -1 +0,0 @@\n-old", "additions": 0, "deletions": 1, "status": "deleted" },
            { "file": "src/incomplete.ts", "additions": 1, "deletions": 1, "status": "modified" },
        ]))
        .into_iter()
        .map(|f| (f.path, f.r#type))
        .collect();

        assert_eq!(
            parsed,
            vec![
                ("src/new.ts".to_string(), ApplyPatchKind::Add),
                ("src/old.ts".to_string(), ApplyPatchKind::Delete),
            ]
        );
    }

    #[test]
    fn removes_files_without_diff_changes() {
        let paths: Vec<String> = patch_files(&json!([
            { "file": "src/changed.ts", "patch": "@@ -1 +1 @@\n-old\n+new", "additions": 1, "deletions": 1, "status": "modified" },
            { "file": "src/unchanged.ts", "patch": "", "additions": 0, "deletions": 0, "status": "modified" },
        ]))
        .into_iter()
        .map(|f| f.path)
        .collect();

        assert_eq!(paths, vec!["src/changed.ts"]);
    }

    #[test]
    fn composes_sequential_complete_patches_for_the_same_file() {
        let before = "const a = 1\nconst b = 2\n";
        let middle = "const a = 2\nconst b = 2\n";
        let after = "const a = 2\nconst b = 3\n";

        let groups = patch_file_groups(&json!([
            {
                "file": "src/a.ts",
                "patch": git_patch(before, middle),
                "additions": 1,
                "deletions": 1,
                "status": "modified",
            },
            {
                "file": "src/a.ts",
                "patch": git_patch(middle, after),
                "additions": 1,
                "deletions": 1,
                "status": "modified",
            },
        ]));

        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].views.len(), 1);
        assert_eq!(groups[0].additions, 2);
        assert_eq!(groups[0].deletions, 2);
    }

    #[test]
    fn keeps_sequential_partial_patches_under_one_file() {
        let groups = patch_file_groups(&json!([
            { "file": "src/a.ts", "patch": "@@ -1 +1 @@\n-a\n+b", "additions": 1, "deletions": 1, "status": "modified" },
            { "file": "src/a.ts", "patch": "@@ -2 +2 @@\n-c\n+d", "additions": 1, "deletions": 1, "status": "modified" },
        ]));

        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].views.len(), 2);
    }

    #[test]
    fn preserves_complete_chained_contents_with_lf_and_crlf_line_endings() {
        for newline in ["\n", "\r\n"] {
            let before = format!("const count = 1{newline}export {{ count }}");
            let middle = format!("const count = 2{newline}export {{ count }}");
            let after = format!("const count = 3{newline}export {{ count }}");

            let groups = patch_file_groups(&json!([
                {
                    "file": "count.ts",
                    "patch": create_full_context_patch("count.ts", "count.ts", &before, &middle),
                    "status": "modified",
                    "additions": 1,
                    "deletions": 1,
                },
                {
                    "file": "count.ts",
                    "patch": create_full_context_patch("count.ts", "count.ts", &middle, &after),
                    "status": "modified",
                    "additions": 1,
                    "deletions": 1,
                },
            ]));

            assert_eq!(groups.len(), 1);
            assert_eq!(groups[0].r#type, ApplyPatchKind::Update);
            assert_eq!(groups[0].additions, 1);
            assert_eq!(groups[0].deletions, 1);
            assert_eq!(groups[0].views.len(), 1);
            assert_eq!(text(&groups[0].views[0], DiffSide::Deletions), before);
            assert_eq!(text(&groups[0].views[0], DiffSide::Additions), after);
        }
    }

    #[test]
    fn uses_net_counts_for_complete_patches_instead_of_producer_counts() {
        let groups = patch_file_groups(&json!([
            {
                "file": "count.ts",
                "patch": create_full_context_patch("count.ts", "count.ts", "one\n", "two\n"),
                "status": "modified",
                "additions": 4,
                "deletions": 5,
            },
        ]));

        assert_eq!(groups[0].additions, 1);
        assert_eq!(groups[0].deletions, 1);
        assert_eq!(groups[0].views[0].additions, 1);
        assert_eq!(groups[0].views[0].deletions, 1);
    }

    #[test]
    fn keeps_disconnected_complete_patches_separate_and_preserves_file_order() {
        let groups = patch_file_groups(&json!([
            {
                "file": "b.ts",
                "patch": create_full_context_patch("b.ts", "b.ts", "one\n", "two\n"),
                "status": "modified",
                "additions": 1,
                "deletions": 1,
            },
            {
                "file": "a.ts",
                "patch": create_full_context_patch("a.ts", "a.ts", "first\n", "second\n"),
                "status": "modified",
                "additions": 1,
                "deletions": 1,
            },
            {
                "file": "b.ts",
                "patch": create_full_context_patch("b.ts", "b.ts", "three\n", "four\n"),
                "status": "modified",
                "additions": 1,
                "deletions": 1,
            },
        ]));

        let paths: Vec<&str> = groups.iter().map(|g| g.path.as_str()).collect();
        assert_eq!(paths, vec!["b.ts", "a.ts"]);
        assert_eq!(groups[0].additions, 2);
        assert_eq!(groups[0].deletions, 2);
        let b_additions: Vec<String> = groups[0]
            .views
            .iter()
            .map(|v| text(v, DiffSide::Additions))
            .collect();
        assert_eq!(b_additions, vec!["two\n", "four\n"]);
    }

    #[test]
    fn preserves_chain_status_and_cancellation() {
        let cases = [
            ("", "created\n", "", "added", "deleted", ApplyPatchKind::Delete, 0, 0),
            (
                "original\n",
                "changed\n",
                "original\n",
                "modified",
                "modified",
                ApplyPatchKind::Update,
                0,
                0,
            ),
            (
                "",
                "created\n",
                "changed\n",
                "added",
                "modified",
                ApplyPatchKind::Add,
                1,
                0,
            ),
        ];

        for (before, middle, after, first, last, expected_type, additions, deletions) in cases {
            let groups = patch_file_groups(&json!([
                {
                    "file": "chain.ts",
                    "patch": create_full_context_patch("chain.ts", "chain.ts", before, middle),
                    "status": first,
                    "additions": 1,
                    "deletions": 1,
                },
                {
                    "file": "chain.ts",
                    "patch": create_full_context_patch("chain.ts", "chain.ts", middle, after),
                    "status": last,
                    "additions": 1,
                    "deletions": 1,
                },
            ]));

            assert_eq!(groups[0].r#type, expected_type);
            assert_eq!(groups[0].additions, additions);
            assert_eq!(groups[0].deletions, deletions);
            assert_eq!(groups[0].views.len(), 1);
            assert_eq!(text(&groups[0].views[0], DiffSide::Deletions), before);
            assert_eq!(text(&groups[0].views[0], DiffSide::Additions), after);
        }
    }
}
