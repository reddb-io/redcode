//! Unified diff patch parser projecting `@opencode/schema/file-diff` into DS `DiffLine` rows.

use reddb_design_system_gpui::app::DiffLine;

/// Converts a unified diff patch into `DiffLine` entries, bounded to `max_lines` so large
/// generated diffs never stall GPU frame rendering.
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
}
