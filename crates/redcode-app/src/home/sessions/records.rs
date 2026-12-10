//! 1:1 port of `packages/app/src/home/sessions/records.ts`.

use crate::schema::session;
use crate::shell::layout::helpers::compare_session_time;
use crate::ui::data_display::project_avatar::data::display_name;
use crate::util::path::get_filename;
use crate::workspaces::path_key::path_key;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalProject {
    pub id: Option<String>,
    pub name: Option<String>,
    pub worktree: String,
    pub sandboxes: Vec<String>,
    pub expanded: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HomeSessionRecord {
    pub session: session::Info,
    pub project: LocalProject,
    pub project_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeSessionLocation {
    pub worktree: String,
    pub branch: Option<String>,
}

pub fn home_session_location(directory: &str, branch: Option<&str>) -> HomeSessionLocation {
    let filename = get_filename(Some(directory));
    HomeSessionLocation {
        worktree: if filename.is_empty() {
            directory.to_owned()
        } else {
            filename
        },
        branch: branch.map(str::to_owned),
    }
}

pub trait HomeProjectLike {
    fn id(&self) -> Option<&str>;
    fn worktree(&self) -> &str;
    fn sandboxes(&self) -> &[String] {
        &[]
    }
}

impl HomeProjectLike for LocalProject {
    fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }
    fn worktree(&self) -> &str {
        &self.worktree
    }
    fn sandboxes(&self) -> &[String] {
        &self.sandboxes
    }
}

/// Worktree inventories load on demand, so a worktree session may not match any directory yet;
/// the session's project ID still identifies its added project.
pub fn home_project_for_session<'a, T: HomeProjectLike>(
    session: &session::Info,
    projects: &'a [T],
) -> Option<&'a T> {
    let directory = path_key(session.location.directory.as_str());
    projects
        .iter()
        .find(|item| {
            path_key(item.worktree()) == directory
                || item
                    .sandboxes()
                    .iter()
                    .any(|sandbox| path_key(sandbox) == directory)
        })
        .or_else(|| {
            projects
                .iter()
                .find(|item| item.id() == Some(session.project_id.0.as_str()))
        })
}

pub struct BuildHomeSessionRecordsInput<'a, F> {
    pub sessions: &'a [session::Info],
    pub project_directories: Option<&'a [String]>,
    pub projects: &'a [LocalProject],
    pub resolve_project: Option<F>,
}

pub fn build_home_session_records<F>(
    input: BuildHomeSessionRecordsInput<'_, F>,
) -> Vec<HomeSessionRecord>
where
    F: Fn(&session::Info) -> Option<LocalProject>,
{
    let directories: Option<HashSet<String>> = input
        .project_directories
        .map(|dirs| dirs.iter().map(|d| path_key(d)).collect());

    let mut order: Vec<String> = Vec::new();
    let mut deduped: HashMap<String, session::Info> = HashMap::new();
    for s in input.sessions {
        if let Some(ref dirs) = directories
            && !dirs.contains(&path_key(s.location.directory.as_str()))
        {
            continue;
        }
        let id = s.id.as_str().to_owned();
        if !deduped.contains_key(&id) {
            order.push(id.clone());
        }
        deduped.insert(id, s.clone());
    }

    let mut sessions: Vec<session::Info> = order
        .into_iter()
        .filter_map(|id| deduped.remove(&id))
        .collect();
    sessions.sort_by(compare_session_time);

    sessions
        .into_iter()
        .map(|s| {
            let project = input
                .resolve_project
                .as_ref()
                .and_then(|f| f(&s))
                .or_else(|| home_project_for_session(&s, input.projects).cloned())
                .unwrap_or_else(|| LocalProject {
                    id: Some(s.project_id.0.clone()),
                    name: None,
                    worktree: s.location.directory.0.clone(),
                    sandboxes: vec![],
                    expanded: false,
                });
            let project_name = display_name(project.name.as_deref(), &project.worktree);
            HomeSessionRecord {
                session: s,
                project,
                project_name,
            }
        })
        .collect()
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

    fn test_session_id(id: &str) -> SessionID {
        serde_json::from_value(serde_json::Value::String(id.to_owned())).unwrap()
    }

    fn make_session(id: &str, directory: &str, project_id: &str, updated: i64) -> session::Info {
        session::Info {
            id: test_session_id(id),
            parent_id: None,
            fork: None,
            project_id: project::ID::new(project_id),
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
                archived: None,
            },
            title: Some(id.to_owned()),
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

    type NoResolver = fn(&session::Info) -> Option<LocalProject>;

    #[test]
    fn includes_sessions_outside_added_projects_when_unfiltered() {
        let opened = LocalProject {
            id: Some("project-a".to_owned()),
            name: None,
            worktree: "/repo/a".to_owned(),
            sandboxes: vec![],
            expanded: true,
        };
        let sessions = vec![
            make_session("a", "/repo/a", "project-a", 1),
            make_session("b", "/repo/b", "project-b", 1),
        ];
        let records = build_home_session_records::<NoResolver>(BuildHomeSessionRecordsInput {
            sessions: &sessions,
            project_directories: None,
            projects: &[opened],
            resolve_project: None,
        });
        let ids: Vec<&str> = records.iter().map(|r| r.session.id.as_str()).collect();
        assert_eq!(ids, vec!["a", "b"]);
        assert_eq!(records[1].project.id.as_deref(), Some("project-b"));
        assert_eq!(records[1].project.worktree, "/repo/b");
        assert!(!records[1].project.expanded);
    }

    #[test]
    fn filters_sessions_when_project_is_selected() {
        let opened = LocalProject {
            id: Some("project-a".to_owned()),
            name: None,
            worktree: "/repo/a".to_owned(),
            sandboxes: vec![],
            expanded: true,
        };
        let sessions = vec![
            make_session("a", "/repo/a", "project-a", 1),
            make_session("b", "/repo/b", "project-b", 1),
        ];
        let selected = vec!["/repo/a".to_owned()];
        let records = build_home_session_records::<NoResolver>(BuildHomeSessionRecordsInput {
            sessions: &sessions,
            project_directories: Some(&selected),
            projects: &[opened],
            resolve_project: None,
        });
        let ids: Vec<&str> = records.iter().map(|r| r.session.id.as_str()).collect();
        assert_eq!(ids, vec!["a"]);
    }

    #[test]
    fn labels_worktree_session_with_its_project_before_inventory_loaded() {
        let opened = LocalProject {
            id: Some("project-a".to_owned()),
            name: Some("Project A".to_owned()),
            worktree: "/repo/a".to_owned(),
            sandboxes: vec![],
            expanded: true,
        };
        let sessions = vec![make_session(
            "w",
            "/repo/a/.worktrees/feature",
            "project-a",
            1,
        )];
        let records = build_home_session_records::<NoResolver>(BuildHomeSessionRecordsInput {
            sessions: &sessions,
            project_directories: None,
            projects: &[opened],
            resolve_project: None,
        });
        assert_eq!(records[0].project.id.as_deref(), Some("project-a"));
        assert_eq!(records[0].project.worktree, "/repo/a");
        assert_eq!(records[0].project_name, "Project A");
    }

    #[test]
    fn prefers_added_project_whose_directory_matches_over_sibling_with_same_id() {
        let opened = LocalProject {
            id: Some("project-a".to_owned()),
            name: None,
            worktree: "/repo/a".to_owned(),
            sandboxes: vec![],
            expanded: true,
        };
        let nested = LocalProject {
            id: Some("project-a".to_owned()),
            name: None,
            worktree: "/repo/a/packages/app".to_owned(),
            sandboxes: vec![],
            expanded: true,
        };
        let sessions = vec![make_session("n", "/repo/a/packages/app", "project-a", 1)];
        let records = build_home_session_records::<NoResolver>(BuildHomeSessionRecordsInput {
            sessions: &sessions,
            project_directories: None,
            projects: &[opened, nested],
            resolve_project: None,
        });
        assert_eq!(records[0].project.worktree, "/repo/a/packages/app");
    }

    #[test]
    fn orders_by_update_time_and_uses_id_to_break_equal_timestamps() {
        let opened = LocalProject {
            id: Some("project-a".to_owned()),
            name: None,
            worktree: "/repo/a".to_owned(),
            sandboxes: vec![],
            expanded: true,
        };
        let sessions = vec![
            make_session("ses_z", "/repo/a", "project-a", 2),
            make_session("ses_old", "/repo/a", "project-a", 1),
            make_session("ses_a", "/repo/a", "project-a", 2),
        ];
        let records = build_home_session_records::<NoResolver>(BuildHomeSessionRecordsInput {
            sessions: &sessions,
            project_directories: None,
            projects: &[opened],
            resolve_project: None,
        });
        let ids: Vec<&str> = records.iter().map(|r| r.session.id.as_str()).collect();
        assert_eq!(ids, vec!["ses_a", "ses_z", "ses_old"]);
    }

    #[test]
    fn home_session_location_returns_worktree_directory_name_and_branch() {
        assert_eq!(
            home_session_location("/repo/.worktrees/crisp-cactus", Some("feature/home")),
            HomeSessionLocation {
                worktree: "crisp-cactus".to_owned(),
                branch: Some("feature/home".to_owned()),
            }
        );
        assert_eq!(
            home_session_location("/repo/.worktrees/crisp-cactus", None),
            HomeSessionLocation {
                worktree: "crisp-cactus".to_owned(),
                branch: None,
            }
        );
    }
}
