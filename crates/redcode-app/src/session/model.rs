//! Types-first stub for `packages/app/src/session/model.ts`.
//!
//! Exports `SessionModel` and its pure domain helper functions so downstream
//! session/timeline/extension modules can depend on the contract before the full
//! reactive model port lands.

use crate::runtime::server::scope::SessionStateKey;
use crate::schema::{project, session, session_message};
use crate::session::session_layout::SessionRouteParams;
use crate::session::session_ownership::SessionOwnership;
use crate::shell::layout::helpers::{SessionProjectLike, project_for_session};
use crate::util::path::contains_directory;
use crate::workspaces::paths::{
    WorktreeDirectory, WorkspaceProject, is_project_directory, is_workspace_directory,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum SessionStatus {
    #[default]
    Idle,
    Busy,
}

/// Raw server project metadata shaped with `worktree` and `worktrees` matching `sessionProject`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionProject {
    pub info: project::Info,
    pub worktree: String,
    pub worktrees: Vec<WorktreeDirectory>,
}

impl WorkspaceProject for SessionProject {
    fn worktree(&self) -> &str {
        &self.worktree
    }

    fn sandboxes(&self) -> &[String] {
        &self.info.sandboxes
    }

    fn worktrees(&self) -> &[WorktreeDirectory] {
        &self.worktrees
    }
}

impl SessionProjectLike for SessionProject {
    fn id(&self) -> Option<&str> {
        Some(self.info.id.as_str())
    }

    fn name(&self) -> Option<&str> {
        self.info.name.as_deref()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionWorkspaceModel {
    pub directory: String,
    pub current: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionIdentityModel {
    pub params: SessionRouteParams,
    pub session_id: Option<String>,
    pub session_key: SessionStateKey,
    pub workspace_key: SessionStateKey,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionDataModel {
    pub info: Option<session::Info>,
    pub parent: Option<session::Info>,
    pub parent_id: Option<String>,
    pub is_child: bool,
    pub status: SessionStatus,
    pub working: bool,
    pub revert_message_id: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionHistoryModel {
    pub messages: Vec<session_message::Info>,
    pub user_messages: Vec<session_message::User>,
    pub visible_user_messages: Vec<session_message::User>,
    pub last_user_message: Option<session_message::User>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionLayoutModel {
    pub tab_key: Option<String>,
    pub session_key: SessionStateKey,
}

/// Headless contract matching `SessionModel` (`ReturnType<typeof useSessionModel>`).
#[derive(Clone)]
pub struct SessionModel {
    pub project: Option<SessionProject>,
    pub is_desktop: bool,
    pub workspace: SessionWorkspaceModel,
    pub identity: SessionIdentityModel,
    pub data: SessionDataModel,
    pub history: SessionHistoryModel,
    pub layout: SessionLayoutModel,
    pub ownership: SessionOwnership,
}

/// A session's project from raw server metadata: its project id's, else the project whose root
/// contains `directory`. Global sync's enriched project replaces it once listed.
pub fn session_project(
    projects: &[project::Info],
    info: Option<&session::Info>,
    directory: &str,
) -> Option<SessionProject> {
    let value = match info.filter(|session_info| !session_info.project_id.as_str().is_empty()) {
        Some(session_info) => projects
            .iter()
            .find(|item| item.id == session_info.project_id),
        None => projects
            .iter()
            .find(|item| contains_directory(item.canonical.as_str(), directory)),
    }?;

    Some(SessionProject {
        worktree: value.canonical.as_str().to_owned(),
        worktrees: Vec::new(),
        info: value.clone(),
    })
}

/// The session runs in a worktree or sandbox of its project rather than the project root.
pub fn session_in_workspace<P: SessionProjectLike>(
    projects: &[P],
    info: Option<&session::Info>,
    fallback: &str,
) -> bool {
    let directory = info
        .map(|item| item.location.directory.as_str())
        .unwrap_or(fallback);
    let value = match info {
        Some(item) => project_for_session(item, projects),
        None => projects
            .iter()
            .find(|item| is_project_directory(Some(*item), directory)),
    };

    is_workspace_directory(value, directory)
}
