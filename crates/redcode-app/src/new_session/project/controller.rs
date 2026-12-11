//! 1:1 port of `packages/app/src/new-session/project/controller.ts`.

use crate::new_session::project::selector::{
    ProjectAddFn, ProjectSelectFn, PromptProject, PromptProjectControls, PromptProjectServer,
};
use crate::runtime::server::persistence::ServerKey;
use crate::runtime::server::registry::{ServerConnection, ServerConnectionAny, server_name};
use crate::schema::location::Ref as LocationRef;
use crate::workspaces::paths::{WorkspaceDestination, workspace_selection_destination};
use crate::workspaces::selection::picker::{DirectoryPickerInput, DirectoryPickerSelection};
use std::sync::Arc;

pub type WorktreeAccessor = Arc<dyn Fn() -> String + Send + Sync>;
pub type ServersListAccessor = Arc<dyn Fn() -> Vec<ServerConnectionAny> + Send + Sync>;
pub type ProjectServerAccessor = Arc<dyn Fn() -> ServerConnectionAny + Send + Sync>;
pub type PickDirectoryFn = Arc<dyn Fn(DirectoryPickerInput) + Send + Sync>;
pub type UpdateDraftFn = Arc<dyn Fn(&str, ComposerDraftUpdate) + Send + Sync>;
pub type LocationAccessor = Arc<dyn Fn() -> ComposerLocationSnapshot + Send + Sync>;

/// Location fields consumed by [`create_composer_project_controls`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ComposerLocationSnapshot {
    pub directory: String,
    pub project_id: Option<String>,
    pub location_ref: LocationRef,
}

/// Draft update emitted when switching or adding a project for a new-session draft.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposerDraftUpdate {
    pub server: ServerKey,
    pub directory: String,
    pub worktree: WorkspaceDestination,
    pub branch: Option<String>,
}

impl ComposerDraftUpdate {
    pub const fn worktree_str(&self) -> &'static str {
        match self.worktree {
            WorkspaceDestination::Main => "main",
            WorkspaceDestination::Create => "create",
        }
    }
}

/// Per-server project registry surface required by [`create_composer_project_controls`].
pub trait ServerProjectRegistry: Send + Sync {
    fn list(&self) -> Vec<PromptProject>;
    fn open(&self, worktree: &str);
    fn touch(&self, worktree: &str);
}

pub type EnsureServerCtxFn =
    Arc<dyn Fn(&ServerConnectionAny) -> Arc<dyn ServerProjectRegistry> + Send + Sync>;

/// Inputs for [`create_composer_project_controls`].
pub struct ComposerProjectControlsInput {
    pub draft_id: String,
    pub worktree: WorktreeAccessor,
    pub servers: ServersListAccessor,
    pub project_server: ProjectServerAccessor,
    pub ensure_server_ctx: EnsureServerCtxFn,
    pub location: LocationAccessor,
    pub update_draft: UpdateDraftFn,
    pub pick_directory: PickDirectoryFn,
}

/// Reactive controller mirroring `createComposerProjectControls` in `controller.ts`.
#[derive(Clone)]
pub struct ComposerProjectController {
    draft_id: String,
    worktree: WorktreeAccessor,
    servers: ServersListAccessor,
    project_server: ProjectServerAccessor,
    ensure_server_ctx: EnsureServerCtxFn,
    location: LocationAccessor,
    update_draft: UpdateDraftFn,
    pick_directory: PickDirectoryFn,
}

impl ComposerProjectController {
    fn resolve_connection(&self, server_key: Option<&str>) -> Option<ServerConnectionAny> {
        match server_key {
            Some(key) => (self.servers)()
                .into_iter()
                .find(|conn| ServerConnection::key(conn).as_str() == key),
            None => Some((self.project_server)()),
        }
    }

    /// Computes available projects across the active server (single-server mode)
    /// or all configured servers tagged with `{ key, name }` (multi-server mode).
    pub fn projects(&self) -> Vec<PromptProject> {
        let server_list = (self.servers)();
        if server_list.len() <= 1 {
            let current = (self.project_server)();
            return (self.ensure_server_ctx)(&current).list();
        }

        let mut out = Vec::new();
        for connection in &server_list {
            let server = PromptProjectServer {
                key: ServerConnection::key(connection).to_string(),
                name: server_name(Some(connection), false),
            };
            let projects = (self.ensure_server_ctx)(connection).list();
            for mut project in projects {
                project.server = Some(server.clone());
                out.push(project);
            }
        }
        out
    }

    pub fn select_project(&self, worktree: &str, server_key: Option<&str>) {
        let Some(connection) = self.resolve_connection(server_key) else {
            return;
        };

        let target = (self.ensure_server_ctx)(&connection);
        target.open(worktree);
        target.touch(worktree);

        let loc = (self.location)();
        let current_worktree = (self.worktree)();
        (self.update_draft)(
            &self.draft_id,
            ComposerDraftUpdate {
                server: ServerConnection::key(&connection),
                directory: worktree.to_owned(),
                worktree: workspace_selection_destination(&current_worktree, &loc.directory),
                branch: None,
            },
        );
    }

    pub fn add_project(&self, title: &str, server_key: Option<&str>) {
        let Some(connection) = self.resolve_connection(server_key) else {
            return;
        };

        let current_server = (self.project_server)();
        let picker_location = if ServerConnection::key(&connection)
            == ServerConnection::key(&current_server)
        {
            Some((self.location)().location_ref)
        } else {
            None
        };

        let this = self.clone();
        let owned_server_key = server_key.map(str::to_owned);
        (self.pick_directory)(DirectoryPickerInput {
            server: connection,
            location: picker_location,
            title: Some(title.to_owned()),
            multiple: None,
            on_select: Arc::new(move |result| {
                let directory = match result {
                    Some(DirectoryPickerSelection::Single(dir)) => Some(dir),
                    Some(DirectoryPickerSelection::Multiple(dirs)) => dirs.into_iter().next(),
                    None => None,
                };
                if let Some(dir) = directory.filter(|d| !d.is_empty()) {
                    this.select_project(&dir, owned_server_key.as_deref());
                }
            }),
        });
    }

    /// Produces the current [`PromptProjectControls`] snapshot mirroring the memo returned by
    /// `createComposerProjectControls`.
    pub fn controls(&self) -> PromptProjectControls {
        let server_list = (self.servers)();
        let loc = (self.location)();
        let current_server = (self.project_server)();

        let this_select = self.clone();
        let select: ProjectSelectFn = Arc::new(move |worktree, server_key| {
            this_select.select_project(worktree, server_key);
        });

        let this_add = self.clone();
        let add: ProjectAddFn = Arc::new(move |title, server_key| {
            this_add.add_project(title, server_key);
        });

        PromptProjectControls {
            available: self.projects(),
            directory: loc.directory,
            project_id: loc.project_id,
            server: if server_list.len() > 1 {
                Some(ServerConnection::key(&current_server).to_string())
            } else {
                None
            },
            select,
            add,
        }
    }
}

/// Builds a [`ComposerProjectController`] mirroring `createComposerProjectControls`.
pub fn create_composer_project_controls(
    input: ComposerProjectControlsInput,
) -> ComposerProjectController {
    ComposerProjectController {
        draft_id: input.draft_id,
        worktree: input.worktree,
        servers: input.servers,
        project_server: input.project_server,
        ensure_server_ctx: input.ensure_server_ctx,
        location: input.location,
        update_draft: input.update_draft,
        pick_directory: input.pick_directory,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase};
    use crate::schema::schema::AbsolutePath;
    use std::collections::HashMap;
    use std::sync::Mutex;

    fn http_server(url: &str, display_name: Option<&str>) -> ServerConnectionAny {
        ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_owned(),
            http: ServerHttpBase {
                url: url.to_owned(),
                password: None,
            },
            display_name: display_name.map(str::to_owned),
            label: None,
        })
    }

    #[derive(Default)]
    struct MockServerProjects {
        items: Mutex<Vec<PromptProject>>,
        opened: Mutex<Vec<String>>,
        touched: Mutex<Vec<String>>,
    }

    impl MockServerProjects {
        fn with(projects: Vec<PromptProject>) -> Arc<Self> {
            Arc::new(Self {
                items: Mutex::new(projects),
                opened: Mutex::new(Vec::new()),
                touched: Mutex::new(Vec::new()),
            })
        }
    }

    impl ServerProjectRegistry for MockServerProjects {
        fn list(&self) -> Vec<PromptProject> {
            self.items.lock().unwrap().clone()
        }
        fn open(&self, worktree: &str) {
            self.opened.lock().unwrap().push(worktree.to_owned());
        }
        fn touch(&self, worktree: &str) {
            self.touched.lock().unwrap().push(worktree.to_owned());
        }
    }

    #[test]
    fn single_server_omits_server_tags_and_preserves_workspace_destination_on_select() {
        let local = http_server("http://localhost:4096", Some("Local"));
        let registry = MockServerProjects::with(vec![PromptProject {
            id: Some("prj_a".to_owned()),
            name: Some("Alpha".to_owned()),
            worktree: "/repo/a".to_owned(),
            ..Default::default()
        }]);
        let reg_ref = Arc::clone(&registry);
        let updates = Arc::new(Mutex::new(Vec::<(String, ComposerDraftUpdate)>::new()));
        let updates_cb = Arc::clone(&updates);

        let worktree = Arc::new(Mutex::new("/repo/a".to_owned()));
        let wt_cb = Arc::clone(&worktree);
        let local_for_list = local.clone();
        let local_for_current = local.clone();

        let ctrl = create_composer_project_controls(ComposerProjectControlsInput {
            draft_id: "draft-1".to_owned(),
            worktree: Arc::new(move || wt_cb.lock().unwrap().clone()),
            servers: Arc::new(move || vec![local_for_list.clone()]),
            project_server: Arc::new(move || local_for_current.clone()),
            ensure_server_ctx: Arc::new(move |_| {
                Arc::clone(&reg_ref) as Arc<dyn ServerProjectRegistry>
            }),
            location: Arc::new(|| ComposerLocationSnapshot {
                directory: "/repo/a".to_owned(),
                project_id: Some("prj_a".to_owned()),
                location_ref: LocationRef {
                    directory: AbsolutePath::new("/repo/a"),
                    workspace_id: None,
                },
            }),
            update_draft: Arc::new(move |id, update| {
                updates_cb.lock().unwrap().push((id.to_owned(), update));
            }),
            pick_directory: Arc::new(|_| {}),
        });

        let snapshot = ctrl.controls();
        assert_eq!(snapshot.server, None);
        assert_eq!(snapshot.available.len(), 1);
        assert_eq!(snapshot.available[0].server, None);

        // Selecting when worktree matches project root keeps Main destination.
        (snapshot.select)("/repo/b", None);
        assert_eq!(*registry.opened.lock().unwrap(), vec!["/repo/b"]);
        assert_eq!(*registry.touched.lock().unwrap(), vec!["/repo/b"]);
        assert_eq!(
            updates.lock().unwrap()[0],
            (
                "draft-1".to_owned(),
                ComposerDraftUpdate {
                    server: ServerConnection::key(&local),
                    directory: "/repo/b".to_owned(),
                    worktree: WorkspaceDestination::Main,
                    branch: None,
                }
            )
        );

        // Selecting when worktree is a sandbox switches to Create destination.
        *worktree.lock().unwrap() = "/repo/a/.worktrees/feat".to_owned();
        (snapshot.select)("/repo/c", None);
        assert_eq!(
            updates.lock().unwrap()[1].1.worktree,
            WorkspaceDestination::Create
        );
    }

    #[test]
    fn multi_server_tags_projects_and_add_project_passes_location_only_for_active_server() {
        let srv_a = http_server("http://localhost:4096", Some("Local"));
        let srv_b = http_server("https://remote.example", Some("Remote"));

        let reg_a = MockServerProjects::with(vec![PromptProject {
            worktree: "/local/app".to_owned(),
            ..Default::default()
        }]);
        let reg_b = MockServerProjects::with(vec![PromptProject {
            worktree: "/remote/app".to_owned(),
            ..Default::default()
        }]);

        let mut map: HashMap<ServerKey, Arc<MockServerProjects>> = HashMap::new();
        map.insert(ServerConnection::key(&srv_a), Arc::clone(&reg_a));
        map.insert(ServerConnection::key(&srv_b), Arc::clone(&reg_b));
        let map = Arc::new(map);

        let picked = Arc::new(Mutex::new(Vec::<DirectoryPickerInput>::new()));
        let picked_cb = Arc::clone(&picked);
        let updates = Arc::new(Mutex::new(Vec::<ComposerDraftUpdate>::new()));
        let updates_cb = Arc::clone(&updates);

        let servers_vec = vec![srv_a.clone(), srv_b.clone()];
        let active_server = srv_a;
        let map_ref = Arc::clone(&map);

        let ctrl = create_composer_project_controls(ComposerProjectControlsInput {
            draft_id: "draft-2".to_owned(),
            worktree: Arc::new(|| "main".to_owned()),
            servers: Arc::new(move || servers_vec.clone()),
            project_server: Arc::new(move || active_server.clone()),
            ensure_server_ctx: Arc::new(move |conn| {
                let key = ServerConnection::key(conn);
                Arc::clone(map_ref.get(&key).unwrap()) as Arc<dyn ServerProjectRegistry>
            }),
            location: Arc::new(|| ComposerLocationSnapshot {
                directory: "/local/app".to_owned(),
                project_id: Some("prj_local".to_owned()),
                location_ref: LocationRef {
                    directory: AbsolutePath::new("/local/app"),
                    workspace_id: None,
                },
            }),
            update_draft: Arc::new(move |_, update| {
                updates_cb.lock().unwrap().push(update);
            }),
            pick_directory: Arc::new(move |input| {
                picked_cb.lock().unwrap().push(input);
            }),
        });

        let snapshot = ctrl.controls();
        assert_eq!(snapshot.server.as_deref(), Some("http://localhost:4096"));
        assert_eq!(snapshot.available.len(), 2);
        assert_eq!(
            snapshot.available[0].server,
            Some(PromptProjectServer {
                key: "http://localhost:4096".to_owned(),
                name: "Local".to_owned(),
            })
        );
        assert_eq!(
            snapshot.available[1].server,
            Some(PromptProjectServer {
                key: "https://remote.example".to_owned(),
                name: "Remote".to_owned(),
            })
        );

        // Adding on active server passes current location; adding on remote omits it.
        (snapshot.add)("Open local", Some("http://localhost:4096"));
        (snapshot.add)("Open remote", Some("https://remote.example"));
        // Unknown server key is ignored.
        (snapshot.add)("Missing", Some("https://unknown.example"));

        let calls = picked.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert!(calls[0].location.is_some());
        assert!(calls[1].location.is_none());

        // Selecting a multiple result takes the first directory and routes to the remote server.
        (calls[1].on_select)(Some(DirectoryPickerSelection::Multiple(vec![
            "/remote/picked".to_owned(),
            "/remote/second".to_owned(),
        ])));
        assert_eq!(*reg_b.opened.lock().unwrap(), vec!["/remote/picked"]);
        assert_eq!(updates.lock().unwrap().len(), 1);
        assert_eq!(
            updates.lock().unwrap()[0].server,
            ServerConnection::key(&srv_b)
        );
        assert_eq!(updates.lock().unwrap()[0].directory, "/remote/picked");
    }
}
