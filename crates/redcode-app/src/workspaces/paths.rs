//! 1:1 port of `packages/app/src/workspaces/paths.ts`.

use crate::schema::session;
use crate::util::path::{contains_directory, same_directory};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeDirectory {
    pub directory: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strategy: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkspaceDefaultDestination {
    LastUsed,
    Local,
    New,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkspaceLastUsed {
    Local,
    Workspace,
}

pub trait WorkspaceProject {
    fn worktree(&self) -> &str;
    fn sandboxes(&self) -> &[String] {
        &[]
    }
    fn worktrees(&self) -> &[WorktreeDirectory] {
        &[]
    }
}

pub trait IdentifiableWorkspaceProject: WorkspaceProject {
    fn project_id(&self) -> &str;
}

pub fn workspace_directories<P: WorkspaceProject>(project: &P) -> Vec<String> {
    project
        .sandboxes()
        .iter()
        .filter(|directory| !same_directory(project.worktree(), directory))
        .cloned()
        .collect()
}

pub fn managed_workspace_directories<P: WorkspaceProject>(project: &P) -> Vec<String> {
    project
        .worktrees()
        .iter()
        .filter(|worktree| worktree.strategy.is_some())
        .map(|worktree| worktree.directory.as_str())
        .filter(|directory| !same_directory(project.worktree(), directory))
        .map(str::to_owned)
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceInventoryItem<P> {
    pub directory: String,
    pub project: P,
}

pub fn workspace_inventory<P: IdentifiableWorkspaceProject + Clone>(
    projects: &[P],
) -> Vec<WorkspaceInventoryItem<P>> {
    projects
        .iter()
        .flat_map(|project| {
            managed_workspace_directories(project)
                .into_iter()
                .map(move |directory| WorkspaceInventoryItem {
                    directory,
                    project: project.clone(),
                })
        })
        .collect()
}

pub fn filter_workspace_inventory<P: IdentifiableWorkspaceProject + Clone>(
    workspaces: &[WorkspaceInventoryItem<P>],
    project: &str,
) -> Vec<WorkspaceInventoryItem<P>> {
    if project == "all" {
        return workspaces.to_vec();
    }
    workspaces
        .iter()
        .filter(|workspace| workspace.project.project_id() == project)
        .cloned()
        .collect()
}

pub fn sessions_for_workspace(
    sessions: &[session::Info],
    workspace: &str,
) -> Vec<session::Info> {
    let mut out: Vec<session::Info> = sessions
        .iter()
        .filter(|s| s.time.archived.is_none())
        .filter(|s| contains_directory(workspace, s.location.directory.as_str()))
        .cloned()
        .collect();
    out.sort_by_key(|a| std::cmp::Reverse(a.time.updated.0));
    out
}

pub fn merge_workspace_session_inventory(
    server: &[session::Info],
    cached: &[session::Info],
) -> Vec<session::Info> {
    let mut order: Vec<String> = Vec::with_capacity(server.len() + cached.len());
    let mut sessions: HashMap<String, session::Info> = HashMap::new();
    for s in server {
        let id = s.id.as_str().to_owned();
        if !sessions.contains_key(&id) {
            order.push(id.clone());
        }
        sessions.insert(id, s.clone());
    }
    for s in cached {
        let id = s.id.as_str().to_owned();
        match sessions.get(&id) {
            None => {
                order.push(id.clone());
                sessions.insert(id, s.clone());
            }
            Some(current) if s.time.updated.0 > current.time.updated.0 => {
                sessions.insert(id, s.clone());
            }
            Some(_) => {}
        }
    }
    order
        .into_iter()
        .filter_map(|id| sessions.remove(&id))
        .collect()
}

pub fn remove_workspaces_sequentially<T, E, F>(workspaces: &[T], mut remove: F) -> Result<(), E>
where
    F: FnMut(&T) -> Result<(), E>,
{
    for workspace in workspaces {
        remove(workspace)?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkspaceStatus {
    Clean,
    Dirty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkspaceDeleteInspection {
    pub active: bool,
    pub linked: bool,
    pub dirty: bool,
}

pub struct InspectWorkspaceDeletionInput<'a> {
    pub workspace: &'a str,
    pub active_directory: Option<&'a str>,
    pub sessions: &'a [session::Info],
    pub status: WorkspaceStatus,
}

pub fn inspect_workspace_deletion(
    input: InspectWorkspaceDeletionInput<'_>,
) -> WorkspaceDeleteInspection {
    WorkspaceDeleteInspection {
        active: input
            .active_directory
            .is_some_and(|dir| !dir.is_empty() && contains_directory(input.workspace, dir)),
        linked: input.sessions.iter().any(|session| {
            session.time.archived.is_none()
                && contains_directory(input.workspace, session.location.directory.as_str())
        }),
        dirty: input.status == WorkspaceStatus::Dirty,
    }
}

pub fn is_workspace_directory<P: WorkspaceProject>(project: Option<&P>, directory: &str) -> bool {
    let Some(project) = project else {
        return false;
    };
    if same_directory(project.worktree(), directory) {
        return false;
    }
    workspace_directories(project)
        .iter()
        .any(|workspace| contains_directory(workspace, directory))
}

pub fn is_project_directory<P: WorkspaceProject>(project: Option<&P>, directory: &str) -> bool {
    let Some(project) = project else {
        return false;
    };
    std::iter::once(project.worktree())
        .chain(project.sandboxes().iter().map(String::as_str))
        .any(|root| contains_directory(root, directory))
}

pub fn is_workspace_selection<P: WorkspaceProject>(project: Option<&P>, selection: &str) -> bool {
    if selection == "main" || selection == "create" {
        return true;
    }
    let Some(project) = project else {
        return false;
    };
    if same_directory(project.worktree(), selection) {
        return true;
    }
    is_workspace_directory(Some(project), selection)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkspaceDestination {
    Main,
    Create,
}

pub fn workspace_selection_destination(
    selection: &str,
    project_worktree: &str,
) -> WorkspaceDestination {
    if selection == "main" || same_directory(selection, project_worktree) {
        WorkspaceDestination::Main
    } else {
        WorkspaceDestination::Create
    }
}

pub fn workspace_default_selection(
    setting: WorkspaceDefaultDestination,
    last_used: Option<WorkspaceLastUsed>,
) -> WorkspaceDestination {
    match setting {
        WorkspaceDefaultDestination::Local => WorkspaceDestination::Main,
        WorkspaceDefaultDestination::New => WorkspaceDestination::Create,
        WorkspaceDefaultDestination::LastUsed => match last_used {
            Some(WorkspaceLastUsed::Workspace) => WorkspaceDestination::Create,
            _ => WorkspaceDestination::Main,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::location;
    use crate::schema::money::USD;
    use crate::schema::project;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session_id::SessionID;
    use crate::schema::token_usage;
    use crate::workspaces::path_key::path_key;

    fn test_session_id(id: &str) -> SessionID {
        serde_json::from_value(serde_json::Value::String(id.to_owned())).unwrap()
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct TestProject {
        id: String,
        worktree: String,
        sandboxes: Vec<String>,
        worktrees: Vec<WorktreeDirectory>,
    }

    impl WorkspaceProject for TestProject {
        fn worktree(&self) -> &str {
            &self.worktree
        }
        fn sandboxes(&self) -> &[String] {
            &self.sandboxes
        }
        fn worktrees(&self) -> &[WorktreeDirectory] {
            &self.worktrees
        }
    }

    impl IdentifiableWorkspaceProject for TestProject {
        fn project_id(&self) -> &str {
            &self.id
        }
    }

    fn make_session(id: &str, directory: &str, updated: i64, archived: Option<i64>) -> session::Info {
        session::Info {
            id: test_session_id(id),
            parent_id: None,
            fork: None,
            project_id: project::ID::new("project"),
            agent: None,
            model: None,
            cost: USD::ZERO,
            tokens: token_usage::Info::default(),
            outcome: None,
            time: session::Time {
                created: DateTimeUtcFromMillis(1),
                updated: DateTimeUtcFromMillis(updated),
                idle: None,
                viewed: None,
                archived: archived.map(DateTimeUtcFromMillis),
            },
            title: None,
            share: None,
            location: location::Ref {
                directory: AbsolutePath::new(directory),
                workspace_id: None,
            },
            subpath: None,
            metadata: None,
            permissions: None,
            revert: None,
        }
    }

    #[test]
    fn distinguishes_managed_workspaces_from_local_repository() {
        let project = TestProject {
            id: "project".to_owned(),
            worktree: "C:\\repo\\".to_owned(),
            sandboxes: vec![
                "C:\\repo-workspaces\\feature\\".to_owned(),
                "C:\\repo-workspaces\\other".to_owned(),
            ],
            worktrees: vec![],
        };
        assert!(!is_workspace_directory(Some(&project), "C:\\repo"));
        assert!(is_workspace_directory(
            Some(&project),
            "C:\\repo-workspaces\\feature"
        ));
        assert!(is_workspace_directory(
            Some(&project),
            "c:\\repo-workspaces\\feature\\packages\\app"
        ));
        let posix = TestProject {
            id: "p".to_owned(),
            worktree: "/repo".to_owned(),
            sandboxes: vec!["/repo/.worktrees/feature".to_owned()],
            worktrees: vec![],
        };
        assert!(is_workspace_directory(
            Some(&posix),
            "/repo/.worktrees/feature"
        ));
        assert!(!is_workspace_directory(Some(&project), "C:\\other"));
        assert!(!is_workspace_directory::<TestProject>(
            None,
            "C:\\repo-workspaces\\feature"
        ));

        let root = "C:/OpenCode/WorkspaceAccent";
        let worktrees = vec![
            WorktreeDirectory {
                directory: root.to_owned(),
                strategy: None,
            },
            WorktreeDirectory {
                directory: format!("{root}/.worktrees/feature"),
                strategy: Some("git".to_owned()),
            },
            WorktreeDirectory {
                directory: "C:/OpenCode/WorkspaceCopy".to_owned(),
                strategy: Some("copy".to_owned()),
            },
            WorktreeDirectory {
                directory: "C:/OpenCode/RegisteredDirectory".to_owned(),
                strategy: None,
            },
        ];
        let sandboxes: Vec<String> = worktrees
            .iter()
            .map(|w| w.directory.clone())
            .filter(|d| !same_directory(root, d))
            .collect();
        let inventoried = TestProject {
            id: "project".to_owned(),
            worktree: root.to_owned(),
            sandboxes,
            worktrees,
        };
        assert!(!is_workspace_directory(
            Some(&inventoried),
            &format!("{root}/packages/app")
        ));
        assert!(!is_workspace_directory(
            Some(&inventoried),
            &format!("{root}/.worktrees/feature-x")
        ));
        assert!(is_workspace_directory(
            Some(&inventoried),
            "C:/OpenCode/WorkspaceCopy"
        ));
        assert!(is_workspace_directory(
            Some(&inventoried),
            "C:/OpenCode/RegisteredDirectory"
        ));
    }

    #[test]
    fn path_key_normalizes_separators_and_trailing_slashes() {
        let cases = [
            ("/tmp/demo///", "/tmp/demo"),
            ("C:\\tmp\\demo\\\\", "C:/tmp/demo"),
            ("/", "/"),
            ("///", "/"),
            ("C:\\", "C:/"),
            ("C://", "C:/"),
            ("C:///", "C:/"),
        ];
        for (input, expected) in cases {
            assert_eq!(path_key(input), expected, "input={input:?}");
        }
    }

    #[test]
    fn accepts_local_new_and_managed_workspace_selections() {
        let project = TestProject {
            id: "p".to_owned(),
            worktree: "/repo".to_owned(),
            sandboxes: vec!["/workspaces/feature".to_owned()],
            worktrees: vec![],
        };
        assert!(is_workspace_selection(Some(&project), "main"));
        assert!(is_workspace_selection(Some(&project), "create"));
        assert!(is_workspace_selection(Some(&project), "/repo/"));
        assert!(is_workspace_selection(
            Some(&project),
            "/workspaces/feature/"
        ));
        let win = TestProject {
            id: "w".to_owned(),
            worktree: "C:\\repo".to_owned(),
            sandboxes: vec![],
            worktrees: vec![],
        };
        assert!(is_workspace_selection(Some(&win), "c:\\repo\\"));
        assert!(!is_workspace_selection(Some(&project), "/other/workspace"));
    }

    #[test]
    fn keeps_local_intent_for_main_and_project_root() {
        assert_eq!(
            workspace_selection_destination("main", "/repo"),
            WorkspaceDestination::Main
        );
        assert_eq!(
            workspace_selection_destination("/repo/", "/repo"),
            WorkspaceDestination::Main
        );
        assert_eq!(
            workspace_selection_destination("c:\\repo\\", "C:\\repo"),
            WorkspaceDestination::Main
        );
        assert_eq!(
            workspace_selection_destination("create", "/repo"),
            WorkspaceDestination::Create
        );
        assert_eq!(
            workspace_selection_destination("/workspaces/feature", "/repo"),
            WorkspaceDestination::Create
        );
    }

    #[test]
    fn groups_and_filters_workspace_inventory_by_project() {
        let inventory = workspace_inventory(&[
            TestProject {
                id: "a".to_owned(),
                worktree: "/a".to_owned(),
                sandboxes: vec!["/a".to_owned(), "/a/one".to_owned(), "/a/two".to_owned()],
                worktrees: vec![
                    WorktreeDirectory {
                        directory: "/a".to_owned(),
                        strategy: None,
                    },
                    WorktreeDirectory {
                        directory: "/a/one".to_owned(),
                        strategy: Some("git".to_owned()),
                    },
                    WorktreeDirectory {
                        directory: "/a/two".to_owned(),
                        strategy: Some("git".to_owned()),
                    },
                ],
            },
            TestProject {
                id: "b".to_owned(),
                worktree: "/b".to_owned(),
                sandboxes: vec!["/b/one".to_owned()],
                worktrees: vec![WorktreeDirectory {
                    directory: "/b/one".to_owned(),
                    strategy: Some("git".to_owned()),
                }],
            },
        ]);

        let pairs: Vec<(&str, &str)> = inventory
            .iter()
            .map(|item| (item.project.id.as_str(), item.directory.as_str()))
            .collect();
        assert_eq!(
            pairs,
            vec![("a", "/a/one"), ("a", "/a/two"), ("b", "/b/one")]
        );
        let filtered_a: Vec<String> = filter_workspace_inventory(&inventory, "a")
            .into_iter()
            .map(|item| item.directory)
            .collect();
        assert_eq!(filtered_a, vec!["/a/one", "/a/two"]);
        assert_eq!(filter_workspace_inventory(&inventory, "all"), inventory);
    }

    #[test]
    fn reports_every_workspace_deletion_condition() {
        assert_eq!(
            inspect_workspace_deletion(InspectWorkspaceDeletionInput {
                workspace: "/workspace",
                active_directory: Some("/workspace/app"),
                sessions: &[],
                status: WorkspaceStatus::Dirty,
            }),
            WorkspaceDeleteInspection {
                active: true,
                linked: false,
                dirty: true,
            }
        );
        assert_eq!(
            inspect_workspace_deletion(InspectWorkspaceDeletionInput {
                workspace: "/workspace",
                active_directory: None,
                sessions: &[make_session("s1", "/workspace/packages/app", 1, None)],
                status: WorkspaceStatus::Dirty,
            }),
            WorkspaceDeleteInspection {
                active: false,
                linked: true,
                dirty: true,
            }
        );
        assert_eq!(
            inspect_workspace_deletion(InspectWorkspaceDeletionInput {
                workspace: "/workspace",
                active_directory: None,
                sessions: &[],
                status: WorkspaceStatus::Dirty,
            }),
            WorkspaceDeleteInspection {
                active: false,
                linked: false,
                dirty: true,
            }
        );
        assert_eq!(
            inspect_workspace_deletion(InspectWorkspaceDeletionInput {
                workspace: "/workspace",
                active_directory: None,
                sessions: &[],
                status: WorkspaceStatus::Clean,
            }),
            WorkspaceDeleteInspection {
                active: false,
                linked: false,
                dirty: false,
            }
        );
        assert_eq!(
            inspect_workspace_deletion(InspectWorkspaceDeletionInput {
                workspace: "/workspace",
                active_directory: None,
                sessions: &[make_session("s2", "/workspace", 1, Some(2))],
                status: WorkspaceStatus::Clean,
            }),
            WorkspaceDeleteInspection {
                active: false,
                linked: false,
                dirty: false,
            }
        );
    }

    #[test]
    fn groups_nested_non_archived_workspace_sessions_by_latest_activity() {
        let sessions = sessions_for_workspace(
            &[
                make_session("old", "/workspace", 2, None),
                make_session("nested", "/workspace/packages/app", 3, None),
                make_session("archived", "/workspace", 4, Some(5)),
                make_session("other", "/other", 6, None),
            ],
            "/workspace",
        );
        let ids: Vec<&str> = sessions.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, vec!["nested", "old"]);
    }

    #[test]
    fn merges_workspace_placement_by_freshness_with_authoritative_server_ties() {
        assert_eq!(
            merge_workspace_session_inventory(
                &[make_session("session", "/destination", 3, None)],
                &[make_session("session", "/source", 2, None)]
            )[0]
            .location
            .directory
            .as_str(),
            "/destination"
        );
        assert_eq!(
            merge_workspace_session_inventory(
                &[make_session("session", "/destination", 3, None)],
                &[make_session("session", "/source", 3, None)]
            )[0]
            .location
            .directory
            .as_str(),
            "/destination"
        );
        assert_eq!(
            merge_workspace_session_inventory(
                &[make_session("session", "/destination", 2, None)],
                &[make_session("session", "/source", 3, None)]
            )[0]
            .location
            .directory
            .as_str(),
            "/source"
        );
    }
}
