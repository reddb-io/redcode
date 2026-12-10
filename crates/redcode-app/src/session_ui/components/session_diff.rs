//! 1:1 port of `packages/session-ui/src/components/session-diff.ts`.

use crate::session_ui::file_presentation::{PresentationFileDiff, PresentationFileDiffStatus};
use crate::util::encode::checksum;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

pub type DiffStatus = PresentationFileDiffStatus;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffSource {
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewDiff {
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    pub additions: usize,
    pub deletions: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<DiffStatus>,
}

impl From<ReviewDiff> for DiffSource {
    fn from(diff: ReviewDiff) -> Self {
        Self {
            file: diff.file,
            patch: diff.patch,
            before: diff.before,
            after: diff.after,
        }
    }
}

impl ReviewDiff {
    pub fn from_presentation(file: String, diff: PresentationFileDiff) -> Self {
        Self {
            file,
            patch: diff.patch,
            before: diff.before,
            after: diff.after,
            additions: diff.additions,
            deletions: diff.deletions,
            status: diff.status,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum HunkContent {
    Context {
        lines: Vec<String>,
        #[serde(rename = "additionLineIndex")]
        addition_line_index: usize,
        #[serde(rename = "deletionLineIndex")]
        deletion_line_index: usize,
    },
    Change {
        deletions: Vec<String>,
        additions: Vec<String>,
        #[serde(rename = "additionLineIndex")]
        addition_line_index: usize,
        #[serde(rename = "deletionLineIndex")]
        deletion_line_index: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffHunk {
    pub collapsed_before: usize,
    pub addition_start: usize,
    pub addition_count: usize,
    pub addition_lines: usize,
    pub deletion_start: usize,
    pub deletion_count: usize,
    pub deletion_lines: usize,
    pub hunk_content: Vec<HunkContent>,
    pub no_eof_cr_deletions: bool,
    pub no_eof_cr_additions: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDiffMetadata {
    pub name: String,
    pub is_partial: bool,
    pub deletion_lines: Vec<String>,
    pub addition_lines: Vec<String>,
    pub hunks: Vec<DiffHunk>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_key: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewDiff {
    pub file: String,
    pub additions: usize,
    pub deletions: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<DiffStatus>,
    pub file_diff: FileDiffMetadata,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffSide {
    Deletions,
    Additions,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletePatchContents {
    pub before: String,
    pub after: String,
}

const DIFF_CACHE_LIMIT: usize = 16;
const HUNK_CONTEXT: usize = 4;

fn patch_cache() -> &'static Mutex<VecDeque<(String, FileDiffMetadata)>> {
    static CACHE: OnceLock<Mutex<VecDeque<(String, FileDiffMetadata)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(VecDeque::with_capacity(DIFF_CACHE_LIMIT + 1)))
}

pub fn resolve_file_diff(diff: &DiffSource) -> FileDiffMetadata {
    if let Some(ref patch) = diff.patch {
        return file_diff_from_patch(&diff.file, patch);
    }
    file_diff_from_content(
        &diff.file,
        diff.before.as_deref().unwrap_or(""),
        diff.after.as_deref().unwrap_or(""),
    )
}

pub fn normalize(diff: &ReviewDiff) -> ViewDiff {
    let source = DiffSource {
        file: diff.file.clone(),
        patch: diff.patch.clone(),
        before: diff.before.clone(),
        after: diff.after.clone(),
    };
    ViewDiff {
        file: diff.file.clone(),
        additions: diff.additions,
        deletions: diff.deletions,
        status: diff.status,
        file_diff: resolve_file_diff(&source),
    }
}

pub fn text(diff: &ViewDiff, side: DiffSide) -> String {
    match side {
        DiffSide::Deletions => diff.file_diff.deletion_lines.concat(),
        DiffSide::Additions => diff.file_diff.addition_lines.concat(),
    }
}

pub fn complete_patch_contents(patch: &str) -> Option<CompletePatchContents> {
    let complete = complete_patch(patch)?;
    Some(CompletePatchContents {
        before: complete.before,
        after: complete.after,
    })
}

fn file_diff_from_patch(file: &str, patch: &str) -> FileDiffMetadata {
    let key = format!("{file}\0{patch}");
    {
        let mut cache = patch_cache().lock().unwrap();
        if let Some(pos) = cache.iter().position(|(k, _)| k == &key) {
            let (k, hit) = cache.remove(pos).unwrap();
            let cloned = hit.clone();
            cache.push_back((k, hit));
            return cloned;
        }
    }

    let complete = complete_patch(patch);
    let mut value = if let Some(complete) = complete {
        file_diff_from_complete_patch(file, &complete)
    } else if let Some(input) = patch_input(file, patch) {
        parse_patch_file_metadata(&input, file).unwrap_or_else(|| empty_file_diff(file))
    } else {
        empty_file_diff(file)
    };

    // The patch text fixes both the content and the producer's alignment, so equal keys always mean equal hunks.
    value.cache_key = Some(highlight_key(&key));

    {
        let mut cache = patch_cache().lock().unwrap();
        cache.push_back((key, value.clone()));
        while cache.len() > DIFF_CACHE_LIMIT {
            cache.pop_front();
        }
    }

    value
}

struct CompletePatch {
    before: String,
    after: String,
    lines: Vec<String>,
}

struct ParsedHunk {
    old_start: usize,
    old_lines: usize,
    new_start: usize,
    new_lines: usize,
    lines: Vec<String>,
}

struct ParsedPatch {
    index: Option<String>,
    old_file_name: Option<String>,
    new_file_name: Option<String>,
    hunks: Vec<ParsedHunk>,
}

fn parse_hunk_range(spec: &str, prefix: char) -> Option<(usize, usize)> {
    let rest = spec.strip_prefix(prefix)?;
    if let Some((start_s, count_s)) = rest.split_once(',') {
        let start = start_s.parse::<usize>().ok()?;
        let count = count_s.parse::<usize>().ok()?;
        Some((start, count))
    } else {
        let start = rest.parse::<usize>().ok()?;
        Some((start, 1))
    }
}

fn parse_hunk_header(line: &str) -> Option<(usize, usize, usize, usize)> {
    let trimmed = line.strip_suffix('\r').unwrap_or(line);
    let rest = trimmed.strip_prefix("@@ ")?;
    let end_idx = rest.find(" @@")?;
    let header_body = &rest[..end_idx];
    let mut parts = header_body.split(' ');
    let old_part = parts.next()?;
    let new_part = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let (old_start, old_lines) = parse_hunk_range(old_part, '-')?;
    let (new_start, new_lines) = parse_hunk_range(new_part, '+')?;
    Some((old_start, old_lines, new_start, new_lines))
}

/// Linear-time unified patch parser matching jsdiff's `parsePatch` semantics without regex backtracking.
fn parse_unified_patch(patch: &str) -> Result<Option<ParsedPatch>, ()> {
    if patch.is_empty() {
        return Ok(None);
    }

    let raw_lines: Vec<&str> = patch.split('\n').collect();
    let mut idx = 0usize;
    let mut index: Option<String> = None;
    let mut old_file_name: Option<String> = None;
    let mut new_file_name: Option<String> = None;
    let mut hunks: Vec<ParsedHunk> = Vec::new();

    // Parse header lines before first hunk.
    while idx < raw_lines.len() {
        let line = raw_lines[idx];
        if line.starts_with("@@ ") {
            break;
        }
        if let Some(rest) = line.strip_prefix("Index: ") {
            index = Some(rest.trim_end_matches('\r').to_string());
        } else if let Some(rest) = line.strip_prefix("diff --git ") {
            // `diff --git a/... b/...` counts as an index/header marker.
            if index.is_none() {
                index = Some(rest.trim_end_matches('\r').to_string());
            }
        } else if let Some(rest) = line.strip_prefix("diff ") {
            if index.is_none() {
                index = Some(rest.trim_end_matches('\r').to_string());
            }
        } else if let Some(rest) = line.strip_prefix("--- ") {
            let name = rest
                .split('\t')
                .next()
                .unwrap_or("")
                .trim_end_matches('\r')
                .to_string();
            old_file_name = Some(name);
        } else if let Some(rest) = line.strip_prefix("+++ ") {
            let name = rest
                .split('\t')
                .next()
                .unwrap_or("")
                .trim_end_matches('\r')
                .to_string();
            new_file_name = Some(name);
        }
        idx += 1;
    }

    while idx < raw_lines.len() {
        let line = raw_lines[idx];
        if line.is_empty() && idx + 1 == raw_lines.len() {
            break;
        }
        let Some((old_start, old_lines, new_start, new_lines)) = parse_hunk_header(line) else {
            return Err(());
        };
        idx += 1;

        let mut hunk_lines = Vec::new();
        let mut actual_old = 0usize;
        let mut actual_new = 0usize;

        while idx < raw_lines.len() {
            let body_line = raw_lines[idx];
            if body_line.starts_with("@@ ") {
                break;
            }
            // Trailing empty string after final '\n' ends the hunk if counts are satisfied.
            if body_line.is_empty() && idx + 1 == raw_lines.len() {
                idx += 1;
                break;
            }
            if body_line.starts_with('\\') {
                hunk_lines.push(body_line.to_string());
                idx += 1;
                continue;
            }
            if body_line.starts_with(' ') {
                actual_old += 1;
                actual_new += 1;
                hunk_lines.push(body_line.to_string());
                idx += 1;
                continue;
            }
            if body_line.starts_with('-') {
                actual_old += 1;
                hunk_lines.push(body_line.to_string());
                idx += 1;
                continue;
            }
            if body_line.starts_with('+') {
                actual_new += 1;
                hunk_lines.push(body_line.to_string());
                idx += 1;
                continue;
            }
            if body_line.is_empty() {
                // jsdiff treats an empty line inside a hunk as a blank context line when lines remain.
                if actual_old < old_lines && actual_new < new_lines {
                    actual_old += 1;
                    actual_new += 1;
                    hunk_lines.push(" ".to_string());
                    idx += 1;
                    continue;
                }
                idx += 1;
                break;
            }
            return Err(());
        }

        if actual_old != old_lines || actual_new != new_lines {
            return Err(());
        }

        hunks.push(ParsedHunk {
            old_start,
            old_lines,
            new_start,
            new_lines,
            lines: hunk_lines,
        });
    }

    if index.is_none() && old_file_name.is_none() && new_file_name.is_none() && hunks.is_empty() {
        return Ok(None);
    }

    Ok(Some(ParsedPatch {
        index,
        old_file_name,
        new_file_name,
        hunks,
    }))
}

/// Checks `/^--- [^\n]*\t\r?\n\+\+\+ [^\n]*\t(?:\r?\n|$)/m` in strictly linear time O(n).
fn has_tab_delimited_unified_headers(patch: &str) -> bool {
    let mut lines = patch.split('\n').peekable();
    while let Some(line) = lines.next() {
        let clean = line.strip_suffix('\r').unwrap_or(line);
        if clean.starts_with("--- ")
            && clean.ends_with('\t')
            && let Some(next_line) = lines.peek()
        {
            let next_clean = next_line.strip_suffix('\r').unwrap_or(next_line);
            if next_clean.starts_with("+++ ") && next_clean.ends_with('\t') {
                return true;
            }
        }
    }
    false
}

fn complete_patch(patch: &str) -> Option<CompletePatch> {
    let parsed = parse_unified_patch(patch).ok()??;

    if parsed.index.is_none() && parsed.old_file_name.is_none() && parsed.new_file_name.is_none() {
        return None;
    }

    // Snapshot and VCS producers request full context. Tool patches use jsdiff's shorter default context.
    if !patch.starts_with("diff --git ") && !has_tab_delimited_unified_headers(patch) {
        return None;
    }

    // Full patches collapse into one leading hunk. Separated hunks omit ranges and must stay partial.
    if parsed.hunks.len() != 1 {
        return None;
    }

    let hunk = &parsed.hunks[0];
    if hunk.old_start > 1 || hunk.new_start > 1 {
        return None;
    }

    let mut before: Vec<(&str, bool)> = Vec::new();
    let mut after: Vec<(&str, bool)> = Vec::new();
    let mut previous: Option<char> = None;

    for line in &hunk.lines {
        if line.starts_with('\\') {
            if matches!(previous, Some('-') | Some(' '))
                && let Some(last) = before.last_mut()
            {
                last.1 = false;
            }
            if matches!(previous, Some('+') | Some(' '))
                && let Some(last) = after.last_mut()
            {
                last.1 = false;
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix('-') {
            before.push((rest, true));
            previous = Some('-');
            continue;
        }
        if let Some(rest) = line.strip_prefix('+') {
            after.push((rest, true));
            previous = Some('+');
            continue;
        }
        let rest = line.strip_prefix(' ')?;
        before.push((rest, true));
        after.push((rest, true));
        previous = Some(' ');
    }

    let render = |lines: &[(&str, bool)]| -> String {
        let mut out = String::new();
        for &(text, newline) in lines {
            out.push_str(text);
            if newline {
                out.push('\n');
            }
        }
        out
    };

    Some(CompletePatch {
        before: render(&before),
        after: render(&after),
        lines: hunk.lines.clone(),
    })
}

fn file_diff_from_complete_patch(file: &str, patch: &CompletePatch) -> FileDiffMetadata {
    let split = split_hunk(&patch.lines);
    let synthetic = format!("--- a\n+++ a\n{split}");
    let mut value =
        process_file(&synthetic, file, Some(&patch.before), Some(&patch.after))
            .unwrap_or_else(|| empty_file_diff(file));
    value.name = file.to_string();
    value
}

struct SplitRow<'a> {
    line: &'a str,
    marker: Option<&'a str>,
}

fn split_hunk(lines: &[String]) -> String {
    let mut rows: Vec<SplitRow<'_>> = Vec::with_capacity(lines.len());
    for line in lines {
        if line.starts_with('\\') {
            if let Some(previous) = rows.last_mut() {
                previous.marker = Some(line.as_str());
            }
            continue;
        }
        rows.push(SplitRow {
            line: line.as_str(),
            marker: None,
        });
    }

    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        if row.line.starts_with(' ') {
            continue;
        }
        let start = index.saturating_sub(HUNK_CONTEXT);
        let end = (index + HUNK_CONTEXT).min(rows.len() - 1);
        if let Some(previous) = ranges.last_mut()
            && start <= previous.1 + 1
        {
            previous.1 = end;
            continue;
        }
        ranges.push((start, end));
    }

    let mut positions: Vec<(usize, usize)> = Vec::with_capacity(rows.len() + 1);
    positions.push((0, 0));
    for row in &rows {
        let &(old, new) = positions.last().unwrap();
        positions.push((
            old + usize::from(!row.line.starts_with('+')),
            new + usize::from(!row.line.starts_with('-')),
        ));
    }

    let mut out = Vec::with_capacity(ranges.len());
    for (range_start, range_end) in ranges {
        let (start_old, start_new) = positions[range_start];
        let (end_old, end_new) = positions[range_end + 1];
        let old_count = end_old - start_old;
        let new_count = end_new - start_new;

        let mut body = Vec::new();
        for row in &rows[range_start..=range_end] {
            if let Some(marker) = row.marker {
                body.push(format!("{}\n{marker}", row.line));
            } else {
                body.push(row.line.to_string());
            }
        }

        let old_hdr = if old_count == 0 {
            start_old
        } else {
            start_old + 1
        };
        let new_hdr = if new_count == 0 {
            start_new
        } else {
            start_new + 1
        };
        out.push(format!(
            "@@ -{old_hdr},{old_count} +{new_hdr},{new_count} @@\n{}",
            body.join("\n")
        ));
    }
    out.join("\n")
}

fn patch_input(file: &str, patch: &str) -> Option<String> {
    let parsed = parse_unified_patch(patch).ok()??;
    if parsed.index.is_some() || parsed.old_file_name.is_some() || parsed.new_file_name.is_some() {
        return Some(patch.to_string());
    }
    if parsed.hunks.is_empty() {
        return None;
    }
    Some(format!(
        "Index: {file}\n===================================================================\n--- {file}\t\n+++ {file}\t\n{patch}"
    ))
}

fn split_lines_keeping_newlines(text: &str) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut lines = Vec::new();
    let mut start = 0usize;
    for (idx, ch) in text.char_indices() {
        if ch == '\n' {
            lines.push(text[start..=idx].to_string());
            start = idx + 1;
        }
    }
    if start < text.len() {
        lines.push(text[start..].to_string());
    }
    lines
}

fn build_hunks_and_lines(
    parsed_hunks: &[ParsedHunk],
    full_contents: Option<(&str, &str)>,
) -> (Vec<String>, Vec<String>, Vec<DiffHunk>) {
    let mut deletion_lines: Vec<String> = Vec::new();
    let mut addition_lines: Vec<String> = Vec::new();
    let mut hunks = Vec::with_capacity(parsed_hunks.len());

    let mut prev_old_end = 1usize;

    for (hunk_idx, raw_hunk) in parsed_hunks.iter().enumerate() {
        let collapsed_before = if hunk_idx == 0 {
            raw_hunk.old_start.saturating_sub(1)
        } else {
            raw_hunk.old_start.saturating_sub(prev_old_end)
        };

        let mut hunk_deletion_count = 0usize;
        let mut hunk_addition_count = 0usize;
        let mut no_eof_cr_deletions = false;
        let mut no_eof_cr_additions = false;

        // First reconstruct lines with exact newline markers for this hunk.
        enum HunkOp {
            Context(String),
            Delete(String),
            Add(String),
        }

        let mut ops: Vec<HunkOp> = Vec::with_capacity(raw_hunk.lines.len());
        let mut previous: Option<char> = None;

        for line in &raw_hunk.lines {
            if line.starts_with('\\') {
                if matches!(previous, Some('-') | Some(' ')) {
                    no_eof_cr_deletions = true;
                }
                if matches!(previous, Some('+') | Some(' ')) {
                    no_eof_cr_additions = true;
                }
                if let Some(last) = ops.last_mut() {
                    match last {
                        HunkOp::Context(s) | HunkOp::Delete(s) | HunkOp::Add(s) => {
                            if s.ends_with('\n') {
                                s.pop();
                            }
                        }
                    }
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix(' ') {
                ops.push(HunkOp::Context(format!("{rest}\n")));
                previous = Some(' ');
            } else if let Some(rest) = line.strip_prefix('-') {
                ops.push(HunkOp::Delete(format!("{rest}\n")));
                previous = Some('-');
                hunk_deletion_count += 1;
            } else if let Some(rest) = line.strip_prefix('+') {
                ops.push(HunkOp::Add(format!("{rest}\n")));
                previous = Some('+');
                hunk_addition_count += 1;
            }
        }

        // Group consecutive Context ops and consecutive Delete/Add ops (matching @pierre/diffs).
        let mut hunk_content: Vec<HunkContent> = Vec::new();
        let mut del_cursor = if full_contents.is_some() {
            raw_hunk.old_start.saturating_sub(1)
        } else {
            deletion_lines.len()
        };
        let mut add_cursor = if full_contents.is_some() {
            raw_hunk.new_start.saturating_sub(1)
        } else {
            addition_lines.len()
        };

        let mut i = 0usize;
        while i < ops.len() {
            match &ops[i] {
                HunkOp::Context(_) => {
                    let start_del = del_cursor;
                    let start_add = add_cursor;
                    let mut ctx_lines = Vec::new();
                    while i < ops.len() {
                        if let HunkOp::Context(ref s) = ops[i] {
                            ctx_lines.push(s.clone());
                            if full_contents.is_none() {
                                deletion_lines.push(s.clone());
                                addition_lines.push(s.clone());
                            }
                            del_cursor += 1;
                            add_cursor += 1;
                            i += 1;
                        } else {
                            break;
                        }
                    }
                    hunk_content.push(HunkContent::Context {
                        lines: ctx_lines,
                        addition_line_index: start_add,
                        deletion_line_index: start_del,
                    });
                }
                HunkOp::Delete(_) | HunkOp::Add(_) => {
                    let start_del = del_cursor;
                    let start_add = add_cursor;
                    let mut dels = Vec::new();
                    let mut adds = Vec::new();
                    while i < ops.len() {
                        match &ops[i] {
                            HunkOp::Delete(s) => {
                                dels.push(s.clone());
                                if full_contents.is_none() {
                                    deletion_lines.push(s.clone());
                                }
                                del_cursor += 1;
                                i += 1;
                            }
                            HunkOp::Add(s) => {
                                adds.push(s.clone());
                                if full_contents.is_none() {
                                    addition_lines.push(s.clone());
                                }
                                add_cursor += 1;
                                i += 1;
                            }
                            HunkOp::Context(_) => break,
                        }
                    }
                    hunk_content.push(HunkContent::Change {
                        deletions: dels,
                        additions: adds,
                        addition_line_index: start_add,
                        deletion_line_index: start_del,
                    });
                }
            }
        }

        hunks.push(DiffHunk {
            collapsed_before,
            addition_start: raw_hunk.new_start,
            addition_count: raw_hunk.new_lines,
            addition_lines: hunk_addition_count,
            deletion_start: raw_hunk.old_start,
            deletion_count: raw_hunk.old_lines,
            deletion_lines: hunk_deletion_count,
            hunk_content,
            no_eof_cr_deletions,
            no_eof_cr_additions,
        });

        prev_old_end = if raw_hunk.old_lines == 0 {
            raw_hunk.old_start + 1
        } else {
            raw_hunk.old_start + raw_hunk.old_lines
        };
    }

    if let Some((before, after)) = full_contents {
        deletion_lines = split_lines_keeping_newlines(before);
        addition_lines = split_lines_keeping_newlines(after);
    }

    (deletion_lines, addition_lines, hunks)
}

fn process_file(
    patch_str: &str,
    file: &str,
    old_contents: Option<&str>,
    new_contents: Option<&str>,
) -> Option<FileDiffMetadata> {
    let parsed = parse_unified_patch(patch_str).ok()??;
    let full = match (old_contents, new_contents) {
        (Some(before), Some(after)) => Some((before, after)),
        _ => None,
    };
    let (deletion_lines, addition_lines, hunks) = build_hunks_and_lines(&parsed.hunks, full);
    Some(FileDiffMetadata {
        name: file.to_string(),
        is_partial: full.is_none(),
        deletion_lines,
        addition_lines,
        hunks,
        cache_key: None,
    })
}

fn parse_patch_file_metadata(patch_str: &str, fallback_file: &str) -> Option<FileDiffMetadata> {
    let parsed = parse_unified_patch(patch_str).ok()??;
    let raw_name = parsed
        .new_file_name
        .as_deref()
        .or(parsed.old_file_name.as_deref())
        .map(|n| n.strip_prefix("b/").or_else(|| n.strip_prefix("a/")).unwrap_or(n))
        .filter(|n| !n.is_empty() && *n != "/dev/null")
        .unwrap_or(fallback_file);

    let (deletion_lines, addition_lines, hunks) = build_hunks_and_lines(&parsed.hunks, None);
    Some(FileDiffMetadata {
        name: raw_name.to_string(),
        is_partial: true,
        deletion_lines,
        addition_lines,
        hunks,
        cache_key: None,
    })
}

/// Computes a unified diff from full before/after file contents using Myers O(ND) diff
/// with 4 context lines, matching `@pierre/diffs`'s `parseDiffFromFile`.
pub fn parse_diff_from_file(file: &str, before: &str, after: &str) -> FileDiffMetadata {
    let old_lines = split_lines_keeping_newlines(before);
    let new_lines = split_lines_keeping_newlines(after);

    if old_lines == new_lines {
        return FileDiffMetadata {
            name: file.to_string(),
            is_partial: false,
            deletion_lines: old_lines,
            addition_lines: new_lines,
            hunks: Vec::new(),
            cache_key: None,
        };
    }

    let raw_diff_lines = myers_diff_lines(&old_lines, &new_lines);
    let split = split_hunk(&raw_diff_lines);
    let synthetic = format!("--- a\n+++ a\n{split}");
    process_file(&synthetic, file, Some(before), Some(after))
        .unwrap_or_else(|| empty_file_diff(file))
}

#[derive(Clone, Copy)]
enum EditOp {
    Equal(usize, usize),
    Delete(usize),
    Insert(usize),
}

fn myers_diff_lines(old: &[String], new: &[String]) -> Vec<String> {
    let n = old.len();
    let m = new.len();

    // Trim common prefix and suffix for O(1) fast path on localized edits.
    let mut prefix = 0usize;
    while prefix < n && prefix < m && old[prefix] == new[prefix] {
        prefix += 1;
    }
    let mut suffix = 0usize;
    while suffix < (n - prefix)
        && suffix < (m - prefix)
        && old[n - 1 - suffix] == new[m - 1 - suffix]
    {
        suffix += 1;
    }

    let mid_old = &old[prefix..n - suffix];
    let mid_new = &new[prefix..m - suffix];
    let mut ops = Vec::with_capacity(n + m);

    for i in 0..prefix {
        ops.push(EditOp::Equal(i, i));
    }

    let mid_ops = myers_core(mid_old, mid_new);
    for op in mid_ops {
        match op {
            EditOp::Equal(a, b) => ops.push(EditOp::Equal(prefix + a, prefix + b)),
            EditOp::Delete(a) => ops.push(EditOp::Delete(prefix + a)),
            EditOp::Insert(b) => ops.push(EditOp::Insert(prefix + b)),
        }
    }

    for s in 0..suffix {
        ops.push(EditOp::Equal(n - suffix + s, m - suffix + s));
    }

    let mut rows = Vec::with_capacity(ops.len() + 2);
    for op in ops {
        match op {
            EditOp::Equal(a, _) => push_unified_line(&mut rows, ' ', &old[a]),
            EditOp::Delete(a) => push_unified_line(&mut rows, '-', &old[a]),
            EditOp::Insert(b) => push_unified_line(&mut rows, '+', &new[b]),
        }
    }
    rows
}

fn push_unified_line(rows: &mut Vec<String>, sigil: char, line: &str) {
    if let Some(stripped) = line.strip_suffix('\n') {
        rows.push(format!("{sigil}{stripped}"));
    } else {
        rows.push(format!("{sigil}{line}"));
        rows.push("\\ No newline at end of file".to_string());
    }
}

fn myers_core(a: &[String], b: &[String]) -> Vec<EditOp> {
    let n = a.len();
    let m = b.len();
    if n == 0 {
        return (0..m).map(EditOp::Insert).collect();
    }
    if m == 0 {
        return (0..n).map(EditOp::Delete).collect();
    }

    let max = n + m;
    let offset = max as isize;
    let mut v = vec![0usize; 2 * max + 1];
    let mut trace: Vec<Vec<usize>> = Vec::new();

    'outer: for d in 0..=max {
        trace.push(v.clone());
        let d_i = d as isize;
        let mut k = -d_i;
        while k <= d_i {
            let idx = (k + offset) as usize;
            let mut x = if k == -d_i || (k != d_i && v[idx - 1] < v[idx + 1]) {
                v[idx + 1]
            } else {
                v[idx - 1] + 1
            };
            let mut y = (x as isize - k) as usize;
            while x < n && y < m && a[x] == b[y] {
                x += 1;
                y += 1;
            }
            v[idx] = x;
            if x >= n && y >= m {
                break 'outer;
            }
            k += 2;
        }
    }

    let mut ops = Vec::new();
    let mut x = n;
    let mut y = m;

    for (d, prev_v) in trace.iter().enumerate().rev() {
        let d_i = d as isize;
        let k = x as isize - y as isize;
        let idx = (k + offset) as usize;

        let prev_k = if d == 0 {
            0
        } else if k == -d_i || (k != d_i && prev_v[idx - 1] < prev_v[idx + 1]) {
            k + 1
        } else {
            k - 1
        };

        let prev_x = if d == 0 {
            0
        } else {
            prev_v[(prev_k + offset) as usize]
        };
        let prev_y = (prev_x as isize - prev_k) as usize;

        while x > prev_x && y > prev_y {
            x -= 1;
            y -= 1;
            ops.push(EditOp::Equal(x, y));
        }

        if d > 0 {
            if x == prev_x {
                y -= 1;
                ops.push(EditOp::Insert(y));
            } else {
                x -= 1;
                ops.push(EditOp::Delete(x));
            }
        }
    }

    ops.reverse();
    ops
}

fn file_diff_from_content(file: &str, before: &str, after: &str) -> FileDiffMetadata {
    if before.is_empty() && after.is_empty() {
        return empty_file_diff(file);
    }
    let mut value = parse_diff_from_file(file, before, after);
    value.cache_key = Some(highlight_key(&format!("{file}\0{before}\0{after}")));
    value
}

fn highlight_key(value: &str) -> String {
    let len = value.encode_utf16().count();
    let digest = checksum(value).unwrap_or_else(|| "0".to_string());
    format!("{len}:{digest}")
}

fn empty_file_diff(file: &str) -> FileDiffMetadata {
    parse_diff_from_file(file, "", "")
}

/// Test/helper utility matching `diff`'s `createTwoFilesPatch(..., { context: Infinity })`
/// for generating full-context unified patches in Rust tests.
pub fn create_full_context_patch(
    old_file: &str,
    new_file: &str,
    before: &str,
    after: &str,
) -> String {
    let old_lines = split_lines_keeping_newlines(before);
    let new_lines = split_lines_keeping_newlines(after);
    let rows = myers_diff_lines(&old_lines, &new_lines);
    let old_count = old_lines.len();
    let new_count = new_lines.len();
    let old_start = usize::from(old_count > 0);
    let new_start = usize::from(new_count > 0);

    let mut out = format!(
        "Index: {old_file}\n===================================================================\n--- {old_file}\t\n+++ {new_file}\t\n"
    );
    if !rows.is_empty() {
        out.push_str(&format!(
            "@@ -{old_start},{old_count} +{new_start},{new_count} @@\n{}\n",
            rows.join("\n")
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    const HEADER: &str =
        "diff --git a/a.ts b/a.ts\nindex 1a2b3c4..5d6e7f8 100644\n--- a/a.ts\n+++ b/a.ts\n";

    #[test]
    fn parses_adversarial_patch_headers_containing_special_separators() {
        let padding = " ".repeat(10_000);
        for separator in ["\r", "\u{2028}", "\u{2029}"] {
            let name = format!("a{separator}b.ts");
            let headers = [
                format!("--- {name}\t\n+++ b.ts\t\n"),
                format!("--- a.ts\t\n+++ {name}\t\n"),
                format!("--- {padding}{name}\t\n+++ b.ts\t\n"),
                format!("--- a.ts\t\n+++ {padding}{name}\t\n"),
                format!("Index: {padding}{name}\n--- a.ts\t\n+++ b.ts\t\n"),
                format!("diff -r abc -r def {padding}{name}\n--- a.ts\t\n+++ b.ts\t\n"),
            ];

            let started = Instant::now();
            for hdr in &headers {
                let patch = format!("{hdr}@@ -1 +1 @@\n-old\n+new\n");
                assert_eq!(
                    complete_patch_contents(&patch),
                    Some(CompletePatchContents {
                        before: "old\n".to_string(),
                        after: "new\n".to_string(),
                    })
                );
            }
            assert!(
                started.elapsed().as_secs() < 2,
                "header parsing must remain strictly linear time"
            );
        }
    }

    #[test]
    fn renders_whole_file_unified_patches_as_complete_diffs() {
        let diff = ReviewDiff {
            file: "a.ts".to_string(),
            patch: Some(
                "Index: a.ts\n===================================================================\n--- a.ts\t\n+++ a.ts\t\n@@ -1,2 +1,2 @@\n one\n-two\n+three\n".to_string(),
            ),
            before: None,
            after: None,
            additions: 1,
            deletions: 1,
            status: Some(DiffStatus::Modified),
        };

        let view = normalize(&diff);
        assert_eq!(view.file_diff.name, "a.ts");
        assert!(!view.file_diff.is_partial);
        assert_eq!(text(&view, DiffSide::Deletions), "one\ntwo\n");
        assert_eq!(text(&view, DiffSide::Additions), "one\nthree\n");
    }

    #[test]
    fn keeps_missing_final_newlines_from_unified_patches() {
        let diff = ReviewDiff {
            file: "a.ts".to_string(),
            patch: Some(
                "Index: a.ts\n===================================================================\n--- a.ts\t\n+++ a.ts\t\n@@ -1,2 +1,2 @@\n one\n-two\n\\ No newline at end of file\n+three\n\\ No newline at end of file\n".to_string(),
            ),
            before: None,
            after: None,
            additions: 1,
            deletions: 1,
            status: Some(DiffStatus::Modified),
        };

        let view = normalize(&diff);
        assert_eq!(text(&view, DiffSide::Deletions), "one\ntwo");
        assert_eq!(text(&view, DiffSide::Additions), "one\nthree");
    }

    #[test]
    fn renders_whole_file_vcs_patches_as_complete_diffs() {
        let file_diff = resolve_file_diff(&DiffSource {
            file: "a.ts".to_string(),
            patch: Some(
                "diff --git a/a.ts b/a.ts\nindex 1a2b3c4..5d6e7f8 100644\n--- a/a.ts\n+++ b/a.ts\n@@ -1,2 +1,2 @@\n one\n-old\n+new\n".to_string(),
            ),
            before: None,
            after: None,
        });

        assert!(!file_diff.is_partial);
        assert_eq!(file_diff.addition_lines, vec!["one\n", "new\n"]);
    }

    #[test]
    fn keeps_the_producers_line_alignment_for_complete_patches() {
        let patch = format!("{HEADER}@@ -1,3 +1,3 @@\n a\n-b\n-c\n+b\n+d\n");
        let file_diff = resolve_file_diff(&DiffSource {
            file: "a.ts".to_string(),
            patch: Some(patch),
            before: None,
            after: None,
        });

        assert!(!file_diff.is_partial);
        let counts: Vec<(usize, usize)> = file_diff
            .hunks
            .iter()
            .map(|h| (h.deletion_lines, h.addition_lines))
            .collect();
        assert_eq!(counts, vec![(2, 2)]);

        let content_diff = resolve_file_diff(&DiffSource {
            file: "a.ts".to_string(),
            patch: None,
            before: Some("a\nb\nc\n".to_string()),
            after: Some("a\nb\nd\n".to_string()),
        });
        assert_ne!(content_diff.cache_key, file_diff.cache_key);
    }

    #[test]
    fn splits_complete_patches_like_a_fresh_file_diff() {
        let cases = [
            (
                "missing final newlines",
                "@@ -1,2 +1,2 @@\n one\n-two\n\\ No newline at end of file\n+three\n\\ No newline at end of file\n",
            ),
            (
                "an added final newline",
                "@@ -1,2 +1,2 @@\n one\n-two\n\\ No newline at end of file\n+two\n",
            ),
            (
                "CRLF lines",
                "@@ -1,3 +1,3 @@\n one\r\n-two\r\n+three\r\n four\r\n",
            ),
            ("a new file", "@@ -0,0 +1,3 @@\n+one\n+two\n+three\n"),
            ("a deleted file", "@@ -1,3 +0,0 @@\n-one\n-two\n-three\n"),
            (
                "a leading marker",
                "@@ -1,1 +1,1 @@\n\\ No newline at end of file\n-old\n+new\n",
            ),
            (
                "interleaved changes",
                "@@ -1,4 +1,4 @@\n keep\n-a\n+b\n-c\n+d\n keep\n",
            ),
        ];

        for (label, hunk) in cases {
            let patch = format!("{HEADER}{hunk}");
            let contents = complete_patch_contents(&patch).expect(label);
            let mut actual = resolve_file_diff(&DiffSource {
                file: "a.ts".to_string(),
                patch: Some(patch),
                before: None,
                after: None,
            });
            actual.cache_key = None;

            let mut expected = parse_diff_from_file("a.ts", &contents.before, &contents.after);
            expected.cache_key = None;

            assert_eq!(actual, expected, "mismatch for case: {label}");
        }
    }

    #[test]
    fn keeps_the_exact_file_name_for_complete_patches() {
        for file in ["a\tb.ts", "a\nb.ts", "\"quoted\"", " padded.ts "] {
            assert_eq!(
                resolve_file_diff(&DiffSource {
                    file: file.to_string(),
                    patch: Some(format!("{HEADER}@@ -1,2 +1,2 @@\n one\n-old\n+new\n")),
                    before: None,
                    after: None,
                })
                .name,
                file
            );
            assert_eq!(
                resolve_file_diff(&DiffSource {
                    file: file.to_string(),
                    patch: Some(format!("{HEADER}@@ -0,0 +0,0 @@\n")),
                    before: None,
                    after: None,
                })
                .name,
                file
            );
        }
    }

    #[test]
    fn collapses_unchanged_runs_in_complete_patches_into_the_hunks_of_a_fresh_file_diff() {
        let before: Vec<String> = (0..40).map(|i| format!("line {i}\n")).collect();
        let after: Vec<String> = before
            .iter()
            .enumerate()
            .map(|(i, line)| {
                if i == 3 || i == 30 {
                    format!("changed {i}\n")
                } else {
                    line.clone()
                }
            })
            .collect();
        let body: String = before
            .iter()
            .zip(after.iter())
            .map(|(b, a)| {
                if b == a {
                    format!(" {b}")
                } else {
                    format!("-{b}+{a}")
                }
            })
            .collect();

        let file_diff = resolve_file_diff(&DiffSource {
            file: "a.ts".to_string(),
            patch: Some(format!("{HEADER}@@ -1,40 +1,40 @@\n{body}")),
            before: None,
            after: None,
        });

        assert_eq!(file_diff.hunks.len(), 2);
        let expected = parse_diff_from_file("a.ts", &before.concat(), &after.concat());
        assert_eq!(file_diff.hunks, expected.hunks);
    }

    #[test]
    fn keeps_ordinary_leading_tool_patches_partial() {
        let file_diff = resolve_file_diff(&DiffSource {
            file: "a.ts".to_string(),
            patch: Some(
                "Index: a.ts\n===================================================================\n--- a.ts\n+++ a.ts\n@@ -1,5 +1,5 @@\n-old\n+new\n two\n three\n four\n five\n".to_string(),
            ),
            before: None,
            after: None,
        });

        assert!(file_diff.is_partial);
        assert_eq!(
            file_diff.addition_lines,
            vec!["new\n", "two\n", "three\n", "four\n", "five\n"]
        );
    }

    #[test]
    fn keeps_separated_patch_hunks_partial_without_complete_file_contents() {
        let file_diff = resolve_file_diff(&DiffSource {
            file: "project.ts".to_string(),
            patch: Some(
                "Index: project.ts\n===================================================================\n--- project.ts\t\n+++ project.ts\t\n@@ -1,3 +1,2 @@\n import { and } from \"drizzle-orm\"\n-import { sql } from \"drizzle-orm\"\n import { ProjectTable } from \"./project.sql\"\n@@ -346,3 +345,3 @@\n import { Database } from \"@/storage/db\"\n-import { ProjectTable } from \"./project.sql\"\n+import { ProjectTable } from \"../project/project.sql\"\n import { SessionTable } from \"../session/session.sql\"\n".to_string(),
            ),
            before: None,
            after: None,
        });

        assert!(file_diff.is_partial);
        assert_eq!(file_diff.hunks.len(), 2);
        assert!(file_diff.hunks[1].collapsed_before > 0);
    }

    #[test]
    fn renders_headerless_persisted_patches() {
        let view = normalize(&ReviewDiff {
            file: "a.ts".to_string(),
            patch: Some("@@ -1 +1 @@\n-old\n+new\n".to_string()),
            before: None,
            after: None,
            additions: 1,
            deletions: 1,
            status: Some(DiffStatus::Modified),
        });

        assert_eq!(view.file_diff.name, "a.ts");
        assert!(view.file_diff.is_partial);
        assert_eq!(text(&view, DiffSide::Deletions), "old\n");
        assert_eq!(text(&view, DiffSide::Additions), "new\n");
    }

    #[test]
    fn does_not_share_headerless_patch_metadata_between_files() {
        let patch = "@@ -1 +1 @@\n-old\n+new\n";
        assert_eq!(
            resolve_file_diff(&DiffSource {
                file: "a.ts".to_string(),
                patch: Some(patch.to_string()),
                before: None,
                after: None,
            })
            .name,
            "a.ts"
        );
        assert_eq!(
            resolve_file_diff(&DiffSource {
                file: "b.ts".to_string(),
                patch: Some(patch.to_string()),
                before: None,
                after: None,
            })
            .name,
            "b.ts"
        );
    }

    #[test]
    fn reuses_a_highlight_identity_for_the_same_cached_patch() {
        for patch in [
            "@@ -1 +1 @@\n-old\n+new\n",
            "--- a.ts\t\n+++ a.ts\t\n@@ -1 +1 @@\n-old\n+new\n",
        ] {
            let first = resolve_file_diff(&DiffSource {
                file: "a.ts".to_string(),
                patch: Some(patch.to_string()),
                before: None,
                after: None,
            });
            assert!(first.cache_key.is_some());
            assert_eq!(
                resolve_file_diff(&DiffSource {
                    file: "a.ts".to_string(),
                    patch: Some(patch.to_string()),
                    before: None,
                    after: None,
                })
                .cache_key,
                first.cache_key
            );
            assert_ne!(
                resolve_file_diff(&DiffSource {
                    file: "b.ts".to_string(),
                    patch: Some(patch.to_string()),
                    before: None,
                    after: None,
                })
                .cache_key,
                first.cache_key
            );
            assert_ne!(
                resolve_file_diff(&DiffSource {
                    file: "a.ts".to_string(),
                    patch: Some(patch.replace("+new", "+next")),
                    before: None,
                    after: None,
                })
                .cache_key,
                first.cache_key
            );
        }
    }

    #[test]
    fn keys_preloaded_content_diffs_by_file_name_and_content() {
        let diff = ReviewDiff {
            file: "a.ts".to_string(),
            patch: None,
            before: Some("one\n".to_string()),
            after: Some("two\n".to_string()),
            additions: 1,
            deletions: 1,
            status: None,
        };
        let first = normalize(&diff).file_diff;
        assert!(first.cache_key.is_some());
        assert_eq!(normalize(&diff).file_diff.cache_key, first.cache_key);

        let mut py = diff.clone();
        py.file = "a.py".to_string();
        assert_ne!(normalize(&py).file_diff.cache_key, first.cache_key);

        let mut three = diff;
        three.after = Some("three\n".to_string());
        assert_ne!(normalize(&three).file_diff.cache_key, first.cache_key);
    }

    #[test]
    fn does_not_reuse_an_evicted_highlight_identity_for_different_content() {
        let patch = "@@ -1 +1 @@\n-old\n+new\n";
        let first = resolve_file_diff(&DiffSource {
            file: "evicted.ts".to_string(),
            patch: Some(patch.to_string()),
            before: None,
            after: None,
        });

        let keys: Vec<Option<String>> = (0..20)
            .map(|index| {
                resolve_file_diff(&DiffSource {
                    file: "evicted.ts".to_string(),
                    patch: Some(patch.replace("+new", &format!("+new{index}"))),
                    before: None,
                    after: None,
                })
                .cache_key
            })
            .collect();

        assert!(!keys.contains(&first.cache_key));
        let restored = resolve_file_diff(&DiffSource {
            file: "evicted.ts".to_string(),
            patch: Some(patch.to_string()),
            before: None,
            after: None,
        });
        assert_eq!(restored.addition_lines, first.addition_lines);
        assert!(restored.cache_key.is_some());
    }

    #[test]
    fn keeps_capped_header_only_patches_partial() {
        let file_diff = resolve_file_diff(&DiffSource {
            file: "a.ts".to_string(),
            patch: Some(
                "Index: a.ts\n===================================================================\n--- a.ts\t\n+++ a.ts\t\n".to_string(),
            ),
            before: None,
            after: None,
        });

        assert_eq!(file_diff.name, "a.ts");
        assert!(file_diff.is_partial);
        assert!(file_diff.hunks.is_empty());
    }

    #[test]
    fn keeps_full_preloaded_content_as_a_complete_diff() {
        let view = normalize(&ReviewDiff {
            file: "a.ts".to_string(),
            patch: None,
            before: Some("one\n".to_string()),
            after: Some("two\n".to_string()),
            additions: 1,
            deletions: 1,
            status: Some(DiffStatus::Modified),
        });

        assert!(!view.file_diff.is_partial);
        assert_eq!(text(&view, DiffSide::Deletions), "one\n");
        assert_eq!(text(&view, DiffSide::Additions), "two\n");
    }

    #[test]
    fn ignores_malformed_persisted_patches() {
        let view = normalize(&ReviewDiff {
            file: "a.ts".to_string(),
            patch: Some(
                "diff --git a/a.ts b/a.ts\nindex ff4ceb2..65a1de0 100644\n--- a/a.ts\n+++ b/a.ts\n@@ -1,3 +1,3 @@\n keep\n+add\n same\r".to_string(),
            ),
            before: None,
            after: None,
            additions: 1,
            deletions: 1,
            status: Some(DiffStatus::Modified),
        });

        assert_eq!(text(&view, DiffSide::Deletions), "");
        assert_eq!(text(&view, DiffSide::Additions), "");
    }
}
