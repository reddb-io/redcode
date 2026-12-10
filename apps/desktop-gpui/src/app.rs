//! Interactive GPUI root view state and async daemon bridge for `redcode-desktop`.

use crate::state::{
    ActiveSessionData, ConnectionState, Page, sse_event_targets,
};
use redcode_client::{
    Endpoint, HarnessSnapshot, PermissionReply, RedcodeClient, SessionInfo, WorkerInvitation,
    WorkerSnapshot,
};
use reddb_design_system_gpui::gpui::{
    component::input::InputState,
    *,
};
use reddb_design_system_gpui::{Appearance, Scheme};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;

actions!(redcode_desktop, [SendPrompt, RefreshAll, InterruptSession]);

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
    pub page: Page,
    pub connection: ConnectionState,
    pub sse_connected: bool,
    pub status_banner: Option<String>,
    pub sessions: Vec<SessionInfo>,
    pub selected_session_id: Option<String>,
    pub active_session: ActiveSessionData,
    pub workers: Option<WorkerSnapshot>,
    pub harnesses: Option<HarnessSnapshot>,
    pub latest_invite: Option<WorkerInvitation>,
    pub composer_input: Entity<InputState>,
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
                .placeholder("Ask Redcode… (Ctrl+Enter to send)")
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

        let mut app = Self {
            skin,
            runtime,
            client: RedcodeClient::new(endpoint),
            page: Page::Threads,
            connection: ConnectionState::Connecting,
            sse_connected: false,
            status_banner: None,
            sessions: Vec::new(),
            selected_session_id: None,
            active_session: ActiveSessionData::default(),
            workers: None,
            harnesses: None,
            latest_invite: None,
            composer_input,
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

    pub fn toggle_scheme(&mut self, cx: &mut Context<Self>) {
        let next = match self.skin.scheme() {
            Scheme::Dark => Scheme::Light,
            Scheme::Light => Scheme::Dark,
        };
        self.skin.set_scheme(next, cx);
        cx.notify();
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

    fn switch_endpoint(&mut self, endpoint: Endpoint, window: &mut Window, cx: &mut Context<Self>) {
        self.generation += 1;
        self.client = RedcodeClient::new(endpoint);
        self.connection = ConnectionState::Connecting;
        self.sse_connected = false;
        self.sessions.clear();
        self.selected_session_id = None;
        self.active_session = ActiveSessionData::default();
        self.workers = None;
        self.harnesses = None;
        self.latest_invite = None;
        self.status_banner = Some(format!("Connecting to {}…", self.client.endpoint().url));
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

                        let target = selected
                            .filter(|id| app.sessions.iter().any(|s| &s.id == id))
                            .or_else(|| app.sessions.first().map(|s| s.id.clone()));
                        if let Some(id) = target {
                            app.select_session(id, window, cx);
                        }
                    }
                    Ok(Err(err)) => {
                        app.connection = ConnectionState::Disconnected(err.to_string());
                        app.status_banner = Some(format!(
                            "Could not reach {}. Start `redcode serve --service` or update the URL in Connection.",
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

    pub fn select_session(&mut self, session_id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.selected_session_id = Some(session_id.clone());
        self.active_session.loading = true;
        self.page = Page::Threads;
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
            Ok::<_, redcode_client::ClientError>((messages, forms, permissions))
        });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, _, cx| {
                if app.generation != generation
                    || app.selected_session_id.as_deref() != Some(session_id.as_str())
                {
                    return;
                }
                app.active_session.loading = false;
                match result {
                    Ok(Ok((messages, forms, permissions))) => {
                        app.active_session.messages = messages;
                        app.active_session.forms = forms;
                        app.active_session.permissions = permissions;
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

    pub fn create_new_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let directory = self.new_session_dir_input.read(cx).value().trim().to_owned();
        if directory.is_empty() {
            self.status_banner = Some("Enter a directory path to create a session.".into());
            cx.notify();
            return;
        }
        let client = self.client.clone();
        let generation = self.generation;
        let task = self
            .runtime
            .spawn(async move { client.create_session(&directory, None, None).await });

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
                            "Session was already idle.".into()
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
        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.reply_form(&sid, &form_id, &answer).await });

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
                        app.status_banner = Some(format!("Checkpoint reply failed: {err}"));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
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
                            "Reverse-tunnel invitation generated. Run the command on your K8s / NAT worker."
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

    pub fn checkpoint_summary(form: &redcode_client::FormInfo) -> String {
        form.metadata
            .get("summary")
            .and_then(Value::as_str)
            .unwrap_or("Review the proposed action before continuing.")
            .to_owned()
    }
}
