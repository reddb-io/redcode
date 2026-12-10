//! Interactive GPUI root view state, persistent workspace preferences, and async daemon bridge.

use crate::daemon::start_and_wait_local_daemon;
use crate::forms::FormDraft;
use crate::persistence::{DesktopPrefs, save_prefs};
use crate::state::{
    ActiveSessionData, ConnectionState, InspectorTab, Page, SidebarMode, TerminalEntry,
    session_display_title, sse_event_targets,
};
use redcode_client::{
    Endpoint, HarnessSnapshot, PermissionReply, RedcodeClient, SessionInfo, WorkerInvitation,
    WorkerSnapshot,
};
use reddb_design_system_gpui::app::{ApplicationWorkspace, SidebarRail, Toolbar};
use reddb_design_system_gpui::base::MenuAction;
use reddb_design_system_gpui::gpui::{component::input::InputState, *};
use reddb_design_system_gpui::{Appearance, Density, MotionLevel, Scheme};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;

actions!(
    redcode_desktop,
    [SendPrompt, RefreshAll, InterruptSession, ReopenClosedTab]
);

pub struct AbortOnDrop(pub tokio::task::AbortHandle);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub struct RedcodeDesktop {
    pub skin: Appearance,
    pub runtime: Arc<Runtime>,
    pub client: RedcodeClient,
    pub workspace: ApplicationWorkspace,
    pub rail: SidebarRail,
    pub thread_toolbar: Toolbar,
    pub inspector_divider: FocusHandle,
    pub page: Page,
    pub sidebar_open: bool,
    pub sidebar_width: Pixels,
    pub sidebar_mode: SidebarMode,
    pub inspector_open: bool,
    pub inspector_width: Pixels,
    pub inspector_tab: InspectorTab,
    pub open_tabs: Vec<String>,
    pub closed_tabs: Vec<String>,
    pub nav_history: Vec<String>,
    pub nav_cursor: Option<usize>,
    pub collapsed_projects: BTreeSet<String>,
    pub expanded_projects: BTreeSet<String>,
    pub expanded_work: BTreeSet<String>,
    pub palette_open: bool,
    pub starting_daemon: bool,
    pub connection: ConnectionState,
    pub sse_connected: bool,
    pub status_banner: Option<String>,
    pub sessions: Vec<SessionInfo>,
    pub selected_session_id: Option<String>,
    pub active_session: ActiveSessionData,
    pub form_drafts: BTreeMap<String, FormDraft>,
    pub workers: Option<WorkerSnapshot>,
    pub harnesses: Option<HarnessSnapshot>,
    pub latest_invite: Option<WorkerInvitation>,
    pub composer_input: Entity<InputState>,
    pub session_filter_input: Entity<InputState>,
    pub _filter_observer: Subscription,
    pub terminal_cmd_input: Entity<InputState>,
    pub new_session_dir_input: Entity<InputState>,
    pub server_url_input: Entity<InputState>,
    pub server_password_input: Entity<InputState>,
    pub invite_id_input: Entity<InputState>,
    pub invite_tags_input: Entity<InputState>,
    pub generation: u64,
    pub sse_task: Option<Task<()>>,
}

impl RedcodeDesktop {
    pub fn new(
        skin: Appearance,
        runtime: Arc<Runtime>,
        endpoint: Endpoint,
        prefs: DesktopPrefs,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let initial_url = endpoint.url.clone();
        let initial_password = endpoint.password.clone().unwrap_or_default();
        let default_dir = std::env::current_dir()
            .ok()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| ".".into());

        let composer_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Ask anything, / for commands, @ for context…")
        });
        let session_filter_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Filter sessions")
        });
        let _filter_observer = cx.observe(&session_filter_input, |_, _, cx| cx.notify());
        let terminal_cmd_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Run shell command (e.g. git status, cargo test)")
        });
        let new_session_dir_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(default_dir)
                .placeholder("Project directory path")
        });
        let server_url_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(initial_url)
                .placeholder("http://127.0.0.1:35555")
        });
        let server_password_input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .default_value(initial_password)
                .placeholder("Optional server password")
        });
        let invite_id_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("rpi-worker-1")
                .placeholder("Worker ID (e.g. rpi-01)")
        });
        let invite_tags_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("k8s,arm64")
                .placeholder("Comma-separated tags (e.g. k8s,arm64)")
        });

        let workspace = ApplicationWorkspace::new("redcode-workspace", "Redcode", "Sessions", cx);
        let rail = SidebarRail::new("redcode-rail", "Primary navigation", px(60.));
        let thread_toolbar = Toolbar::new("thread-toolbar", "Session actions");

        let mut app = Self {
            skin,
            runtime,
            client: RedcodeClient::new(endpoint),
            workspace,
            rail,
            thread_toolbar,
            inspector_divider: cx.focus_handle(),
            page: Page::Threads,
            sidebar_open: prefs.sidebar_open,
            sidebar_width: px(prefs.sidebar_width.clamp(210.0, 420.0)),
            sidebar_mode: SidebarMode::ByProject,
            inspector_open: prefs.inspector_open,
            inspector_width: px(prefs.inspector_width.clamp(300.0, 720.0)),
            inspector_tab: prefs.parsed_inspector_tab(),
            open_tabs: prefs.open_tabs,
            closed_tabs: Vec::new(),
            nav_history: Vec::new(),
            nav_cursor: None,
            collapsed_projects: BTreeSet::new(),
            expanded_projects: BTreeSet::new(),
            expanded_work: BTreeSet::new(),
            palette_open: false,
            starting_daemon: false,
            connection: ConnectionState::Connecting,
            sse_connected: false,
            status_banner: None,
            sessions: Vec::new(),
            selected_session_id: prefs.selected_session_id,
            active_session: ActiveSessionData::default(),
            form_drafts: BTreeMap::new(),
            workers: None,
            harnesses: None,
            latest_invite: None,
            composer_input,
            session_filter_input,
            _filter_observer,
            terminal_cmd_input,
            new_session_dir_input,
            server_url_input,
            server_password_input,
            invite_id_input,
            invite_tags_input,
            generation: 0,
            sse_task: None,
        };
        app.refresh_all(window, cx);
        app.start_sse_loop(window, cx);
        app
    }

    pub fn persist_prefs(&self) {
        let mut prefs = DesktopPrefs {
            sidebar_open: self.sidebar_open,
            sidebar_width: self.sidebar_width.as_f32(),
            inspector_open: self.inspector_open,
            inspector_width: self.inspector_width.as_f32(),
            open_tabs: self.open_tabs.clone(),
            selected_session_id: self.selected_session_id.clone(),
            ..Default::default()
        };
        prefs.set_scheme(self.skin.scheme());
        prefs.set_density(self.skin.density());
        prefs.set_motion(self.skin.motion());
        prefs.set_inspector_tab(self.inspector_tab);
        save_prefs(&prefs);
    }

    pub fn toggle_scheme(&mut self, cx: &mut Context<Self>) {
        let next = match self.skin.scheme() {
            Scheme::Dark => Scheme::Light,
            Scheme::Light => Scheme::Dark,
        };
        self.skin.set_scheme(next, cx);
        self.persist_prefs();
        cx.notify();
    }

    pub fn set_density(&mut self, density: Density, cx: &mut Context<Self>) {
        self.skin = self.skin.region(Some(density));
        self.persist_prefs();
        cx.notify();
    }

    pub fn set_motion(&mut self, motion: MotionLevel, cx: &mut Context<Self>) {
        self.skin = self.skin.with_motion(motion);
        self.persist_prefs();
        cx.notify();
    }

    pub fn set_sidebar_width(&mut self, width: Pixels, cx: &mut Context<Self>) {
        self.sidebar_width = width;
        self.persist_prefs();
        cx.notify();
    }

    pub fn set_inspector_width(&mut self, width: Pixels, cx: &mut Context<Self>) {
        self.inspector_width = width;
        self.persist_prefs();
        cx.notify();
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_open = !self.sidebar_open;
        self.persist_prefs();
        cx.notify();
    }

    pub fn toggle_inspector(&mut self, cx: &mut Context<Self>) {
        self.inspector_open = !self.inspector_open;
        self.persist_prefs();
        cx.notify();
    }

    pub fn set_inspector_tab(&mut self, tab: InspectorTab, cx: &mut Context<Self>) {
        self.inspector_tab = tab;
        self.inspector_open = true;
        self.persist_prefs();
        cx.notify();
    }

    pub fn open_inspector(&mut self, tab: InspectorTab, cx: &mut Context<Self>) {
        if self.inspector_open && self.inspector_tab == tab {
            self.inspector_open = false;
        } else {
            self.inspector_open = true;
            self.inspector_tab = tab;
        }
        self.persist_prefs();
        cx.notify();
    }

    pub fn toggle_project_collapsed(&mut self, dir: String, cx: &mut Context<Self>) {
        if !self.collapsed_projects.remove(&dir) {
            self.collapsed_projects.insert(dir);
        }
        cx.notify();
    }

    pub fn toggle_project_show_all(&mut self, dir: String, cx: &mut Context<Self>) {
        if !self.expanded_projects.remove(&dir) {
            self.expanded_projects.insert(dir);
        }
        cx.notify();
    }

    pub fn toggle_work_expanded(&mut self, work_id: String, cx: &mut Context<Self>) {
        if !self.expanded_work.remove(&work_id) {
            self.expanded_work.insert(work_id);
        }
        cx.notify();
    }

    pub fn can_go_back(&self) -> bool {
        self.nav_cursor.is_some_and(|idx| idx > 0)
    }

    pub fn can_go_forward(&self) -> bool {
        self.nav_cursor
            .is_some_and(|idx| idx + 1 < self.nav_history.len())
    }

    pub fn navigate_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(idx) = self.nav_cursor
            && idx > 0
        {
            let target_idx = idx - 1;
            if let Some(sid) = self.nav_history.get(target_idx).cloned() {
                self.nav_cursor = Some(target_idx);
                self.select_session_inner(sid, false, window, cx);
            }
        }
    }

    pub fn navigate_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(idx) = self.nav_cursor
            && idx + 1 < self.nav_history.len()
        {
            let target_idx = idx + 1;
            if let Some(sid) = self.nav_history.get(target_idx).cloned() {
                self.nav_cursor = Some(target_idx);
                self.select_session_inner(sid, false, window, cx);
            }
        }
    }

    pub fn reopen_closed_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(sid) = self.closed_tabs.pop() {
            self.select_session(sid, window, cx);
        }
    }

    pub fn close_tab(&mut self, session_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pos) = self.open_tabs.iter().position(|id| id == session_id) {
            let removed = self.open_tabs.remove(pos);
            self.closed_tabs.push(removed);
            if self.closed_tabs.len() > 20 {
                self.closed_tabs.remove(0);
            }
            if self.selected_session_id.as_deref() == Some(session_id) {
                let next = self
                    .open_tabs
                    .get(pos)
                    .or_else(|| pos.checked_sub(1).and_then(|i| self.open_tabs.get(i)))
                    .cloned();
                if let Some(next_id) = next {
                    self.select_session(next_id, window, cx);
                    return;
                }
                self.selected_session_id = None;
                self.active_session = ActiveSessionData::default();
            }
            self.persist_prefs();
            cx.notify();
        }
    }

    pub fn reconnect_from_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.server_url_input.read(cx).value().trim().to_owned();
        if url.is_empty() {
            self.status_banner = Some("Enter a Redcode server URL first.".into());
            cx.notify();
            return;
        }
        let password = self.server_password_input.read(cx).value().to_string();
        let endpoint = Endpoint::new(
            url,
            if password.trim().is_empty() {
                None
            } else {
                Some(password)
            },
        );
        self.switch_endpoint(endpoint, window, cx);
    }

    pub fn discover_local(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let endpoint = crate::state::resolve_initial_endpoint(None);
        let url = endpoint.url.clone();
        let pw = endpoint.password.clone().unwrap_or_default();
        self.server_url_input
            .update(cx, |field, cx| field.set_value(url, window, cx));
        self.server_password_input
            .update(cx, |field, cx| field.set_value(pw, window, cx));
        self.switch_endpoint(endpoint, window, cx);
    }

    pub fn start_local_daemon(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.starting_daemon {
            return;
        }
        self.starting_daemon = true;
        self.status_banner = Some("Starting local `redcode serve --service` on :35555…".into());
        cx.notify();

        let task = self
            .runtime
            .spawn(async move { start_and_wait_local_daemon(Duration::from_secs(10)).await });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                app.starting_daemon = false;
                match result {
                    Ok(Ok(endpoint)) => {
                        let url = endpoint.url.clone();
                        let pw = endpoint.password.clone().unwrap_or_default();
                        app.server_url_input
                            .update(cx, |field, cx| field.set_value(url, window, cx));
                        app.server_password_input
                            .update(cx, |field, cx| field.set_value(pw, window, cx));
                        app.switch_endpoint(endpoint, window, cx);
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(err);
                    }
                    Err(err) => {
                        app.status_banner = Some(format!("Daemon launcher interrupted: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn switch_endpoint(&mut self, endpoint: Endpoint, window: &mut Window, cx: &mut Context<Self>) {
        self.generation += 1;
        self.client = RedcodeClient::new(endpoint);
        self.connection = ConnectionState::Connecting;
        self.sse_connected = false;
        self.sessions.clear();
        self.open_tabs.clear();
        self.selected_session_id = None;
        self.active_session = ActiveSessionData::default();
        self.form_drafts.clear();
        self.expanded_work.clear();
        self.workers = None;
        self.harnesses = None;
        self.latest_invite = None;
        self.status_banner = None;
        cx.notify();
        self.refresh_all(window, cx);
        self.start_sse_loop(window, cx);
    }

    pub fn refresh_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let generation = self.generation;
        let selected = self.selected_session_id.clone();

        let task = self.runtime.spawn(async move {
            let info = client.server_info().await?;
            let sessions = client.list_sessions().await.unwrap_or_default();
            let workers = client.list_workers().await.ok();
            let harnesses = client.list_harnesses().await.ok();
            Ok::<_, redcode_client::ClientError>((info, sessions, workers, harnesses))
        });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match result {
                    Ok(Ok((info, sessions, workers, harnesses))) => {
                        app.connection = ConnectionState::Connected(info);
                        app.sessions = sessions;
                        app.workers = workers;
                        app.harnesses = harnesses;
                        app.status_banner = None;

                        // Prune persisted tabs that no longer exist on the server.
                        app.open_tabs
                            .retain(|id| app.sessions.iter().any(|s| &s.id == id));
                        if app.open_tabs.is_empty() {
                            for s in app.sessions.iter().take(5) {
                                app.open_tabs.push(s.id.clone());
                            }
                        }

                        let target = selected
                            .filter(|id| app.sessions.iter().any(|s| &s.id == id))
                            .or_else(|| app.open_tabs.first().cloned())
                            .or_else(|| app.sessions.first().map(|s| s.id.clone()));
                        if let Some(id) = target {
                            app.select_session(id, window, cx);
                        }
                    }
                    Ok(Err(err)) => {
                        app.connection = ConnectionState::Disconnected(err.to_string());
                        app.status_banner = Some(format!(
                            "Could not reach {}. Click Start Daemon or open Settings.",
                            app.client.endpoint().url
                        ));
                    }
                    Err(err) => {
                        app.connection = ConnectionState::Disconnected(err.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn select_session(
        &mut self,
        session_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_session_inner(session_id, true, window, cx);
    }

    fn select_session_inner(
        &mut self,
        session_id: String,
        record_history: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected_session_id.as_deref() != Some(session_id.as_str()) {
            self.form_drafts.clear();
            self.expanded_work.clear();
            self.active_session.terminals.clear();
            if record_history {
                if let Some(idx) = self.nav_cursor {
                    self.nav_history.truncate(idx + 1);
                }
                if self.nav_history.last().map(String::as_str) != Some(session_id.as_str()) {
                    self.nav_history.push(session_id.clone());
                    self.nav_cursor = Some(self.nav_history.len() - 1);
                }
            }
        }
        if !self.open_tabs.iter().any(|id| id == &session_id) {
            self.open_tabs.push(session_id.clone());
            if self.open_tabs.len() > 8 {
                self.open_tabs.remove(0);
            }
        }
        self.selected_session_id = Some(session_id.clone());
        self.active_session.loading = true;
        self.page = Page::Threads;
        self.persist_prefs();
        cx.notify();
        self.reload_active_session(session_id, window, cx);
    }

    pub fn reload_active_session(
        &mut self,
        session_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();

        let task = self.runtime.spawn(async move {
            let messages = client.list_messages(&sid).await?;
            let forms = client.list_forms(&sid).await.unwrap_or_default();
            let permissions = client.list_permissions(&sid).await.unwrap_or_default();
            let diffs = client.list_session_diffs(&sid).await.unwrap_or_default();
            Ok::<_, redcode_client::ClientError>((messages, forms, permissions, diffs))
        });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation
                    || app.selected_session_id.as_deref() != Some(session_id.as_str())
                {
                    return;
                }
                app.active_session.loading = false;
                match result {
                    Ok(Ok((messages, forms, permissions, diffs))) => {
                        app.sync_form_drafts(&forms, window, cx);
                        app.active_session.messages = messages;
                        app.active_session.forms = forms;
                        app.active_session.permissions = permissions;
                        app.active_session.diffs = diffs;
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Failed to load session: {err}"));
                    }
                    Err(err) => {
                        app.status_banner = Some(format!("Session task stopped: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn sync_form_drafts(
        &mut self,
        forms: &[redcode_client::FormInfo],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let active_ids: BTreeSet<&str> = forms.iter().map(|f| f.id.as_str()).collect();
        self.form_drafts
            .retain(|id, _| active_ids.contains(id.as_str()));
        for form in forms {
            if !self.form_drafts.contains_key(&form.id) {
                let draft = FormDraft::new(form, window, cx);
                self.form_drafts.insert(form.id.clone(), draft);
            }
        }
    }

    pub fn active_directory(&self, cx: &App) -> String {
        self.selected_session_id
            .as_deref()
            .and_then(|id| self.sessions.iter().find(|s| s.id == id))
            .map(|s| s.location.directory.clone())
            .or_else(|| self.sessions.first().map(|s| s.location.directory.clone()))
            .unwrap_or_else(|| self.new_session_dir_input.read(cx).value().trim().to_owned())
    }

    pub fn choose_project_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chooser = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open project folder in Redcode".into()),
        });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(Some(paths))) = chooser.await
                && let Some(path) = paths.into_iter().next()
            {
                let dir = path.display().to_string();
                let _ = owner.update_in(cx, |app, window, cx| {
                    app.new_session_dir_input
                        .update(cx, |field, cx| field.set_value(dir.clone(), window, cx));
                    app.create_session_in(Some(dir), None, window, cx);
                });
            }
        })
        .detach();
    }

    pub fn create_session_in(
        &mut self,
        directory: Option<String>,
        agent: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = directory
            .filter(|d| !d.trim().is_empty())
            .unwrap_or_else(|| self.active_directory(cx));
        if dir.is_empty() {
            self.status_banner = Some("Choose a project folder to create a session.".into());
            cx.notify();
            return;
        }
        let client = self.client.clone();
        let generation = self.generation;
        let title = if agent == Some("review") {
            Some("Autonomous PR Review".to_owned())
        } else {
            None
        };
        let task = self
            .runtime
            .spawn(async move { client.create_session(&dir, title.as_deref(), agent).await });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match result {
                    Ok(Ok(created)) => {
                        let id = created.id.clone();
                        app.sessions.insert(0, created);
                        app.status_banner = None;
                        app.select_session(id, window, cx);
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Could not create session: {err}"));
                    }
                    Err(err) => {
                        app.status_banner = Some(format!("Create session interrupted: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn send_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session_id) = self.selected_session_id.clone() else {
            self.status_banner = Some("Select or create a session first.".into());
            cx.notify();
            return;
        };
        let text = self.composer_input.read(cx).value().trim().to_owned();
        if text.is_empty() || self.active_session.sending {
            return;
        }
        self.active_session.sending = true;
        self.composer_input
            .update(cx, |field, cx| field.set_value("", window, cx));
        cx.notify();

        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.send_prompt(&sid, &text).await });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                app.active_session.sending = false;
                match result {
                    Ok(Ok(())) => {
                        app.status_banner = None;
                        app.reload_active_session(session_id, window, cx);
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Failed to send prompt: {err}"));
                    }
                    Err(err) => {
                        app.status_banner = Some(format!("Prompt task stopped: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn interrupt_active_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session_id) = self.selected_session_id.clone() else {
            return;
        };
        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.interrupt_session(&sid).await });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match result {
                    Ok(Ok(interrupted)) => {
                        app.status_banner = Some(if interrupted {
                            "Interrupted active execution.".into()
                        } else {
                            "Session is idle.".into()
                        });
                        app.reload_active_session(session_id, window, cx);
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Interrupt failed: {err}"));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn reply_permission(
        &mut self,
        request_id: String,
        decision: PermissionReply,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session_id) = self.selected_session_id.clone() else {
            return;
        };
        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.reply_permission(&sid, &request_id, decision).await });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match result {
                    Ok(Ok(())) => {
                        app.reload_active_session(session_id, window, cx);
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Permission reply failed: {err}"));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn set_form_string(
        &mut self,
        form_id: &str,
        key: String,
        value: String,
        cx: &mut Context<Self>,
    ) {
        if let Some(draft) = self.form_drafts.get_mut(form_id) {
            draft.values.strings.insert(key, value);
            cx.notify();
        }
    }

    pub fn toggle_form_bool(&mut self, form_id: &str, key: String, cx: &mut Context<Self>) {
        if let Some(draft) = self.form_drafts.get_mut(form_id) {
            let next = !draft.values.bools.get(&key).copied().unwrap_or(false);
            draft.values.bools.insert(key, next);
            cx.notify();
        }
    }

    pub fn toggle_form_multiselect(
        &mut self,
        form_id: &str,
        key: String,
        value: String,
        cx: &mut Context<Self>,
    ) {
        if let Some(draft) = self.form_drafts.get_mut(form_id) {
            let entry = draft.values.multiselects.entry(key).or_default();
            if !entry.remove(&value) {
                entry.insert(value);
            }
            cx.notify();
        }
    }

    pub fn submit_form(&mut self, form_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session_id) = self.selected_session_id.clone() else {
            return;
        };
        let Some(form) = self
            .active_session
            .forms
            .iter()
            .find(|f| f.id == form_id)
            .cloned()
        else {
            return;
        };
        let Some(draft) = self.form_drafts.get(&form_id) else {
            return;
        };
        let answer = match draft.build_answer(&form, cx) {
            Ok(ans) => ans,
            Err(msg) => {
                self.status_banner = Some(msg);
                cx.notify();
                return;
            }
        };

        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let fid = form_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.reply_form(&sid, &fid, &answer).await });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match result {
                    Ok(Ok(())) => {
                        app.status_banner = None;
                        app.form_drafts.remove(&form_id);
                        app.reload_active_session(session_id, window, cx);
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Form submission failed: {err}"));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn cancel_form(&mut self, form_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session_id) = self.selected_session_id.clone() else {
            return;
        };
        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let fid = form_id.clone();
        let task = self.runtime.spawn(async move {
            client
                .cancel_form(&sid, &fid, Some("Dismissed from GPUI desktop"))
                .await
        });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match result {
                    Ok(Ok(())) => {
                        app.form_drafts.remove(&form_id);
                        app.reload_active_session(session_id, window, cx);
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Could not cancel form: {err}"));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn reply_checkpoint(
        &mut self,
        form_id: String,
        decision: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session_id) = self.selected_session_id.clone() else {
            return;
        };
        let mut answer = BTreeMap::new();
        answer.insert("decision".to_owned(), json!(decision));
        if let Some(note) = self
            .form_drafts
            .get(&form_id)
            .and_then(|d| d.checkpoint_note_text(cx))
        {
            answer.insert("note".to_owned(), json!(note));
        }

        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let fid = form_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.reply_form(&sid, &fid, &answer).await });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match result {
                    Ok(Ok(())) => {
                        app.status_banner = None;
                        app.form_drafts.remove(&form_id);
                        app.reload_active_session(session_id, window, cx);
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Checkpoint reply failed: {err}"));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn run_terminal_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let directory = self.active_directory(cx);
        if directory.is_empty() {
            self.status_banner = Some("Select a session to run terminal commands.".into());
            cx.notify();
            return;
        }
        let command = self.terminal_cmd_input.read(cx).value().trim().to_owned();
        if command.is_empty() {
            return;
        }
        self.terminal_cmd_input
            .update(cx, |field, cx| field.set_value("", window, cx));

        let client = self.client.clone();
        let generation = self.generation;
        let dir = directory.clone();
        let cmd_for_api = command.clone();
        let spawn_task = self
            .runtime
            .spawn(async move { client.run_shell(&dir, &cmd_for_api).await });

        cx.spawn_in(window, async move |owner, cx| {
            let result = spawn_task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match result {
                    Ok(Ok(info)) => {
                        let shell_id = info.id.clone();
                        app.active_session.terminals.insert(
                            0,
                            TerminalEntry {
                                id: info.id,
                                command: info.command,
                                status: info.status,
                                exit_code: info.exit,
                                output: String::new(),
                                cursor: 0,
                            },
                        );
                        app.poll_terminal_output(directory, shell_id, window, cx);
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Failed to start shell command: {err}"));
                    }
                    Err(err) => {
                        app.status_banner = Some(format!("Shell task stopped: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn poll_terminal_output(
        &mut self,
        directory: String,
        shell_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let generation = self.generation;
        let (tx, mut rx) = mpsc::unbounded_channel();
        let sid = shell_id.clone();
        let dir = directory.clone();

        let poller = self.runtime.spawn(async move {
            let mut cursor: u64 = 0;
            for _ in 0..240 {
                let info = client.get_shell(&dir, &sid).await.ok();
                let out = client.shell_output(&dir, &sid, cursor, 65536).await.ok();
                if let Some(ref o) = out {
                    cursor = o.cursor;
                }
                let done = info.as_ref().is_some_and(|i| i.status != "running")
                    && out.as_ref().is_none_or(|o| o.cursor >= o.size);
                if tx.send((info, out)).is_err() || done {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        });
        let abort = AbortOnDrop(poller.abort_handle());

        cx.spawn_in(window, async move |owner, cx| {
            let _abort = abort;
            while let Some((info, out)) = rx.recv().await {
                let alive = owner.update_in(cx, |app, _, cx| {
                    if app.generation != generation {
                        return false;
                    }
                    if let Some(entry) = app
                        .active_session
                        .terminals
                        .iter_mut()
                        .find(|t| t.id == shell_id)
                    {
                        if let Some(i) = info {
                            entry.status = i.status;
                            entry.exit_code = i.exit;
                        }
                        if let Some(o) = out {
                            if !o.output.is_empty() {
                                entry.output.push_str(&o.output);
                            }
                            entry.cursor = o.cursor;
                        }
                        cx.notify();
                        true
                    } else {
                        false
                    }
                });
                if !matches!(alive, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn kill_terminal(&mut self, shell_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let directory = self.active_directory(cx);
        if directory.is_empty() {
            return;
        }
        let client = self.client.clone();
        let sid = shell_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.kill_shell(&directory, &sid).await });

        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(())) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if let Some(entry) = app
                        .active_session
                        .terminals
                        .iter_mut()
                        .find(|t| t.id == shell_id)
                    {
                        entry.status = "killed".into();
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn generate_worker_invite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.invite_id_input.read(cx).value().trim().to_owned();
        if id.is_empty() {
            self.status_banner = Some("Enter a worker ID (e.g. rpi-01).".into());
            cx.notify();
            return;
        }
        let tags: Vec<String> = self
            .invite_tags_input
            .read(cx)
            .value()
            .split(',')
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty())
            .collect();
        let client = self.client.clone();
        let generation = self.generation;
        let task = self
            .runtime
            .spawn(async move { client.invite_worker(&id, &tags).await });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, _, cx| {
                if app.generation != generation {
                    return;
                }
                match result {
                    Ok(Ok(invite)) => {
                        app.latest_invite = Some(invite);
                        app.status_banner = Some(
                            "Reverse-tunnel invitation ready. Copy the command below for your K8s / NAT host."
                                .into(),
                        );
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Failed to create worker invite: {err}"));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn copy_text(&mut self, text: String, label: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.status_banner = Some(format!("Copied {label} to clipboard."));
        cx.notify();
    }

    pub fn build_palette_actions(&self, cx: &mut Context<Self>) -> Vec<MenuAction> {
        let entity = cx.entity().downgrade();
        fn make(
            entity: &WeakEntity<RedcodeDesktop>,
            label: &str,
            keywords: &[&str],
            f: impl Fn(&mut RedcodeDesktop, &mut Window, &mut Context<RedcodeDesktop>) + 'static,
        ) -> MenuAction {
            let weak = entity.clone();
            MenuAction::new(label.to_owned(), move |window, cx| {
                let _ = weak.update(cx, |app, cx| f(app, window, cx));
            })
            .keywords(keywords.iter().copied())
        }

        let mut actions = vec![
            make(&entity, "New Session", &["thread", "create", "chat"], |app, w, cx| {
                app.create_session_in(None, None, w, cx);
            }),
            make(
                &entity,
                "Open Project Folder…",
                &["folder", "directory", "project", "open"],
                |app, w, cx| {
                    app.choose_project_folder(w, cx);
                },
            ),
            make(
                &entity,
                "New Autonomous PR Review",
                &["review", "pr", "audit", "read-only"],
                |app, w, cx| {
                    app.create_session_in(None, Some("review"), w, cx);
                },
            ),
            make(
                &entity,
                "Reopen Closed Tab (Ctrl+Shift+T)",
                &["tab", "reopen", "undo"],
                |app, w, cx| {
                    app.reopen_closed_tab(w, cx);
                },
            ),
            make(
                &entity,
                "Toggle Sidebar",
                &["left", "panel", "sessions"],
                |app, _, cx| {
                    app.toggle_sidebar(cx);
                },
            ),
            make(
                &entity,
                "Toggle Inspector Panel",
                &["right", "review", "diff"],
                |app, _, cx| {
                    app.toggle_inspector(cx);
                },
            ),
            make(
                &entity,
                "Inspector: Review (Diff)",
                &["diff", "git", "review"],
                |app, _, cx| {
                    app.page = Page::Threads;
                    app.set_inspector_tab(InspectorTab::Changes, cx);
                },
            ),
            make(
                &entity,
                "Inspector: Terminal",
                &["shell", "bash", "cmd"],
                |app, _, cx| {
                    app.page = Page::Threads;
                    app.set_inspector_tab(InspectorTab::Terminal, cx);
                },
            ),
            make(
                &entity,
                "Go to Server & Workers",
                &["workers", "k8s", "tunnel"],
                |app, _, cx| {
                    app.page = Page::Workers;
                    cx.notify();
                },
            ),
            make(
                &entity,
                "Go to Agents & Harnesses",
                &["acp", "claude", "codex"],
                |app, _, cx| {
                    app.page = Page::Harnesses;
                    cx.notify();
                },
            ),
            make(
                &entity,
                "Go to Settings",
                &["settings", "density", "motion", "theme"],
                |app, _, cx| {
                    app.page = Page::Connection;
                    cx.notify();
                },
            ),
            make(
                &entity,
                "Toggle Light / Dark Theme",
                &["scheme", "dark", "light"],
                |app, _, cx| {
                    app.toggle_scheme(cx);
                },
            ),
            make(&entity, "Refresh All", &["reload", "sync"], |app, w, cx| {
                app.refresh_all(w, cx);
            }),
            make(
                &entity,
                "Start Local Daemon (:35555)",
                &["daemon", "start", "serve"],
                |app, w, cx| {
                    app.start_local_daemon(w, cx);
                },
            ),
            make(
                &entity,
                "Interrupt Active Session",
                &["stop", "cancel"],
                |app, w, cx| {
                    app.interrupt_active_session(w, cx);
                },
            ),
        ];

        for session in self.sessions.iter().take(12) {
            let sid = session.id.clone();
            let title = session_display_title(session);
            let weak = entity.clone();
            actions.push(
                MenuAction::new(format!("Session: {title}"), move |window, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.select_session(sid.clone(), window, cx);
                    });
                })
                .keywords([session.location.directory.as_str(), session.id.as_str()]),
            );
        }

        actions
    }

    fn start_sse_loop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let generation = self.generation;
        let (tx, mut rx) = mpsc::unbounded_channel();

        let stream_handle = self.runtime.spawn(async move {
            loop {
                let _ = client.stream_events(tx.clone()).await;
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            }
        });
        let abort = AbortOnDrop(stream_handle.abort_handle());

        self.sse_task = Some(cx.spawn_in(window, async move |owner, cx| {
            let _abort_on_drop = abort;
            while let Some(event) = rx.recv().await {
                let (refresh_session, refresh_workers, refresh_harnesses) =
                    sse_event_targets(event.event.as_deref(), &event.data);
                let alive = owner.update_in(cx, |app, window, cx| {
                    if app.generation != generation {
                        return false;
                    }
                    if !app.sse_connected {
                        app.sse_connected = true;
                        cx.notify();
                    }
                    if refresh_session
                        && let Some(sid) = app.selected_session_id.clone()
                    {
                        app.reload_active_session(sid, window, cx);
                    }
                    if refresh_workers || refresh_harnesses {
                        app.refresh_fleet(window, cx);
                    }
                    true
                });
                if !matches!(alive, Ok(true)) {
                    break;
                }
            }
        }));
    }

    fn refresh_fleet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let generation = self.generation;
        let task = self.runtime.spawn(async move {
            let workers = client.list_workers().await.ok();
            let harnesses = client.list_harnesses().await.ok();
            (workers, harnesses)
        });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok((workers, harnesses)) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if app.generation != generation {
                        return;
                    }
                    if workers.is_some() {
                        app.workers = workers;
                    }
                    if harnesses.is_some() {
                        app.harnesses = harnesses;
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }
}
