//! 1:1 port of `packages/app/src/shell/layout/helpers.ts`.

use crate::runtime::server::persistence::ServerKey;
use crate::schema::session;
use crate::ui::data_display::project_avatar::data::display_name;
use crate::workspaces::path_key::path_key;
use crate::workspaces::paths::{WorkspaceProject, is_project_directory};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Ordering;

pub fn compare_session_time(a: &session::Info, b: &session::Info) -> Ordering {
    let updated = b.time.updated.0.cmp(&a.time.updated.0);
    if updated != Ordering::Equal {
        return updated;
    }
    a.id.as_str().cmp(b.id.as_str())
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectIcon {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#override: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomeProjectSelection {
    pub server: ServerKey,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
}

pub fn toggle_home_project_selection(
    current: Option<&HomeProjectSelection>,
    server: ServerKey,
    directory: &str,
) -> HomeProjectSelection {
    if let Some(curr) = current
        && curr.server == server
        && curr.directory.as_deref() == Some(directory)
    {
        return HomeProjectSelection {
            server,
            directory: None,
        };
    }
    HomeProjectSelection {
        server,
        directory: Some(directory.to_owned()),
    }
}

pub fn close_home_project<F>(
    selected: Option<HomeProjectSelection>,
    server: ServerKey,
    mut close: F,
    directory: &str,
) -> Option<HomeProjectSelection>
where
    F: FnMut(&str),
{
    close(directory);
    if let Some(ref curr) = selected
        && curr.server == server
        && curr.directory.as_deref() == Some(directory)
    {
        return Some(HomeProjectSelection {
            server,
            directory: None,
        });
    }
    selected
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HomeProjectDialogResult {
    None,
    Single(String),
    Multiple(Vec<String>),
}

pub fn home_project_directories(result: HomeProjectDialogResult) -> Vec<String> {
    match result {
        HomeProjectDialogResult::None => vec![],
        HomeProjectDialogResult::Single(dir) => {
            if dir.is_empty() {
                vec![]
            } else {
                vec![dir]
            }
        }
        HomeProjectDialogResult::Multiple(dirs) => dirs,
    }
}

pub trait SessionProjectLike: WorkspaceProject {
    fn id(&self) -> Option<&str>;
    fn name(&self) -> Option<&str> {
        None
    }
    fn icon(&self) -> Option<&ProjectIcon> {
        None
    }
}

pub fn project_for_session<'a, T: SessionProjectLike>(
    session: &session::Info,
    projects: &'a [T],
) -> Option<&'a T> {
    let matching: Vec<&T> = projects
        .iter()
        .filter(|project| project.id() == Some(session.project_id.0.as_str()))
        .collect();

    if matching.len() == 1 {
        return Some(matching[0]);
    }

    let directory = path_key(session.location.directory.as_str());

    if matching.len() > 1 {
        let exact = matching
            .iter()
            .copied()
            .find(|project| path_key(project.worktree()) == directory)
            .or_else(|| {
                matching.iter().copied().find(|project| {
                    project
                        .sandboxes()
                        .iter()
                        .any(|sandbox| path_key(sandbox) == directory)
                })
            });
        if let Some(exact) = exact {
            return Some(exact);
        }

        let mut containing: Vec<&T> = matching
            .iter()
            .copied()
            .filter(|project| is_project_directory(Some(*project), session.location.directory.as_str()))
            .collect();
        containing.sort_by_key(|a| std::cmp::Reverse(a.worktree().len()));
        return containing
            .into_iter()
            .next()
            .or_else(|| matching.last().copied());
    }

    let exact = projects
        .iter()
        .find(|project| path_key(project.worktree()) == directory)
        .or_else(|| {
            projects.iter().find(|project| {
                project
                    .sandboxes()
                    .iter()
                    .any(|sandbox| path_key(sandbox) == directory)
            })
        });
    if let Some(exact) = exact {
        return Some(exact);
    }

    let mut containing: Vec<&T> = projects
        .iter()
        .filter(|project| is_project_directory(Some(*project), session.location.directory.as_str()))
        .collect();
    containing.sort_by_key(|a| std::cmp::Reverse(a.worktree().len()));
    containing.into_iter().next()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResolvedProject<'a, T, U> {
    Opened(&'a T),
    Stored(&'a U),
}

pub fn resolve_project_for_session<'a, T: SessionProjectLike, U: SessionProjectLike>(
    session: &session::Info,
    opened: &'a [T],
    stored: &'a [U],
) -> Option<ResolvedProject<'a, T, U>> {
    let current = project_for_session(session, opened);

    if let Some(curr) = current
        && curr.id() == Some(session.project_id.0.as_str())
    {
        let target_dir = path_key(session.location.directory.as_str());
        let unresolved = opened
            .iter()
            .find(|project| project.id().is_none() && path_key(project.worktree()) == target_dir);
        let Some(unresolved) = unresolved else {
            return Some(ResolvedProject::Opened(curr));
        };
        let canonical = project_for_session(session, stored);
        if let Some(canonical) = canonical
            && canonical.id() == Some(session.project_id.0.as_str())
            && path_key(canonical.worktree()) == path_key(unresolved.worktree())
        {
            return Some(ResolvedProject::Opened(unresolved));
        }
        return Some(ResolvedProject::Opened(curr));
    }

    let synced = project_for_session(session, stored);
    if synced.and_then(SessionProjectLike::id) != Some(session.project_id.0.as_str()) {
        return current
            .map(ResolvedProject::Opened)
            .or_else(|| synced.map(ResolvedProject::Stored));
    }

    if let Some(curr) = current
        && curr.id().is_none()
        && path_key(curr.worktree()) == path_key(session.location.directory.as_str())
    {
        return Some(ResolvedProject::Opened(curr));
    }

    synced.map(ResolvedProject::Stored)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedSessionDetailsProject {
    pub id: Option<String>,
    pub worktree: String,
    pub name: Option<String>,
    pub icon: Option<ProjectIcon>,
    pub sandboxes: Vec<String>,
}

pub fn resolve_session_details_project<T: SessionProjectLike, U: SessionProjectLike>(
    session: &session::Info,
    opened: &[T],
    stored: &[U],
) -> Option<ResolvedSessionDetailsProject> {
    let metadata = project_for_session(session, stored)?;
    let appearance = resolve_project_for_session(session, opened, stored);

    let (name, icon) = match appearance {
        Some(ResolvedProject::Opened(app)) => (
            Some(display_name(app.name(), app.worktree())),
            app.icon().cloned(),
        ),
        Some(ResolvedProject::Stored(app)) if !std::ptr::eq(app, metadata) => (
            Some(display_name(app.name(), app.worktree())),
            app.icon().cloned(),
        ),
        _ => (metadata.name().map(str::to_owned), metadata.icon().cloned()),
    };

    Some(ResolvedSessionDetailsProject {
        id: metadata.id().map(str::to_owned),
        worktree: metadata.worktree().to_owned(),
        name,
        icon,
        sandboxes: metadata.sandboxes().to_vec(),
    })
}

pub fn error_message(err: &Value, fallback: &str) -> String {
    if let Some(message) = err
        .get("data")
        .and_then(|d| d.get("message"))
        .and_then(Value::as_str)
        && !message.is_empty()
    {
        return message.to_owned();
    }
    if let Some(message) = err.get("message").and_then(Value::as_str)
        && !message.is_empty()
    {
        return message.to_owned();
    }
    fallback.to_owned()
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
    use crate::workspaces::paths::WorktreeDirectory;
    use serde_json::json;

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

    impl SessionProjectLike for TestProject {
        fn id(&self) -> Option<&str> {
            Some(&self.id)
        }
    }

    fn make_session(id: &str, directory: &str) -> session::Info {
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
                created: DateTimeUtcFromMillis(0),
                updated: DateTimeUtcFromMillis(0),
                idle: None,
                viewed: None,
                archived: None,
            },
            title: Some(String::new()),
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
    fn keeps_enriched_project_for_nested_workspace_session() {
        let matching_id = TestProject {
            id: "project".to_owned(),
            worktree: "/repo".to_owned(),
            sandboxes: vec!["/workspaces/feature".to_owned()],
            worktrees: vec![
                WorktreeDirectory {
                    directory: "/repo".to_owned(),
                    strategy: None,
                },
                WorktreeDirectory {
                    directory: "/workspaces/feature".to_owned(),
                    strategy: Some("git".to_owned()),
                },
            ],
        };
        let stale_id = TestProject {
            id: "updated".to_owned(),
            worktree: "/repo".to_owned(),
            sandboxes: vec!["/workspaces/feature".to_owned()],
            worktrees: vec![],
        };

        let s = make_session("feature", "/workspaces/feature/packages/app");
        assert_eq!(project_for_session(&s, std::slice::from_ref(&matching_id)), Some(&matching_id));
        assert_eq!(project_for_session(&s, std::slice::from_ref(&stale_id)), Some(&stale_id));
    }

    #[test]
    fn scopes_home_project_selection_by_server() {
        let debian = ServerKey::make("https://debian.example");
        let windows = ServerKey::make("https://windows.example");
        assert_eq!(
            toggle_home_project_selection(None, debian.clone(), "/home/luke/repos/amazon"),
            HomeProjectSelection {
                server: debian.clone(),
                directory: Some("/home/luke/repos/amazon".to_owned()),
            }
        );
        assert_eq!(
            toggle_home_project_selection(
                Some(&HomeProjectSelection {
                    server: windows,
                    directory: Some("/home/luke/repos/amazon".to_owned()),
                }),
                debian.clone(),
                "/home/luke/repos/amazon",
            ),
            HomeProjectSelection {
                server: debian.clone(),
                directory: Some("/home/luke/repos/amazon".to_owned()),
            }
        );
        assert_eq!(
            toggle_home_project_selection(
                Some(&HomeProjectSelection {
                    server: debian.clone(),
                    directory: Some("/home/luke/repos/amazon".to_owned()),
                }),
                debian.clone(),
                "/home/luke/repos/amazon",
            ),
            HomeProjectSelection {
                server: debian,
                directory: None,
            }
        );
    }

    #[test]
    fn closes_home_project_through_its_server_context() {
        let debian = ServerKey::make("https://debian.example");
        let windows = ServerKey::make("https://windows.example");
        let mut closed = Vec::new();
        assert_eq!(
            close_home_project(
                Some(HomeProjectSelection {
                    server: windows.clone(),
                    directory: Some("/shared".to_owned()),
                }),
                debian.clone(),
                |dir| closed.push(dir.to_owned()),
                "/shared",
            ),
            Some(HomeProjectSelection {
                server: windows,
                directory: Some("/shared".to_owned()),
            })
        );
        assert_eq!(closed, vec!["/shared"]);
        assert_eq!(
            close_home_project(
                Some(HomeProjectSelection {
                    server: debian.clone(),
                    directory: Some("/shared".to_owned()),
                }),
                debian.clone(),
                |dir| closed.push(dir.to_owned()),
                "/shared",
            ),
            Some(HomeProjectSelection {
                server: debian,
                directory: None,
            })
        );
    }

    #[test]
    fn extracts_api_error_message_and_fallback() {
        assert_eq!(
            error_message(&json!({ "data": { "message": "boom" } }), "fallback"),
            "boom"
        );
        assert_eq!(
            error_message(&json!({ "message": "broken" }), "fallback"),
            "broken"
        );
        assert_eq!(error_message(&json!("unknown"), "fallback"), "fallback");
    }
}
