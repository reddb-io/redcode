//! 1:1 port of `packages/gui-extensions/src/details/paths.ts`.

use crate::util::path::same_directory;
use serde::{Deserialize, Serialize};

/// Project worktree and optional sandbox directory list.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectWorkspaces {
    pub worktree: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandboxes: Option<Vec<String>>,
}

/// Returns project sandbox directories excluding any that resolve to the same directory as `worktree`.
pub fn workspace_directories(project: &ProjectWorkspaces) -> Vec<String> {
    project
        .sandboxes
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .filter(|directory| !same_directory(&project.worktree, directory))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_out_sandboxes_matching_worktree_including_trailing_slashes() {
        let project = ProjectWorkspaces {
            worktree: "/workspace/repo".to_string(),
            sandboxes: Some(vec![
                "/workspace/repo".to_string(),
                "/workspace/repo/".to_string(),
                "/workspace/repo-wt-1".to_string(),
                "/workspace/repo-wt-2/".to_string(),
            ]),
        };

        assert_eq!(
            workspace_directories(&project),
            vec![
                "/workspace/repo-wt-1".to_string(),
                "/workspace/repo-wt-2/".to_string(),
            ]
        );
    }

    #[test]
    fn filters_windows_directories_case_and_separator_insensitively() {
        let project = ProjectWorkspaces {
            worktree: r"C:\Work\Repo\".to_string(),
            sandboxes: Some(vec![
                "c:/work/repo".to_string(),
                r"C:\Work\Repo-feature".to_string(),
            ]),
        };

        assert_eq!(
            workspace_directories(&project),
            vec![r"C:\Work\Repo-feature".to_string()]
        );
    }

    #[test]
    fn returns_empty_when_sandboxes_absent_or_empty() {
        let none = ProjectWorkspaces {
            worktree: "/workspace/repo".to_string(),
            sandboxes: None,
        };
        assert!(workspace_directories(&none).is_empty());

        let empty = ProjectWorkspaces {
            worktree: "/workspace/repo".to_string(),
            sandboxes: Some(Vec::new()),
        };
        assert!(workspace_directories(&empty).is_empty());
    }
}
