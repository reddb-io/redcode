//! 1:1 port of `packages/app/src/shell/commands/session-entries.ts`.
//!
//! Server-backed session search source for the command palette, with abortable debouncing,
//! exact-ID lookup via `looksLikeSessionID`, archived-session filtering, project resolution,
//! and recent-session truncation (`ENTRY_LIMIT = 5`).

use crate::runtime::server::registry::ServerConnectionKey;
use crate::runtime::server::types::{Project, WorktreeDirectory as ServerWorktreeDirectory};
use crate::schema::session::Info as SessionInfo;
use crate::session::requests::websearch::AbortSignal;
use crate::shell::commands::entries::{CommandPaletteEntry, CommandPaletteEntryType};
use crate::shell::layout::helpers::{
    ResolvedProject, SessionProjectLike, resolve_project_for_session,
};
use crate::shell::state::layout::LocalProject;
use crate::ui::data_display::project_avatar::data::display_name;
use crate::util::path::get_filename;
use crate::workspaces::paths::{
    WorkspaceProject, WorktreeDirectory as WorkspaceWorktreeDirectory,
};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const ENTRY_LIMIT: usize = 5;
pub const SEARCH_DEBOUNCE_MS: u64 = 100;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type OpenedProjectsFn = Arc<dyn Fn() -> Vec<LocalProject> + Send + Sync>;
pub type StoredProjectsFn = Arc<dyn Fn() -> Vec<Project> + Send + Sync>;
pub type SessionLoadFn =
    Arc<dyn Fn(String, AbortSignal) -> BoxFuture<Result<Vec<SessionInfo>, String>> + Send + Sync>;
pub type SessionGetFn =
    Arc<dyn Fn(String, AbortSignal) -> BoxFuture<Result<SessionInfo, String>> + Send + Sync>;
pub type LabelFn = Arc<dyn Fn() -> String + Send + Sync>;

/// Matches `looksLikeSessionID` in `packages/app/src/session/search.ts`.
pub fn looks_like_session_id(value: &str) -> bool {
    value.len() > 20 && value.starts_with("ses_")
}

struct ProjectAdapter {
    local: LocalProject,
    worktrees: Vec<WorkspaceWorktreeDirectory>,
}

impl ProjectAdapter {
    fn from_local(local: LocalProject) -> Self {
        let worktrees = local
            .project
            .as_ref()
            .map(|p| convert_worktrees(&p.worktrees))
            .unwrap_or_default();
        Self { local, worktrees }
    }

    fn from_stored(project: Project) -> Self {
        let worktrees = convert_worktrees(&project.worktrees);
        let worktree = project.worktree.clone();
        Self {
            local: LocalProject {
                project: Some(project),
                worktree,
                expanded: false,
            },
            worktrees,
        }
    }
}

fn convert_worktrees(items: &[ServerWorktreeDirectory]) -> Vec<WorkspaceWorktreeDirectory> {
    items
        .iter()
        .map(|item| WorkspaceWorktreeDirectory {
            directory: item.directory.clone(),
            strategy: None,
        })
        .collect()
}

impl WorkspaceProject for ProjectAdapter {
    fn worktree(&self) -> &str {
        &self.local.worktree
    }

    fn sandboxes(&self) -> &[String] {
        self.local
            .project
            .as_ref()
            .map(|p| p.sandboxes.as_slice())
            .unwrap_or(&[])
    }

    fn worktrees(&self) -> &[WorkspaceWorktreeDirectory] {
        &self.worktrees
    }
}

impl SessionProjectLike for ProjectAdapter {
    fn id(&self) -> Option<&str> {
        self.local
            .project
            .as_ref()
            .map(|p| p.id.as_str())
            .filter(|id| !id.is_empty())
    }

    fn name(&self) -> Option<&str> {
        self.local.project.as_ref().and_then(|p| p.name.as_deref())
    }
}

/// Configuration for [`create_server_session_entries`].
pub struct ServerSessionEntriesProps {
    pub server: ServerConnectionKey,
    pub opened: OpenedProjectsFn,
    pub stored: StoredProjectsFn,
    pub load: SessionLoadFn,
    pub get: SessionGetFn,
    pub untitled: LabelFn,
    pub category: LabelFn,
    pub recent_category: LabelFn,
    /// Optional debounce override for non-empty searches (defaults to `SEARCH_DEBOUNCE_MS`).
    pub debounce_ms: Option<u64>,
}

/// Stateful search handler returned by [`create_server_session_entries`].
#[derive(Clone)]
pub struct ServerSessionEntries {
    server: ServerConnectionKey,
    opened: OpenedProjectsFn,
    stored: StoredProjectsFn,
    load: SessionLoadFn,
    get: SessionGetFn,
    untitled: LabelFn,
    category: LabelFn,
    recent_category: LabelFn,
    debounce_ms: u64,
    abort: Arc<Mutex<Option<AbortSignal>>>,
}

impl ServerSessionEntries {
    /// Aborts any pending search request (`onCleanup(() => abort?.abort())`).
    pub fn dispose(&self) {
        if let Some(prev) = self.abort.lock().unwrap().take() {
            prev.abort();
        }
    }

    /// Queries the server for sessions matching `text`, aborting any previous in-flight query.
    pub async fn search(&self, text: &str) -> Vec<CommandPaletteEntry> {
        let search = text.trim().to_owned();

        let current = AbortSignal::new();
        {
            let mut slot = self.abort.lock().unwrap();
            if let Some(prev) = slot.replace(current.clone()) {
                prev.abort();
            }
        }

        // Typed searches wait for a pause; an empty query lists recent sessions right away.
        let delay = if search.is_empty() { 0 } else { self.debounce_ms };
        if delay > 0 {
            tokio::select! {
                biased;
                () = current.cancelled() => return Vec::new(),
                () = tokio::time::sleep(Duration::from_millis(delay)) => {}
            }
        } else {
            tokio::task::yield_now().await;
        }

        if current.is_aborted() {
            return Vec::new();
        }

        let opened: Vec<ProjectAdapter> = (self.opened)()
            .into_iter()
            .map(ProjectAdapter::from_local)
            .collect();
        let stored: Vec<ProjectAdapter> = (self.stored)()
            .into_iter()
            .map(ProjectAdapter::from_stored)
            .collect();
        let category = if search.is_empty() {
            (self.recent_category)()
        } else {
            (self.category)()
        };

        let load_fut = (self.load)(search.clone(), current.clone());
        let exact_fut: BoxFuture<Vec<SessionInfo>> = if looks_like_session_id(&search) {
            let get = Arc::clone(&self.get);
            let search_id = search.clone();
            let signal = current.clone();
            Box::pin(async move {
                match get(search_id, signal).await {
                    Ok(session) => vec![session],
                    Err(_) => Vec::new(),
                }
            })
        } else {
            Box::pin(async { Vec::new() })
        };

        let (listed_res, exact) = tokio::join!(load_fut, exact_fut);
        let listed = listed_res.unwrap_or_default();

        // Preserve JS `new Map([...exact, ...listed].map(s => [s.id, s])).values()` order & overwrite semantics.
        let mut order: Vec<String> = Vec::with_capacity(exact.len() + listed.len());
        let mut by_id: HashMap<String, SessionInfo> = HashMap::new();
        for session in exact.into_iter().chain(listed) {
            let id = session.id.as_str().to_owned();
            if !by_id.contains_key(&id) {
                order.push(id.clone());
            }
            by_id.insert(id, session);
        }

        let mut entries = Vec::new();
        for id in order {
            let Some(session) = by_id.remove(&id) else {
                continue;
            };
            if session.time.archived.is_some() {
                continue;
            }

            let project = resolve_project_for_session(&session, &opened, &stored).map(|resolved| {
                match resolved {
                    ResolvedProject::Opened(adapter) | ResolvedProject::Stored(adapter) => {
                        adapter.local.clone()
                    }
                }
            });

            let title = session
                .title
                .as_deref()
                .filter(|t| !t.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| (self.untitled)());

            let description = match &project {
                Some(proj) => display_name(
                    proj.project.as_ref().and_then(|p| p.name.as_deref()),
                    &proj.worktree,
                ),
                None => get_filename(Some(session.location.directory.as_str())),
            };

            let session_id = session.id.as_str().to_owned();
            entries.push(CommandPaletteEntry {
                id: format!("session:{}:{}", self.server, session_id),
                entry_type: CommandPaletteEntryType::Session,
                title,
                description: Some(description),
                keybind: None,
                category: category.clone(),
                option: None,
                path: None,
                directory: Some(session.location.directory.as_str().to_owned()),
                session_id: Some(session_id),
                server: Some(self.server.clone()),
                project,
                archived: None,
                updated: Some(session.time.updated.0),
            });
        }

        if search.is_empty() {
            entries.truncate(ENTRY_LIMIT);
        }
        entries
    }
}

pub fn create_server_session_entries(props: ServerSessionEntriesProps) -> ServerSessionEntries {
    ServerSessionEntries {
        server: props.server,
        opened: props.opened,
        stored: props.stored,
        load: props.load,
        get: props.get,
        untitled: props.untitled,
        category: props.category,
        recent_category: props.recent_category,
        debounce_ms: props.debounce_ms.unwrap_or(SEARCH_DEBOUNCE_MS),
        abort: Arc::new(Mutex::new(None)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::location;
    use crate::schema::money::USD;
    use crate::schema::project;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session::Time;
    use crate::schema::session_id::SessionID;
    use crate::schema::token_usage;
    use serde_json::Value;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn sid(id: &str) -> SessionID {
        serde_json::from_value(Value::String(id.to_owned())).unwrap()
    }

    fn make_session(
        id: &str,
        title: Option<&str>,
        directory: &str,
        project_id: &str,
        updated: i64,
        archived: Option<i64>,
    ) -> SessionInfo {
        SessionInfo {
            id: sid(id),
            parent_id: None,
            fork: None,
            project_id: project::ID::new(project_id),
            agent: None,
            model: None,
            cost: USD::ZERO,
            tokens: token_usage::Info::default(),
            outcome: None,
            time: Time {
                created: DateTimeUtcFromMillis(updated),
                updated: DateTimeUtcFromMillis(updated),
                idle: None,
                viewed: None,
                archived: archived.map(DateTimeUtcFromMillis),
            },
            title: title.map(str::to_owned),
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

    fn server() -> ServerConnectionKey {
        ServerConnectionKey::make("http://127.0.0.1:4096")
    }

    #[test]
    fn recognizes_session_id_shape() {
        assert!(looks_like_session_id("ses_01234567890123456789"));
        assert!(!looks_like_session_id("ses_short"));
        assert!(!looks_like_session_id("abc_01234567890123456789"));
    }

    #[tokio::test]
    async fn limits_empty_query_to_recent_entries_filters_archived_and_resolves_projects() {
        let opened_project = LocalProject {
            project: Some(Project {
                id: "prj_alpha".to_owned(),
                worktree: "/repos/alpha".to_owned(),
                name: Some("Alpha App".to_owned()),
                ..Project::default()
            }),
            worktree: "/repos/alpha".to_owned(),
            expanded: true,
        };
        let stored_project = Project {
            id: "prj_beta".to_owned(),
            worktree: "/repos/beta".to_owned(),
            name: Some("Beta Service".to_owned()),
            ..Project::default()
        };

        let sessions = vec![
            make_session("s1", Some("First"), "/repos/alpha", "prj_alpha", 60, None),
            make_session("s2", None, "/repos/beta", "prj_beta", 50, None),
            make_session("s_arch", Some("Archived"), "/repos/alpha", "prj_alpha", 55, Some(56)),
            make_session("s3", Some(""), "/repos/orphan", "prj_unknown", 40, None),
            make_session("s4", Some("Fourth"), "/repos/alpha", "prj_alpha", 30, None),
            make_session("s5", Some("Fifth"), "/repos/alpha", "prj_alpha", 20, None),
            make_session("s6", Some("Sixth"), "/repos/alpha", "prj_alpha", 10, None),
        ];
        let sessions_clone = sessions.clone();

        let entries_fn = create_server_session_entries(ServerSessionEntriesProps {
            server: server(),
            opened: Arc::new(move || vec![opened_project.clone()]),
            stored: Arc::new(move || vec![stored_project.clone()]),
            load: Arc::new(move |_q, _sig| {
                let data = sessions_clone.clone();
                Box::pin(async move { Ok(data) })
            }),
            get: Arc::new(|_id, _sig| Box::pin(async { Err("unused".to_owned()) })),
            untitled: Arc::new(|| "Untitled".to_owned()),
            category: Arc::new(|| "Sessions".to_owned()),
            recent_category: Arc::new(|| "Recent sessions".to_owned()),
            debounce_ms: Some(0),
        });

        let recent = entries_fn.search("   ").await;
        assert_eq!(recent.len(), ENTRY_LIMIT);
        assert_eq!(recent[0].id, "session:http://127.0.0.1:4096:s1");
        assert_eq!(recent[0].category, "Recent sessions");
        assert_eq!(recent[0].description.as_deref(), Some("Alpha App"));
        assert_eq!(recent[1].title, "Untitled");
        assert_eq!(recent[1].description.as_deref(), Some("Beta Service"));
        assert_eq!(recent[1].project.as_ref().map(|p| p.expanded), Some(false));
        assert_eq!(recent[2].title, "Untitled");
        assert_eq!(recent[2].description.as_deref(), Some("orphan"));
        assert!(recent.iter().all(|e| e.session_id.as_deref() != Some("s_arch")));

        // Non-empty search returns all non-archived matches with search category.
        let searched = entries_fn.search("query").await;
        assert_eq!(searched.len(), 6);
        assert_eq!(searched[0].category, "Sessions");
    }

    #[tokio::test]
    async fn performs_exact_session_lookup_and_deduplicates_with_listed_results() {
        let exact_id = "ses_012345678901234567890123";
        let get_calls = Arc::new(AtomicUsize::new(0));
        let get_calls_cb = Arc::clone(&get_calls);

        let entries_fn = create_server_session_entries(ServerSessionEntriesProps {
            server: server(),
            opened: Arc::new(Vec::new),
            stored: Arc::new(Vec::new),
            load: Arc::new(move |_q, _sig| {
                Box::pin(async move {
                    Ok(vec![
                        make_session(exact_id, Some("Updated Title"), "/repo", "prj_1", 20, None),
                        make_session("s_other", Some("Other"), "/repo", "prj_1", 10, None),
                    ])
                })
            }),
            get: Arc::new(move |id, _sig| {
                get_calls_cb.fetch_add(1, Ordering::SeqCst);
                Box::pin(async move {
                    Ok(make_session(
                        &id,
                        Some("Exact Title"),
                        "/repo",
                        "prj_1",
                        15,
                        None,
                    ))
                })
            }),
            untitled: Arc::new(|| "Untitled".to_owned()),
            category: Arc::new(|| "Sessions".to_owned()),
            recent_category: Arc::new(|| "Recent".to_owned()),
            debounce_ms: Some(0),
        });

        let results = entries_fn.search(exact_id).await;
        assert_eq!(get_calls.load(Ordering::SeqCst), 1);
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].session_id.as_deref(), Some(exact_id));
        // Listed result overwrote exact entry while keeping exact's leading position.
        assert_eq!(results[0].title, "Updated Title");
        assert_eq!(results[1].session_id.as_deref(), Some("s_other"));
    }

    #[tokio::test]
    async fn aborts_previous_debounced_query_when_new_query_arrives() {
        let load_calls = Arc::new(AtomicUsize::new(0));
        let load_calls_cb = Arc::clone(&load_calls);

        let entries_fn = create_server_session_entries(ServerSessionEntriesProps {
            server: server(),
            opened: Arc::new(Vec::new),
            stored: Arc::new(Vec::new),
            load: Arc::new(move |q, _sig| {
                load_calls_cb.fetch_add(1, Ordering::SeqCst);
                Box::pin(async move {
                    Ok(vec![make_session("s1", Some(&q), "/repo", "prj_1", 10, None)])
                })
            }),
            get: Arc::new(|_id, _sig| Box::pin(async { Err("none".to_owned()) })),
            untitled: Arc::new(|| "Untitled".to_owned()),
            category: Arc::new(|| "Sessions".to_owned()),
            recent_category: Arc::new(|| "Recent".to_owned()),
            debounce_ms: Some(50),
        });

        let runner = entries_fn.clone();
        let first = tokio::spawn(async move { runner.search("first").await });
        tokio::time::sleep(Duration::from_millis(10)).await;

        let second = entries_fn.search("second").await;
        let first_res = first.await.unwrap();

        assert!(first_res.is_empty());
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].title, "second");
        assert_eq!(load_calls.load(Ordering::SeqCst), 1);
    }
}
