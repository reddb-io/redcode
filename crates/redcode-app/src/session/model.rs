//! 1:1 port of `packages/app/src/session/model.ts`.

use crate::runtime::server::persistence::ServerKey;
use crate::runtime::server::scope::SessionStateKey;
use crate::schema::{project, session, session_message};
use crate::session::session_domain::{
    select_session_user_messages, select_visible_session_user_messages,
};
use crate::session::session_layout::{
    SessionLayoutContext, SessionLayoutTabs, SessionLayoutView, SessionRouteParams,
};
use crate::session::session_ownership::{SessionOwnership, create_session_ownership};
use crate::shell::layout::helpers::{SessionProjectLike, project_for_session};
use crate::shell::tabs::tabs::Tab;
use crate::util::path::contains_directory;
use crate::workspaces::paths::{
    WorktreeDirectory, WorkspaceProject, is_project_directory, is_workspace_directory,
};
use serde::{Deserialize, Serialize};

/// Desktop viewport breakpoint matching `createMediaQuery("(min-width: 768px)")`.
pub const DESKTOP_MIN_WIDTH_PX: f64 = 768.0;

pub fn is_desktop_viewport(width_px: f64) -> bool {
    width_px >= DESKTOP_MIN_WIDTH_PX
}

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

#[derive(Clone)]
pub struct SessionLayoutModel {
    pub tabs: Option<SessionLayoutTabs>,
    pub view: Option<SessionLayoutView>,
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

/// Data source surface needed to construct a [`SessionModel`] via [`use_session_model`].
pub trait SessionModelDataSource {
    fn session_get(&self, id: &str) -> Option<session::Info>;
    fn session_is_running(&self, id: &str) -> bool;
    fn session_messages(&self, id: &str) -> Vec<session_message::Info>;
    fn raw_projects(&self) -> Vec<project::Info>;
}

/// Inputs required to derive a [`SessionModel`] mirroring `useSessionModel()`.
pub struct SessionModelInput<'a, D: SessionModelDataSource, P: SessionProjectLike> {
    pub data: &'a D,
    pub server_key: &'a ServerKey,
    pub synced_projects: &'a [P],
    pub shell_tabs: &'a [Tab],
    pub layout: &'a SessionLayoutContext,
    pub location_directory: &'a str,
    pub viewport_width: f64,
}

/// Resolves the parent session ID from session metadata first, falling back to the
/// matching shell session tab's `routeParentId ?? sessionId` while child metadata loads.
pub fn resolve_parent_id(
    info: Option<&session::Info>,
    session_id: Option<&str>,
    server_key: &ServerKey,
    shell_tabs: &[Tab],
) -> Option<String> {
    if let Some(parent) = info
        .and_then(|s| s.parent_id.as_ref())
        .map(|p| p.as_str())
        .filter(|s| !s.is_empty())
    {
        return Some(parent.to_owned());
    }

    let id = session_id.filter(|s| !s.is_empty())?;
    let tab = shell_tabs.iter().find_map(|item| match item {
        Tab::Session(tab)
            if &tab.server == server_key && tab.route_session_id.as_deref() == Some(id) =>
        {
            Some(tab)
        }
        _ => None,
    })?;

    Some(
        tab.route_parent_id
            .clone()
            .unwrap_or_else(|| tab.session_id.clone()),
    )
}

/// Constructs a complete [`SessionModel`] mirroring `useSessionModel` in `model.ts`.
pub fn use_session_model<D, P>(input: SessionModelInput<'_, D, P>) -> SessionModel
where
    D: SessionModelDataSource,
    P: SessionProjectLike,
{
    let session_id = input
        .layout
        .params
        .id
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let info = session_id
        .as_deref()
        .and_then(|id| input.data.session_get(id));

    let parent_id = resolve_parent_id(
        info.as_ref(),
        session_id.as_deref(),
        input.server_key,
        input.shell_tabs,
    );
    let parent = parent_id
        .as_deref()
        .and_then(|id| input.data.session_get(id));

    let working = session_id
        .as_deref()
        .is_some_and(|id| input.data.session_is_running(id));
    let status = if working {
        SessionStatus::Busy
    } else {
        SessionStatus::Idle
    };

    let messages = session_id
        .as_deref()
        .map(|id| input.data.session_messages(id))
        .unwrap_or_default();

    let user_refs = select_session_user_messages(&messages);
    let revert_message_id = info
        .as_ref()
        .and_then(|item| item.revert.as_ref())
        .map(|rev| rev.message_id.as_str().to_owned());
    let visible_refs =
        select_visible_session_user_messages(&user_refs, revert_message_id.as_deref());

    let user_messages: Vec<session_message::User> =
        user_refs.into_iter().cloned().collect();
    let visible_user_messages: Vec<session_message::User> =
        visible_refs.into_iter().cloned().collect();
    let last_user_message = visible_user_messages.last().cloned();

    let raw_projects = input.data.raw_projects();
    let project = session_project(&raw_projects, info.as_ref(), input.location_directory);

    let directory = info
        .as_ref()
        .map(|item| item.location.directory.as_str().to_owned())
        .unwrap_or_else(|| input.location_directory.to_owned());
    let current = session_in_workspace(
        input.synced_projects,
        info.as_ref(),
        input.location_directory,
    );

    let session_key_str = input.layout.session_key.as_str().to_owned();
    let ownership = create_session_ownership(move || session_key_str.clone());

    SessionModel {
        project,
        is_desktop: is_desktop_viewport(input.viewport_width),
        workspace: SessionWorkspaceModel { directory, current },
        identity: SessionIdentityModel {
            params: input.layout.params.clone(),
            session_id,
            session_key: input.layout.session_key.clone(),
            workspace_key: input.layout.workspace_key.clone(),
        },
        data: SessionDataModel {
            info,
            parent,
            is_child: parent_id.is_some(),
            parent_id,
            status,
            working,
            revert_message_id,
        },
        history: SessionHistoryModel {
            messages,
            user_messages,
            visible_user_messages,
            last_user_message,
        },
        layout: SessionLayoutModel {
            tabs: Some(input.layout.tabs()),
            view: Some(input.layout.view()),
            tab_key: input.layout.tab_key(),
            session_key: input.layout.session_key.clone(),
        },
        ownership,
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase};
    use crate::runtime::server::registry::{ServerConnection, ServerConnectionAny};
    use crate::runtime::server::scope::ServerScope;
    use crate::schema::location;
    use crate::schema::money::USD;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session_id::SessionID;
    use crate::schema::session_revert::Revert;
    use crate::schema::token_usage;
    use crate::session::session_layout::{SessionLayoutInput, use_session_layout};
    use crate::shell::state::layout::{LayoutController, initial_layout};
    use crate::shell::tabs::schema::Session as SessionTab;
    use crate::shell::tabs::tabs::TabsController;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    fn sid(id: &str) -> SessionID {
        serde_json::from_value(serde_json::Value::String(id.to_owned())).unwrap()
    }

    fn make_raw_project(id: &str, canonical: &str, sandboxes: &[&str]) -> project::Info {
        project::Info {
            id: project::ID::new(id),
            canonical: AbsolutePath::new(canonical),
            vcs: Some(project::Vcs::parse("git").unwrap()),
            name: Some(id.to_owned()),
            icon: None,
            commands: None,
            time: project::Time::default(),
            sandboxes: sandboxes.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    fn make_session(
        id: &str,
        parent: Option<&str>,
        project_id: &str,
        directory: &str,
        revert_message: Option<&str>,
    ) -> session::Info {
        session::Info {
            id: sid(id),
            parent_id: parent.map(sid),
            fork: None,
            project_id: project::ID::new(project_id),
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
            title: None,
            share: None,
            location: location::Ref {
                directory: AbsolutePath::new(directory),
                workspace_id: None,
            },
            subpath: None,
            metadata: None,
            permissions: None,
            revert: revert_message.map(|msg| Revert {
                message_id: session_message::ID::make(msg),
                part_id: None,
                snapshot: None,
                files: None,
            }),
        }
    }

    fn user_msg(id: &str) -> session_message::Info {
        session_message::Info::User(session_message::User {
            id: session_message::ID::make(id),
            metadata: None,
            time: session_message::CreatedTime {
                created: DateTimeUtcFromMillis(0),
            },
            text: id.to_owned(),
            files: None,
            agents: None,
            skills: None,
        })
    }

    #[derive(Default)]
    struct StubData {
        sessions: HashMap<String, session::Info>,
        running: HashMap<String, bool>,
        messages: HashMap<String, Vec<session_message::Info>>,
        projects: Vec<project::Info>,
    }

    impl SessionModelDataSource for StubData {
        fn session_get(&self, id: &str) -> Option<session::Info> {
            self.sessions.get(id).cloned()
        }

        fn session_is_running(&self, id: &str) -> bool {
            self.running.get(id).copied().unwrap_or(false)
        }

        fn session_messages(&self, id: &str) -> Vec<session_message::Info> {
            self.messages.get(id).cloned().unwrap_or_default()
        }

        fn raw_projects(&self) -> Vec<project::Info> {
            self.projects.clone()
        }
    }

    #[derive(Clone)]
    struct EnrichedProject {
        id: String,
        worktree: String,
        sandboxes: Vec<String>,
    }

    impl WorkspaceProject for EnrichedProject {
        fn worktree(&self) -> &str {
            &self.worktree
        }
        fn sandboxes(&self) -> &[String] {
            &self.sandboxes
        }
    }

    impl SessionProjectLike for EnrichedProject {
        fn id(&self) -> Option<&str> {
            Some(&self.id)
        }
    }

    #[test]
    fn session_project_prefers_project_id_and_falls_back_to_containing_directory() {
        let projects = vec![
            make_raw_project("prj_a", "/repo/a", &[]),
            make_raw_project("prj_b", "/repo/b", &[]),
        ];

        let info = make_session("ses_1", None, "prj_b", "/repo/a/sub", None);
        let by_id = session_project(&projects, Some(&info), "/repo/a/sub").unwrap();
        assert_eq!(by_id.info.id.as_str(), "prj_b");
        assert_eq!(by_id.worktree, "/repo/b");
        assert!(by_id.worktrees.is_empty());

        let by_dir = session_project(&projects, None, "/repo/a/nested").unwrap();
        assert_eq!(by_dir.info.id.as_str(), "prj_a");

        assert!(session_project(&projects, None, "/unrelated").is_none());
    }

    #[test]
    fn session_in_workspace_detects_sandbox_vs_project_root() {
        let enriched = vec![EnrichedProject {
            id: "prj_1".to_owned(),
            worktree: "/repo".to_owned(),
            sandboxes: vec!["/repo/.worktrees/feat".to_owned()],
        }];

        let root_session = make_session("ses_root", None, "prj_1", "/repo", None);
        let wt_session =
            make_session("ses_wt", None, "prj_1", "/repo/.worktrees/feat/src", None);

        assert!(!session_in_workspace(&enriched, Some(&root_session), "/repo"));
        assert!(session_in_workspace(&enriched, Some(&wt_session), "/repo"));
        assert!(session_in_workspace(
            &enriched,
            None,
            "/repo/.worktrees/feat"
        ));
        assert!(!session_in_workspace(&enriched, None, "/repo"));
    }

    #[test]
    fn use_session_model_derives_status_history_revert_workspace_and_tab_parent_fallback() {
        let server = ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_owned(),
            http: ServerHttpBase {
                url: "http://localhost:4096".to_owned(),
                password: None,
            },
            display_name: None,
            label: None,
        });
        let server_key = ServerConnection::key(&server);
        let layout_ctrl = Arc::new(Mutex::new(LayoutController::new(initial_layout(Some(
            server_key.clone(),
        )))));
        let tabs_ctrl = Arc::new(Mutex::new(TabsController::new()));
        tabs_ctrl.lock().unwrap().add_session_tab(SessionTab {
            server: server_key.clone(),
            session_id: "ses_root".to_owned(),
            route_session_id: Some("ses_child".to_owned()),
            route_parent_id: Some("ses_parent".to_owned()),
        });

        let session_layout = use_session_layout(SessionLayoutInput {
            params: SessionRouteParams {
                id: Some("ses_child".to_owned()),
            },
            directory: "/repo".to_owned(),
            scope: ServerScope::local(),
            server,
            layout: layout_ctrl,
            tabs: Arc::clone(&tabs_ctrl),
        })
        .unwrap();

        let mut data = StubData::default();
        data.projects.push(make_raw_project(
            "prj_1",
            "/repo",
            &["/repo/.worktrees/feat"],
        ));
        data.sessions.insert(
            "ses_parent".to_owned(),
            make_session("ses_parent", None, "prj_1", "/repo", None),
        );
        // Child info without parent_id populated yet -> falls back to shell tab's route_parent_id.
        data.sessions.insert(
            "ses_child".to_owned(),
            make_session(
                "ses_child",
                None,
                "prj_1",
                "/repo/.worktrees/feat",
                Some("msg_b"),
            ),
        );
        data.running.insert("ses_child".to_owned(), true);
        data.messages.insert(
            "ses_child".to_owned(),
            vec![user_msg("msg_a"), user_msg("msg_b"), user_msg("msg_c")],
        );

        let enriched = vec![EnrichedProject {
            id: "prj_1".to_owned(),
            worktree: "/repo".to_owned(),
            sandboxes: vec!["/repo/.worktrees/feat".to_owned()],
        }];

        let shell_tabs = tabs_ctrl.lock().unwrap().store().to_vec();
        let model = use_session_model(SessionModelInput {
            data: &data,
            server_key: &server_key,
            synced_projects: &enriched,
            shell_tabs: &shell_tabs,
            layout: &session_layout,
            location_directory: "/repo",
            viewport_width: 1024.0,
        });

        assert!(model.is_desktop);
        assert_eq!(model.workspace.directory, "/repo/.worktrees/feat");
        assert!(model.workspace.current);
        assert_eq!(model.data.parent_id.as_deref(), Some("ses_parent"));
        assert!(model.data.is_child);
        assert_eq!(
            model.data.parent.as_ref().map(|p| p.id.as_str()),
            Some("ses_parent")
        );
        assert_eq!(model.data.status, SessionStatus::Busy);
        assert!(model.data.working);
        assert_eq!(model.history.user_messages.len(), 3);
        assert_eq!(model.history.visible_user_messages.len(), 1);
        assert_eq!(
            model.history.last_user_message.as_ref().map(|m| m.id.as_str()),
            Some("msg_a")
        );
        assert!(model.layout.tab_key.is_some());
        assert!(model.ownership.capture().current());
    }
}
