//! Unified diff patch parser projecting `@opencode/schema/file-diff` into both DS `DiffLine`
//! rows and Pierre-inspired `gpui_kit::component::diff::DiffFile` models with secret redaction.

use redcode_app::util::redact::contains_secret;
use redcode_client::FileDiffInfo;
use reddb_design_system_gpui::app::DiffLine;
use reddb_design_system_gpui::gpui::component::diff::{DiffFile, DiffParseOptions};

/// Converts a unified diff patch into `DiffLine` entries, bounded to `max_lines` so large
/// generated diffs never stall GPU frame rendering.
#[cfg_attr(not(test), allow(dead_code))]
pub fn parse_unified_patch(patch: &str, max_lines: usize) -> (Vec<DiffLine>, bool) {
    let mut lines = Vec::new();
    let mut truncated = false;

    for raw in patch.lines() {
        if raw.starts_with("--- ")
            || raw.starts_with("+++ ")
            || raw.starts_with("diff --git ")
            || raw.starts_with("index ")
        {
            continue;
        }
        if lines.len() >= max_lines {
            truncated = true;
            break;
        }
        if let Some(added) = raw.strip_prefix('+') {
            lines.push(DiffLine::Added(added.to_owned().into()));
        } else if let Some(removed) = raw.strip_prefix('-') {
            lines.push(DiffLine::Removed(removed.to_owned().into()));
        } else if let Some(ctx) = raw.strip_prefix(' ') {
            lines.push(DiffLine::Context(ctx.to_owned().into()));
        } else {
            lines.push(DiffLine::Context(raw.to_owned().into()));
        }
    }

    (lines, truncated)
}

/// Normalizes a single `FileDiffInfo` patch into valid unified diff text accepted by
/// `DiffFile::parse_with`, adding `---`/`+++` headers or a synthetic `@@` hunk when the
/// daemon returns partial or headerless hunks.
fn normalize_single_file_patch(file: &str, status: &str, patch: &str) -> String {
    let clean_path = file.replace('\\', "/");
    let clean_path = clean_path.trim_start_matches("./");
    let display_path = if clean_path.is_empty() {
        "file.txt"
    } else {
        clean_path
    };

    let trimmed = patch.trim_start_matches('\u{feff}');
    let first_non_empty = trimmed.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    if first_non_empty.starts_with("diff --git ") || first_non_empty.starts_with("--- ") {
        return trimmed.to_owned();
    }

    let old_header = if status.eq_ignore_ascii_case("added") {
        "/dev/null".to_owned()
    } else {
        format!("a/{display_path}")
    };
    let new_header = if status.eq_ignore_ascii_case("deleted") {
        "/dev/null".to_owned()
    } else {
        format!("b/{display_path}")
    };

    if trimmed.lines().any(|l| l.starts_with("@@ ")) {
        let mut out = String::with_capacity(trimmed.len() + display_path.len() * 2 + 24);
        out.push_str(&format!("--- {old_header}\n+++ {new_header}\n"));
        out.push_str(trimmed);
        if !out.ends_with('\n') {
            out.push('\n');
        }
        return out;
    }

    synthesize_fallback_patch(&old_header, &new_header, trimmed)
}

/// Builds a strictly valid unified diff hunk out of raw lines when no `@@` header is present
/// or when a malformed patch fails strict parsing.
fn synthesize_fallback_patch(old_header: &str, new_header: &str, raw: &str) -> String {
    let mut old_count = 0usize;
    let mut new_count = 0usize;
    let mut body = String::with_capacity(raw.len() + 64);

    for line in raw.lines() {
        if line.starts_with("diff --git ")
            || line.starts_with("index ")
            || line.starts_with("--- ")
            || line.starts_with("+++ ")
            || line.starts_with("@@ ")
        {
            continue;
        }
        if line.starts_with('+') {
            new_count += 1;
            body.push_str(line);
            body.push('\n');
        } else if line.starts_with('-') {
            old_count += 1;
            body.push_str(line);
            body.push('\n');
        } else if line.starts_with(' ') {
            old_count += 1;
            new_count += 1;
            body.push_str(line);
            body.push('\n');
        } else {
            old_count += 1;
            new_count += 1;
            body.push(' ');
            body.push_str(line);
            body.push('\n');
        }
    }

    if old_count == 0 && new_count == 0 {
        return format!("--- {old_header}\n+++ {new_header}\n");
    }

    let old_start = usize::from(old_count > 0);
    let new_start = usize::from(new_count > 0);
    format!(
        "--- {old_header}\n+++ {new_header}\n@@ -{old_start},{old_count} +{new_start},{new_count} @@\n{body}"
    )
}

/// Converts all `FileDiffInfo` entries into redacted, syntax-ready `DiffFile` values for
/// `gpui_kit::component::diff::DiffState`. Returns `(files, any_secret_redacted)`.
pub fn build_diff_files(diffs: &[FileDiffInfo]) -> (Vec<DiffFile>, bool) {
    let options = DiffParseOptions::new().truncated_hunks(true);
    let mut files = Vec::with_capacity(diffs.len());
    let mut any_secret = false;

    for item in diffs {
        if contains_secret(&item.patch) {
            any_secret = true;
        }
        let safe_patch = crate::engine::redact_sensitive_text(&item.patch);
        let normalized = normalize_single_file_patch(&item.file, &item.status, &safe_patch);
        match DiffFile::parse_with(&normalized, options) {
            Ok(parsed) if !parsed.is_empty() => {
                files.extend(parsed);
            }
            _ => {
                let clean_path = item.file.replace('\\', "/");
                let display_path = clean_path.trim_start_matches("./");
                let display_path = if display_path.is_empty() {
                    "file.txt"
                } else {
                    display_path
                };
                let fallback = synthesize_fallback_patch(
                    &format!("a/{display_path}"),
                    &format!("b/{display_path}"),
                    &safe_patch,
                );
                if let Ok(parsed) = DiffFile::parse_with(&fallback, options) {
                    files.extend(parsed);
                }
            }
        }
    }

    (files, any_secret)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_patch_lines_and_respects_cap() {
        let patch = "\
diff --git a/src/a.rs b/src/a.rs
--- a/src/a.rs
+++ b/src/a.rs
@@ -1,2 +1,3 @@
 fn a() {}
-fn old() {}
+fn new() {}
+fn extra() {}";

        let (lines, truncated) = parse_unified_patch(patch, 10);
        assert!(!truncated);
        assert_eq!(lines.len(), 5);
        assert!(matches!(lines[2], DiffLine::Removed(_)));
        assert!(matches!(lines[3], DiffLine::Added(_)));

        let (capped, was_truncated) = parse_unified_patch(patch, 2);
        assert!(was_truncated);
        assert_eq!(capped.len(), 2);
    }

    #[test]
    fn builds_diff_files_from_git_hunk_and_raw_patches() {
        let diffs = vec![
            FileDiffInfo {
                file: "src/full.rs".into(),
                patch: "\
diff --git a/src/full.rs b/src/full.rs
--- a/src/full.rs
+++ b/src/full.rs
@@ -1,2 +1,2 @@
 fn keep() {}
-fn old() {}
+fn new() {}
"
                .into(),
                additions: 1,
                deletions: 1,
                status: "modified".into(),
            },
            FileDiffInfo {
                file: "src/hunk_only.ts".into(),
                patch: "@@ -10,2 +10,3 @@\n const a = 1;\n-const b = 2;\n+const b = 3;\n+const c = 4;\n"
                    .into(),
                additions: 2,
                deletions: 1,
                status: "modified".into(),
            },
            FileDiffInfo {
                file: "src/raw_lines.py".into(),
                patch: " def ok():\n-    return 1\n+    return 2\n".into(),
                additions: 1,
                deletions: 1,
                status: "modified".into(),
            },
        ];

        let (files, had_secret) = build_diff_files(&diffs);
        assert!(!had_secret);
        assert_eq!(files.len(), 3);
        assert_eq!(files[0].path().as_ref(), "src/full.rs");
        assert_eq!(files[0].additions(), 1);
        assert_eq!(files[0].deletions(), 1);
        assert_eq!(files[1].path().as_ref(), "src/hunk_only.ts");
        assert_eq!(files[1].additions(), 2);
        assert_eq!(files[2].path().as_ref(), "src/raw_lines.py");
        assert_eq!(files[2].additions(), 1);
    }
}
