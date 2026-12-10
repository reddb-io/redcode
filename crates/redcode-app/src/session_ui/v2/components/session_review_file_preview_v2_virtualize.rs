//! 1:1 port of `packages/session-ui/src/v2/components/session-review-file-preview-v2-virtualize.ts`.

const LINE_THRESHOLD: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReviewDiffLineCounts {
    pub addition_lines: usize,
    pub deletion_lines: usize,
}

pub fn should_virtualize_review_diff(input: ReviewDiffLineCounts) -> bool {
    input.addition_lines.max(input.deletion_lines) > LINE_THRESHOLD
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_small_diffs_directly() {
        assert!(!should_virtualize_review_diff(ReviewDiffLineCounts {
            addition_lines: 500,
            deletion_lines: 500,
        }));
    }

    #[test]
    fn virtualizes_large_diffs() {
        assert!(should_virtualize_review_diff(ReviewDiffLineCounts {
            addition_lines: 501,
            deletion_lines: 1,
        }));
        assert!(should_virtualize_review_diff(ReviewDiffLineCounts {
            addition_lines: 1,
            deletion_lines: 501,
        }));
    }
}
