//! 1:1 port of `packages/gui-extensions/src/review/contributions.ts`.

use crate::gui_extensions::sdk::{
    AbortSignal, MountedSession, ReviewAnnotation, ReviewAnnotationContribution,
    ReviewAnnotationLoadInput, ReviewHunk, ReviewLensContribution, ReviewLensFileInput,
    ReviewLensHunkInput, SessionScreen,
};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::LazyLock;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDiffInfo {
    pub file: String,
    pub patch: String,
    pub additions: usize,
    pub deletions: usize,
    pub status: String,
}

static HUNK_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^@@[^@]*@@").unwrap());

struct Patch {
    prefix: Vec<String>,
    hunks: Vec<ReviewHunk>,
}

fn parse_patch(patch: &str) -> Patch {
    let lines: Vec<String> = patch.split('\n').map(str::to_string).collect();
    let Some(first) = lines.iter().position(|line| HUNK_RE.is_match(line)) else {
        return Patch {
            prefix: lines,
            hunks: Vec::new(),
        };
    };

    let mut hunks = Vec::new();
    let mut header = String::new();
    let mut body: Vec<String> = Vec::new();

    for line in &lines[first..] {
        if HUNK_RE.is_match(line) {
            if !header.is_empty() {
                hunks.push(ReviewHunk {
                    header: std::mem::take(&mut header),
                    lines: std::mem::take(&mut body),
                });
            }
            header = line.clone();
            continue;
        }
        body.push(line.clone());
    }
    if !header.is_empty() {
        hunks.push(ReviewHunk {
            header,
            lines: body,
        });
    }

    Patch {
        prefix: lines[..first].to_vec(),
        hunks,
    }
}

fn count_marker(lines: &[String], marker: char) -> usize {
    let triple: String = std::iter::repeat_n(marker, 3).collect();
    lines
        .iter()
        .filter(|line| line.starts_with(marker) && !line.starts_with(&triple))
        .count()
}

/// Applies installed review lenses while isolating one plugin's failure from every other contribution.
pub fn apply_review_lenses<R>(
    diffs: &[FileDiffInfo],
    session: &MountedSession,
    screen: &SessionScreen,
    lenses: &[ReviewLensContribution],
    mut report: Option<R>,
) -> Vec<FileDiffInfo>
where
    R: FnMut(&str, &str),
{
    let mut out = Vec::new();
    let has_active_hunk_lens = lenses
        .iter()
        .any(|lens| lens.hunk.is_some() && !lens.signal.is_aborted());

    for diff in diffs {
        let mut visible = true;
        for lens in lenses {
            let Some(ref file_fn) = lens.file else {
                continue;
            };
            if lens.signal.is_aborted() {
                continue;
            }
            let input = ReviewLensFileInput {
                session,
                screen,
                file: &diff.file,
                patch: &diff.patch,
                signal: &lens.signal,
            };
            match file_fn(&input) {
                Ok(keep) => {
                    if !keep {
                        visible = false;
                        break;
                    }
                }
                Err(err) => {
                    if let Some(ref mut rep) = report {
                        rep(&lens.owner, &err);
                    }
                }
            }
        }

        if !visible {
            continue;
        }

        let parsed = parse_patch(&diff.patch);
        if parsed.hunks.is_empty() || !has_active_hunk_lens {
            out.push(diff.clone());
            continue;
        }

        let mut kept_hunks = Vec::new();
        for hunk in parsed.hunks {
            let mut keep_hunk = true;
            for lens in lenses {
                let Some(ref hunk_fn) = lens.hunk else {
                    continue;
                };
                if lens.signal.is_aborted() {
                    continue;
                }
                let input = ReviewLensHunkInput {
                    session,
                    screen,
                    file: &diff.file,
                    patch: &diff.patch,
                    hunk: &hunk,
                    signal: &lens.signal,
                };
                match hunk_fn(&input) {
                    Ok(keep) => {
                        if !keep {
                            keep_hunk = false;
                            break;
                        }
                    }
                    Err(err) => {
                        if let Some(ref mut rep) = report {
                            rep(&lens.owner, &err);
                        }
                    }
                }
            }
            if keep_hunk {
                kept_hunks.push(hunk);
            }
        }

        if kept_hunks.is_empty() {
            continue;
        }

        let mut body: Vec<String> = Vec::new();
        for hunk in kept_hunks {
            body.push(hunk.header);
            body.extend(hunk.lines);
        }

        let mut full_lines = parsed.prefix;
        full_lines.extend(body.iter().cloned());

        out.push(FileDiffInfo {
            file: diff.file.clone(),
            status: diff.status.clone(),
            patch: full_lines.join("\n"),
            additions: count_marker(&body, '+'),
            deletions: count_marker(&body, '-'),
        });
    }

    out
}

const MAX_ANNOTATIONS: usize = 100;
const MAX_TITLE: usize = 160;
const MAX_BODY: usize = 2_000;

/// Bounds and validates untrusted annotation results before they reach the diff renderer.
pub fn bound_review_annotations(values: &[ReviewAnnotation]) -> Vec<ReviewAnnotation> {
    let mut ids = HashSet::new();
    let mut out = Vec::new();

    for value in values.iter().take(MAX_ANNOTATIONS) {
        if value.id.is_empty() || value.line < 1 || !ids.insert(value.id.clone()) {
            continue;
        }
        out.push(ReviewAnnotation {
            id: value.id.clone(),
            line: value.line,
            title: value.title.chars().take(MAX_TITLE).collect(),
            body: value
                .body
                .as_ref()
                .map(|b| b.chars().take(MAX_BODY).collect()),
        });
    }

    out
}

/// Loads one visible file's annotation sources independently, preserving successful results.
pub async fn load_review_annotations<R>(
    sources: &[ReviewAnnotationContribution],
    session: &MountedSession,
    screen: &SessionScreen,
    file: &str,
    patch: &str,
    signal: &AbortSignal,
    mut report: Option<R>,
) -> Vec<ReviewAnnotation>
where
    R: FnMut(&str, &str),
{
    let mut groups: Vec<ReviewAnnotation> = Vec::new();

    for source in sources {
        if source.signal.is_aborted() || signal.is_aborted() {
            continue;
        }
        let combined = AbortSignal::new();
        let src_sig = source.signal.clone();
        let in_sig = signal.clone();
        let combined_clone = combined.clone();
        let watcher = tokio::spawn(async move {
            tokio::select! {
                _ = src_sig.cancelled() => combined_clone.abort(),
                _ = in_sig.cancelled() => combined_clone.abort(),
            }
        });

        let fut = (source.load)(ReviewAnnotationLoadInput {
            session,
            screen,
            file,
            patch,
            signal: combined.clone(),
        });
        let result = fut.await;
        watcher.abort();

        match result {
            Ok(values) => {
                if !combined.is_aborted() {
                    for mut ann in bound_review_annotations(&values) {
                        ann.id = format!("{}:{}", source.owner, ann.id);
                        groups.push(ann);
                    }
                }
            }
            Err(err) => {
                if !combined.is_aborted()
                    && let Some(ref mut rep) = report
                {
                    rep(&source.owner, &err);
                }
            }
        }
    }

    bound_review_annotations(&groups)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_files_and_hunks_without_mutating_source_diff() {
        let session = MountedSession {
            key: "server/session".to_string(),
        };
        let screen = SessionScreen {};
        let diff = FileDiffInfo {
            file: "src/main.ts".to_string(),
            status: "modified".to_string(),
            additions: 2,
            deletions: 2,
            patch: [
                "--- a/src/main.ts",
                "+++ b/src/main.ts",
                "@@ -1 +1 @@",
                "-old",
                "+new",
                "@@ -8 +8 @@",
                "-remove",
                "+keep",
            ]
            .join("\n"),
        };
        let lens = ReviewLensContribution {
            id: "focused".to_string(),
            title: "Focused".to_string(),
            owner: "fixture:1".to_string(),
            signal: AbortSignal::new(),
            file: Some(Box::new(|input| Ok(input.file.ends_with(".ts")))),
            hunk: Some(Box::new(|input| {
                Ok(input.hunk.lines.iter().any(|l| l == "+keep"))
            })),
        };

        let result = apply_review_lenses(
            std::slice::from_ref(&diff),
            &session,
            &screen,
            &[lens],
            None::<fn(&str, &str)>,
        );

        assert_eq!(result.len(), 1);
        assert!(!result[0].patch.contains("+new"));
        assert!(result[0].patch.contains("+keep"));
        assert_eq!(result[0].additions, 1);
        assert!(diff.patch.contains("+new"));
    }

    #[test]
    fn isolates_a_broken_lens_and_keeps_review_visible() {
        let session = MountedSession {
            key: "server/session".to_string(),
        };
        let screen = SessionScreen {};
        let mut errors: Vec<String> = Vec::new();
        let lens = ReviewLensContribution {
            id: "broken".to_string(),
            title: "Broken".to_string(),
            owner: "fixture:2".to_string(),
            signal: AbortSignal::new(),
            file: Some(Box::new(|_| Err("fixture failed".to_string()))),
            hunk: None,
        };
        let diffs = vec![FileDiffInfo {
            file: "a.ts".to_string(),
            patch: "@@ -1 +1 @@\n-a\n+b".to_string(),
            additions: 1,
            deletions: 1,
            status: "modified".to_string(),
        }];

        let result = apply_review_lenses(
            &diffs,
            &session,
            &screen,
            &[lens],
            Some(|owner: &str, _: &str| errors.push(owner.to_string())),
        );
        assert_eq!(result, diffs);
        assert_eq!(errors, vec!["fixture:2"]);
    }

    #[test]
    fn bounds_annotation_count_size_and_duplicate_ids() {
        let values: Vec<ReviewAnnotation> = (0..110)
            .map(|index| ReviewAnnotation {
                id: if index == 1 {
                    "0".to_string()
                } else {
                    index.to_string()
                },
                line: (index + 1) as i64,
                title: "x".repeat(200),
                body: Some("y".repeat(3_000)),
            })
            .collect();

        let result = bound_review_annotations(&values);
        assert_eq!(result.len(), 99);
        assert_eq!(result[0].title.len(), 160);
        assert_eq!(result[0].body.as_ref().unwrap().len(), 2_000);
    }

    #[tokio::test]
    async fn cancels_removed_sources_and_preserves_successful_peers() {
        let session = MountedSession {
            key: "server/session".to_string(),
        };
        let screen = SessionScreen {};
        let removed = AbortSignal::new();
        removed.abort();

        let gone = ReviewAnnotationContribution {
            id: "gone".to_string(),
            title: "Gone".to_string(),
            owner: "fixture:gone".to_string(),
            signal: removed,
            load: Box::new(|_| {
                Box::pin(async {
                    Ok(vec![ReviewAnnotation {
                        id: "stale".to_string(),
                        line: 1,
                        title: "Stale".to_string(),
                        body: None,
                    }])
                })
            }),
        };
        let good = ReviewAnnotationContribution {
            id: "good".to_string(),
            title: "Good".to_string(),
            owner: "fixture:good".to_string(),
            signal: AbortSignal::new(),
            load: Box::new(|_| {
                Box::pin(async {
                    Ok(vec![ReviewAnnotation {
                        id: "ok".to_string(),
                        line: 2,
                        title: "Useful".to_string(),
                        body: None,
                    }])
                })
            }),
        };

        let result = load_review_annotations(
            &[gone, good],
            &session,
            &screen,
            "a.ts",
            "@@ -1 +1 @@",
            &AbortSignal::new(),
            None::<fn(&str, &str)>,
        )
        .await;

        assert_eq!(
            result,
            vec![ReviewAnnotation {
                id: "fixture:good:ok".to_string(),
                line: 2,
                title: "Useful".to_string(),
                body: None,
            }]
        );
    }
}
