//! 1:1 port of `packages/app/src/new-session/workspace/controller.ts`.

use crate::runtime::server::types::Project;
use crate::util::path::same_directory;
use crate::workspaces::paths::{
    WorkspaceDefaultDestination, WorkspaceDestination, WorkspaceLastUsed, WorkspaceProject,
    is_workspace_directory, is_workspace_selection, workspace_default_selection,
    workspace_selection_destination,
};

struct ProjectAdapter<'a>(&'a Project);

impl WorkspaceProject for ProjectAdapter<'_> {
    fn worktree(&self) -> &str {
        &self.0.worktree
    }

    fn sandboxes(&self) -> &[String] {
        &self.0.sandboxes
    }
}

pub fn resolve_new_session_worktree<'a>(
    enabled: bool,
    selected: Option<&'a str>,
    fallback: Option<&'a str>,
) -> &'a str {
    if !enabled {
        return "main";
    }
    if let Some(selected) = selected
        && !selected.is_empty()
    {
        return selected;
    }
    fallback.filter(|f| !f.is_empty()).unwrap_or("main")
}

pub fn resolve_new_session_branch(
    worktree: &str,
    root: &str,
    create_branch: Option<&str>,
    worktree_branch: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    if worktree == "create"
        && let Some(branch) = create_branch
        && !branch.is_empty()
    {
        return Some(branch.to_string());
    }
    let directory = if worktree == "main" || worktree == "create" {
        root
    } else {
        worktree
    };
    worktree_branch(directory)
}

pub fn resolve_new_session_git(project_vcs: Option<&str>, branch: Option<&str>) -> bool {
    project_vcs == Some("git") || branch.is_some()
}

pub fn cycle_new_session_worktree<'a>(current: &str, existing: Option<&'a str>) -> &'a str {
    if current == "main" {
        return "create";
    }
    if current == "create" {
        return existing.filter(|e| !e.is_empty()).unwrap_or("main");
    }
    "main"
}

#[derive(Clone, Debug, Default)]
pub struct NewSessionWorkspaceController {
    pub selected_worktree: Option<String>,
    pub selected_branch: Option<String>,
    pub existing: Option<(String, String)>,
    pub search: String,
    pub worktrees_loaded: bool,
}

impl NewSessionWorkspaceController {
    pub fn resolved_selection<'a>(
        &'a self,
        project: Option<&Project>,
        worktree_directories: &[String],
    ) -> Option<&'a str> {
        let project = project?;
        let worktree = self.selected_worktree.as_deref()?;
        if worktree.is_empty() {
            return None;
        }
        if is_workspace_selection(Some(&ProjectAdapter(project)), worktree) {
            return Some(worktree);
        }
        if !self.worktrees_loaded {
            return Some(worktree);
        }
        worktree_directories
            .iter()
            .any(|item| same_directory(item, worktree))
            .then_some(worktree)
    }

    pub fn fallback(
        project: Option<&Project>,
        default_destination: WorkspaceDefaultDestination,
        last_used: Option<WorkspaceLastUsed>,
    ) -> &'static str {
        if project.is_none() {
            return "main";
        }
        match workspace_default_selection(default_destination, last_used) {
            WorkspaceDestination::Main => "main",
            WorkspaceDestination::Create => "create",
        }
    }

    pub fn is_workspace_active(
        &self,
        project: Option<&Project>,
        current: &str,
        worktree_directories: &[String],
    ) -> bool {
        if current == "create" {
            return true;
        }
        let Some(project) = project else {
            return false;
        };
        if current == "main" {
            return false;
        }
        if is_workspace_directory(Some(&ProjectAdapter(project)), current)
            || !self.worktrees_loaded
        {
            return true;
        }
        worktree_directories
            .iter()
            .any(|item| same_directory(item, current))
    }

    pub fn existing_directory<'a>(
        &'a self,
        project: Option<&Project>,
        worktree_directories: &[String],
    ) -> Option<&'a str> {
        let project = project?;
        let (project_id, dir) = self.existing.as_ref()?;
        if project_id != &project.id {
            return None;
        }
        worktree_directories
            .iter()
            .any(|item| same_directory(item, dir))
            .then_some(dir.as_str())
    }

    pub fn last_used_destination(worktree: &str, project_worktree: &str) -> WorkspaceLastUsed {
        if workspace_selection_destination(worktree, project_worktree) == WorkspaceDestination::Main
        {
            WorkspaceLastUsed::Local
        } else {
            WorkspaceLastUsed::Workspace
        }
    }

    pub fn reset(&mut self) {
        self.selected_worktree = None;
        self.selected_branch = None;
    }

    pub fn select(&mut self, worktree: impl Into<String>) {
        self.selected_branch = None;
        self.selected_worktree = Some(worktree.into());
    }

    pub fn create(&mut self, branch: impl Into<String>) {
        self.selected_branch = Some(branch.into());
        self.selected_worktree = Some("create".to_string());
    }
}

pub fn create_new_session_workspace_controller() -> NewSessionWorkspaceController {
    NewSessionWorkspaceController::default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn resolves_new_session_worktree_across_all_fallback_and_stale_cases() {
        assert_eq!(
            resolve_new_session_worktree(false, Some("/project/feature"), None),
            "main"
        );
        assert_eq!(
            resolve_new_session_worktree(true, None, Some("create")),
            "create"
        );
        assert_eq!(
            resolve_new_session_worktree(true, None, Some("main")),
            "main"
        );
        assert_eq!(resolve_new_session_worktree(true, None, None), "main");
        assert_eq!(
            resolve_new_session_worktree(true, Some("/worktree"), None),
            "/worktree"
        );
    }

    #[test]
    fn resolves_the_branch_for_main_create_and_existing_worktrees() {
        let branches: HashMap<&str, &str> = [
            ("/project", "dev"),
            ("/project/feature", "feature"),
        ]
        .into_iter()
        .collect();
        let lookup = |worktree: &str| branches.get(worktree).map(|s| (*s).to_string());

        let cases = [
            ("main", "/project", None, Some("dev")),
            ("create", "/project", None, Some("dev")),
            ("/project/feature", "/project", None, Some("feature")),
            ("/missing", "/project", None, None),
            ("create", "/project", Some("release"), Some("release")),
        ];

        for (worktree, root, create_branch, expected) in cases {
            assert_eq!(
                resolve_new_session_branch(worktree, root, create_branch, lookup).as_deref(),
                expected
            );
        }
    }

    #[test]
    fn uses_location_vcs_state_when_the_project_inventory_is_stale() {
        assert!(resolve_new_session_git(None, Some("dev")));
        assert!(resolve_new_session_git(Some("git"), None));
        assert!(!resolve_new_session_git(None, None));
    }

    #[test]
    fn cycles_between_main_create_and_existing_worktree() {
        let existing = "/project/feature";
        let cases = [
            ("main", None, "create"),
            ("create", None, "main"),
            (existing, Some(existing), "main"),
            ("main", Some(existing), "create"),
            ("create", Some(existing), existing),
        ];

        for (current, remembered, expected) in cases {
            assert_eq!(cycle_new_session_worktree(current, remembered), expected);
        }
    }
}
