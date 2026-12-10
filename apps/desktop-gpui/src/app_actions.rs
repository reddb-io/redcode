//! M2–M7 interactive actions & daemon async loaders on `RedcodeDesktop`.

use crate::app::{AbortOnDrop, RedcodeDesktop};
use crate::composer::{apply_mention_completion, attachment_from_path};
use crate::persistence::SavedServer;
use crate::state::{
    AgentsView, BtwMessage, InspectorTab, PtyTabState, ReviewComment, SettingsSection,
    SseDebugEntry,
};
use redcode_client::{Endpoint, PromptDelivery, build_pty_ws_url, run_pty_websocket};
use reddb_design_system_gpui::gpui::*;
use tokio::sync::mpsc;

impl RedcodeDesktop {
    pub fn reply_permission_for_session(
        &mut self,
        session_id: String,
        request_id: String,
        decision: redcode_client::PermissionReply,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.reply_permission(&sid, &request_id, decision).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(())) => {
                        if app.selected_session_id.as_deref() == Some(session_id.as_str()) {
                            app.reload_active_session(session_id, window, cx);
                        } else {
                            app.load_agents_view_data(AgentsView::Inbox, window, cx);
                        }
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Permission reply failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Permission task stopped: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn record_sse_debug(&mut self, raw: &str) {
        self.sse_seq += 1;
        let event_type = serde_json::from_str::<serde_json::Value>(raw)
            .ok()
            .and_then(|v| v.get("type").and_then(|t| t.as_str()).map(str::to_owned))
            .unwrap_or_else(|| "event".into());
        let preview: String = raw.chars().take(120).collect();
        self.sse_debug_log.push(SseDebugEntry {
            seq: self.sse_seq,
            event_type,
            preview,
            raw_json: raw.to_owned(),
        });
        if self.sse_debug_log.len() > 120 {
            self.sse_debug_log.remove(0);
        }
    }

    // ---------- M2: Power Composer actions ----------

    pub fn prompt_history_prev(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(prev) = self.prompt_history.previous().map(str::to_owned) {
            self.composer_input
                .update(cx, |f, cx| f.set_value(prev, window, cx));
            cx.notify();
        }
    }

    pub fn prompt_history_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(next) = self.prompt_history.next().map(str::to_owned) {
            self.composer_input
                .update(cx, |f, cx| f.set_value(next, window, cx));
            cx.notify();
        }
    }

    pub fn apply_slash_completion(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if name == "goal" {
            self.goal_dialog_open = true;
            self.composer_input
                .update(cx, |f, cx| f.set_value("", window, cx));
            if let Some(sid) = self.selected_session_id.clone() {
                self.reload_session_goal(sid, window, cx);
            }
            cx.notify();
            return;
        }
        self.composer_input
            .update(cx, |f, cx| f.set_value(format!("/{name} "), window, cx));
        cx.notify();
    }

    pub fn apply_mention_item(
        &mut self,
        insert_text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.composer_input.read(cx).value().to_string();
        let next = apply_mention_completion(&current, &insert_text);
        self.composer_input
            .update(cx, |f, cx| f.set_value(next, window, cx));
        cx.notify();
    }

    pub fn pick_composer_attachments(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chooser = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Attach files or images to prompt".into()),
        });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(Some(paths))) = chooser.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    for p in paths {
                        let att = attachment_from_path(&p);
                        if !app.composer_attachments.iter().any(|a| a.path == att.path) {
                            app.composer_attachments.push(att);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn remove_composer_attachment(&mut self, path: &str, cx: &mut Context<Self>) {
        self.composer_attachments.retain(|a| a.path != path);
        cx.notify();
    }

    pub fn toggle_delivery_mode(&mut self, cx: &mut Context<Self>) {
        self.delivery_mode = match self.delivery_mode {
            PromptDelivery::Queue => PromptDelivery::Steer,
            PromptDelivery::Steer => PromptDelivery::Queue,
        };
        cx.notify();
    }

    pub fn reload_session_inbox(
        &mut self,
        session_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let task = self.runtime.spawn(async move { client.list_inbox(&sid).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(items)) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if app.generation == generation
                        && app.selected_session_id.as_deref() == Some(session_id.as_str())
                    {
                        app.active_session.inbox = items;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub fn cancel_inbox_item(
        &mut self,
        inbox_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(sid) = self.selected_session_id.clone() else {
            return;
        };
        let client = self.client.clone();
        let sid_req = sid.clone();
        let task = self
            .runtime
            .spawn(async move { client.cancel_inbox_item(&sid_req, &inbox_id).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(())) = task.await {
                let _ = owner.update_in(cx, |app, w, cx| {
                    app.reload_session_inbox(sid, w, cx);
                });
            }
        })
        .detach();
    }

    pub fn promote_inbox_to_steer(
        &mut self,
        inbox_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(sid) = self.selected_session_id.clone() else {
            return;
        };
        let client = self.client.clone();
        let sid_req = sid.clone();
        let task = self.runtime.spawn(async move {
            client
                .update_inbox_delivery(&sid_req, &inbox_id, PromptDelivery::Steer)
                .await
        });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(())) = task.await {
                let _ = owner.update_in(cx, |app, w, cx| {
                    app.reload_session_inbox(sid, w, cx);
                });
            }
        })
        .detach();
    }

    pub fn reload_session_goal(
        &mut self,
        session_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let task = self.runtime.spawn(async move { client.get_goal(&sid).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(goal)) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if app.generation == generation
                        && app.selected_session_id.as_deref() == Some(session_id.as_str())
                    {
                        app.active_session.goal = Some(goal);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub fn start_session_goal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sid) = self.selected_session_id.clone() else {
            return;
        };
        let goal = self.goal_input.read(cx).value().trim().to_owned();
        if goal.is_empty() {
            return;
        }
        self.goal_input
            .update(cx, |f, cx| f.set_value("", window, cx));
        let client = self.client.clone();
        let sid_req = sid.clone();
        let task = self
            .runtime
            .spawn(async move { client.start_goal(&sid_req, &goal, Some(20)).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(())) => {
                        app.status_banner = Some("Autonomous /goal started.".into());
                        app.reload_session_goal(sid, w, cx);
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Failed to start /goal: {err}"));
                    }
                    Err(err) => {
                        app.status_banner = Some(format!("/goal task stopped: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn control_session_goal(
        &mut self,
        action: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(sid) = self.selected_session_id.clone() else {
            return;
        };
        let client = self.client.clone();
        let sid_req = sid.clone();
        let task = self
            .runtime
            .spawn(async move { client.control_goal(&sid_req, action).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(())) = task.await {
                let _ = owner.update_in(cx, |app, w, cx| {
                    app.reload_session_goal(sid, w, cx);
                });
            }
        })
        .detach();
    }

    pub fn compact_active_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sid) = self.selected_session_id.clone() else {
            return;
        };
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.compact_session(&sid).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, _, cx| {
                match res {
                    Ok(Ok(())) => app.status_banner = Some("Context compaction requested.".into()),
                    Ok(Err(e)) => app.status_banner = Some(format!("Compaction failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Compaction interrupted: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn export_active_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sid) = self.selected_session_id.clone() else {
            return;
        };
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.export_session(&sid).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(val)) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    let pretty = serde_json::to_string_pretty(&val).unwrap_or_default();
                    cx.write_to_clipboard(ClipboardItem::new_string(pretty));
                    app.status_banner = Some("Session JSON exported to clipboard.".into());
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn share_active_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sid) = self.selected_session_id.clone() else {
            return;
        };
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.share_session(&sid).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, _, cx| {
                match res {
                    Ok(Ok(val)) => {
                        let url = val
                            .get("data")
                            .and_then(|d| d.get("url"))
                            .and_then(|u| u.as_str())
                            .unwrap_or("Shared");
                        cx.write_to_clipboard(ClipboardItem::new_string(url.to_owned()));
                        app.status_banner = Some(format!("Session shared & copied: {url}"));
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Share failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Share interrupted: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ---------- M3 + M4: Right Workbench Extensions ----------

    pub fn open_inspector_ext(
        &mut self,
        tab: InspectorTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.open_inspector_tabs.contains(&tab) {
            self.open_inspector_tabs.push(tab);
        }
        self.inspector_open = true;
        self.inspector_tab = tab;
        self.workbench_launcher_open = false;
        self.persist_prefs();
        self.load_inspector_tab_data(tab, window, cx);
        cx.notify();
    }

    pub fn toggle_inspector_ext(
        &mut self,
        tab: InspectorTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.inspector_open && !self.workbench_launcher_open && self.inspector_tab == tab {
            self.inspector_open = false;
            self.persist_prefs();
            cx.notify();
        } else {
            self.open_inspector_ext(tab, window, cx);
        }
    }

    pub fn close_inspector_ext(&mut self, tab: InspectorTab, cx: &mut Context<Self>) {
        if self.open_inspector_tabs.len() <= 1 {
            return;
        }
        self.open_inspector_tabs.retain(|t| *t != tab);
        if self.inspector_tab == tab
            && let Some(&first) = self.open_inspector_tabs.first()
        {
            self.inspector_tab = first;
        }
        self.persist_prefs();
        cx.notify();
    }

    pub fn load_inspector_tab_data(
        &mut self,
        tab: InspectorTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = self.active_directory(cx);
        let sid = self.selected_session_id.clone();
        let client = self.client.clone();
        let generation = self.generation;

        match tab {
            InspectorTab::File => {
                let path = self.active_session.fs_path.clone();
                let task = self.runtime.spawn(async move {
                    client
                        .fs_list(&dir, if path.is_empty() { None } else { Some(&path) })
                        .await
                });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok(Ok(entries)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                app.active_session.fs_entries = entries;
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            InspectorTab::Context => {
                if let Some(sid) = sid {
                    let task = self
                        .runtime
                        .spawn(async move { client.list_context_messages(&sid).await });
                    cx.spawn_in(window, async move |owner, cx| {
                        if let Ok(Ok(msgs)) = task.await {
                            let _ = owner.update_in(cx, |app, _, cx| {
                                if app.generation == generation {
                                    app.active_session.context_messages = msgs;
                                    cx.notify();
                                }
                            });
                        }
                    })
                    .detach();
                }
            }
            InspectorTab::Details => {
                if let Some(sid) = sid {
                    let task = self
                        .runtime
                        .spawn(async move { client.list_artifacts(&sid).await });
                    cx.spawn_in(window, async move |owner, cx| {
                        if let Ok(Ok(arts)) = task.await {
                            let _ = owner.update_in(cx, |app, _, cx| {
                                if app.generation == generation {
                                    app.active_session.artifacts = arts;
                                    cx.notify();
                                }
                            });
                        }
                    })
                    .detach();
                }
            }
            InspectorTab::Execution => {
                if let Some(sid) = sid {
                    let task = self.runtime.spawn(async move {
                        let graph = client.execution_graph(&sid).await.ok();
                        let monitors = client.list_monitors(&sid).await.unwrap_or_default();
                        (graph, monitors)
                    });
                    cx.spawn_in(window, async move |owner, cx| {
                        if let Ok((graph, monitors)) = task.await {
                            let _ = owner.update_in(cx, |app, _, cx| {
                                if app.generation == generation {
                                    app.active_session.execution_graph = graph;
                                    app.active_session.monitors = monitors;
                                    cx.notify();
                                }
                            });
                        }
                    })
                    .detach();
                }
            }
            InspectorTab::Delivery => {
                let task = self.runtime.spawn(async move {
                    let vcs = client.vcs_status(&dir).await.ok();
                    let wts = client.list_worktrees(&dir).await.unwrap_or_default();
                    (vcs, wts)
                });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok((vcs, wts)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                app.active_session.vcs = vcs;
                                app.worktrees = wts;
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            InspectorTab::Creator => {
                let task = self.runtime.spawn(async move {
                    let comps = client
                        .list_creator_components(&dir)
                        .await
                        .unwrap_or_default();
                    let plugs = client.list_creator_plugins(&dir).await.unwrap_or_default();
                    (comps, plugs)
                });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok((comps, plugs)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                app.active_session.creator_components = comps;
                                app.active_session.creator_plugins = plugs;
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            InspectorTab::Design => {
                if let Some(sid) = sid {
                    let task = self
                        .runtime
                        .spawn(async move { client.list_designs(&sid).await });
                    cx.spawn_in(window, async move |owner, cx| {
                        if let Ok(Ok(designs)) = task.await {
                            let _ = owner.update_in(cx, |app, _, cx| {
                                if app.generation == generation {
                                    app.active_session.designs = designs;
                                    cx.notify();
                                }
                            });
                        }
                    })
                    .detach();
                }
            }
            InspectorTab::Import => {
                let task = self.runtime.spawn(async move {
                    let sources = client.list_foreign_sources().await.unwrap_or_default();
                    let sessions = client.list_foreign_sessions().await.unwrap_or_default();
                    (sources, sessions)
                });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok((sources, sessions)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                app.active_session.foreign_sources = sources;
                                app.active_session.foreign_sessions = sessions;
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            InspectorTab::Pairing => {
                let task = self
                    .runtime
                    .spawn(async move { client.remote_access_status().await });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok(Ok(ra)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                app.active_session.remote_access = Some(ra);
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            InspectorTab::Terminal => {
                let task = self.runtime.spawn(async move { client.list_ptys(&dir).await });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok(Ok(ptys)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                for info in ptys {
                                    if !app.active_session.ptys.iter().any(|p| p.info.id == info.id)
                                    {
                                        app.active_session.ptys.push(PtyTabState {
                                            info,
                                            output: String::new(),
                                            connected: false,
                                            stdin_tx: None,
                                        });
                                    }
                                }
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            _ => {}
        }
    }

    // ---------- M3: Review line comments -> Composer ----------

    pub fn add_review_comment(&mut self, file: String, window: &mut Window, cx: &mut Context<Self>) {
        let body = self.review_comment_input.read(cx).value().trim().to_owned();
        if body.is_empty() {
            return;
        }
        self.review_comment_input
            .update(cx, |f, cx| f.set_value("", window, cx));
        self.active_session.review_comments.push(ReviewComment {
            file,
            line: None,
            body,
        });
        cx.notify();
    }

    pub fn send_review_comments_to_composer(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.active_session.review_comments.is_empty() {
            return;
        }
        let mut draft = String::from("Please address these review comments:\n");
        for c in &self.active_session.review_comments {
            match c.line {
                Some(ln) => draft.push_str(&format!("- `{}:{}`: {}\n", c.file, ln, c.body)),
                None => draft.push_str(&format!("- `{}`: {}\n", c.file, c.body)),
            }
        }
        self.active_session.review_comments.clear();
        self.composer_input
            .update(cx, |f, cx| f.set_value(draft, window, cx));
        cx.notify();
    }

    // ---------- M3: Interactive WebSocket PTY ----------

    pub fn create_and_connect_pty(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = self.active_directory(cx);
        let client = self.client.clone();
        let generation = self.generation;
        let idx = self.active_session.ptys.len() + 1;
        let title = format!("Terminal {idx}");
        let task = self.runtime.spawn(async move {
            let info = client.create_pty(&dir, Some(&title)).await?;
            let token = client.create_pty_connect_token(&dir, &info.id).await?;
            Ok::<_, redcode_client::ClientError>((info, token, dir))
        });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok((info, token, dir))) => {
                        let pty_id = info.id.clone();
                        let ws_url =
                            build_pty_ws_url(app.client.endpoint(), &pty_id, &token.ticket, &dir);
                        let (stdin_tx, stdin_rx) = mpsc::unbounded_channel();
                        let (stdout_tx, mut stdout_rx) = mpsc::unbounded_channel();
                        app.active_session.ptys.push(PtyTabState {
                            info,
                            output: format!("Connected PTY ({pty_id})\n"),
                            connected: true,
                            stdin_tx: Some(stdin_tx),
                        });
                        app.active_session.active_pty_id = Some(pty_id.clone());

                        let handle = app.runtime.spawn(async move {
                            let _ = run_pty_websocket(ws_url, stdin_rx, stdout_tx).await;
                        });
                        let abort = AbortOnDrop(handle.abort_handle());
                        cx.spawn_in(window, async move |owner2, cx| {
                            let _keep = abort;
                            while let Some(chunk) = stdout_rx.recv().await {
                                let alive = owner2.update_in(cx, |app, _, cx| {
                                    if app.generation != generation {
                                        return false;
                                    }
                                    if let Some(tab) = app
                                        .active_session
                                        .ptys
                                        .iter_mut()
                                        .find(|p| p.info.id == pty_id)
                                    {
                                        tab.output.push_str(&chunk);
                                        if tab.output.len() > 24_000 {
                                            let drain = tab.output.len() - 18_000;
                                            let boundary = tab
                                                .output
                                                .char_indices()
                                                .find(|(i, _)| *i >= drain)
                                                .map(|(i, _)| i)
                                                .unwrap_or(0);
                                            tab.output.drain(..boundary);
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
                        cx.notify();
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("PTY unavailable (use Shell fallback): {err}"));
                        cx.notify();
                    }
                    Err(err) => {
                        app.status_banner = Some(format!("PTY task stopped: {err}"));
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    pub fn send_active_pty_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let line = self.pty_input.read(cx).value().to_string();
        self.pty_input
            .update(cx, |f, cx| f.set_value("", window, cx));
        if let Some(id) = self.active_session.active_pty_id.as_deref()
            && let Some(tab) = self.active_session.ptys.iter().find(|p| p.info.id == id)
            && let Some(tx) = &tab.stdin_tx
        {
            let _ = tx.send(format!("{line}\r"));
        }
        cx.notify();
    }

    pub fn close_pty_tab(&mut self, pty_id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.active_session.ptys.retain(|p| p.info.id != pty_id);
        if self.active_session.active_pty_id.as_deref() == Some(pty_id.as_str()) {
            self.active_session.active_pty_id = self
                .active_session
                .ptys
                .first()
                .map(|p| p.info.id.clone());
        }
        let dir = self.active_directory(cx);
        let client = self.client.clone();
        self.runtime
            .spawn(async move {
                let _ = client.remove_pty(&dir, &pty_id).await;
            });
        let _ = window;
        cx.notify();
    }

    // ---------- M3: File Explorer ----------

    pub fn open_fs_directory(
        &mut self,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.active_session.fs_path = path;
        self.load_inspector_tab_data(InspectorTab::File, window, cx);
    }

    pub fn open_fs_file(&mut self, rel_path: String, window: &mut Window, cx: &mut Context<Self>) {
        let dir = self.active_directory(cx);
        let client = self.client.clone();
        let generation = self.generation;
        let p = rel_path.clone();
        self.active_session.fs_selected_file = Some(rel_path);
        let task = self
            .runtime
            .spawn(async move { client.fs_read_text(&dir, &p).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, _, cx| {
                if app.generation != generation {
                    return;
                }
                app.active_session.fs_file_content = match res {
                    Ok(Ok(text)) => Some(text.chars().take(16_000).collect()),
                    Ok(Err(e)) => Some(format!("Could not read file: {e}")),
                    Err(e) => Some(format!("Read task interrupted: {e}")),
                };
                cx.notify();
            });
        })
        .detach();
    }

    // ---------- M4: BTW, Pairing, Import ----------

    pub fn send_btw_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sid) = self.selected_session_id.clone() else {
            return;
        };
        let prompt = self.btw_input.read(cx).value().trim().to_owned();
        if prompt.is_empty() || self.active_session.btw_loading {
            return;
        }
        self.btw_input
            .update(cx, |f, cx| f.set_value("", window, cx));
        self.active_session.btw_loading = true;
        cx.notify();
        let client = self.client.clone();
        let generation = self.generation;
        let q = prompt.clone();
        let task = self
            .runtime
            .spawn(async move { client.generate_btw(&sid, &q).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, _, cx| {
                if app.generation != generation {
                    return;
                }
                app.active_session.btw_loading = false;
                let reply = match res {
                    Ok(Ok(text)) => text,
                    Ok(Err(e)) => format!("Error: {e}"),
                    Err(e) => format!("Interrupted: {e}"),
                };
                app.active_session
                    .btw_history
                    .push(BtwMessage { prompt, reply });
                cx.notify();
            });
        })
        .detach();
    }

    pub fn generate_pairing_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let generation = self.generation;
        let task = self
            .runtime
            .spawn(async move { client.create_pairing_code().await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(val)) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if app.generation == generation {
                        let code = val
                            .get("data")
                            .and_then(|d| d.get("code"))
                            .or_else(|| val.get("code"))
                            .and_then(|c| c.as_str())
                            .map(str::to_owned)
                            .unwrap_or_else(|| val.to_string());
                        app.active_session.latest_pairing_code = Some(code);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub fn import_foreign_session(
        &mut self,
        source: String,
        foreign_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = self.active_directory(cx);
        let client = self.client.clone();
        let task = self.runtime.spawn(async move {
            client
                .import_foreign_session(&source, &foreign_id, &dir)
                .await
        });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(_)) => {
                        app.status_banner = Some("Foreign session imported.".into());
                        app.refresh_all(w, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Import failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Import interrupted: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ---------- M6: Agents Central (all 12 views) ----------

    pub fn select_agents_view(
        &mut self,
        view: AgentsView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.agents_view = view;
        self.load_agents_view_data(view, window, cx);
        cx.notify();
    }

    pub fn load_agents_view_data(
        &mut self,
        view: AgentsView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let dir = self.active_directory(cx);
        let sid = self.selected_session_id.clone();
        let generation = self.generation;

        match view {
            AgentsView::Automations => {
                let task = self
                    .runtime
                    .spawn(async move { client.list_automations().await });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok(Ok(list)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                app.automations = list;
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            AgentsView::Inbox => {
                let task = self.runtime.spawn(async move {
                    let forms = client.list_all_forms().await.unwrap_or_default();
                    let perms = client.list_all_permissions(&dir).await.unwrap_or_default();
                    (forms, perms)
                });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok((forms, perms)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                app.global_forms = forms;
                                app.global_permissions = perms;
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            AgentsView::Tasks => {
                if let Some(sid) = sid {
                    let task = self
                        .runtime
                        .spawn(async move { client.todo_graph(&sid).await });
                    cx.spawn_in(window, async move |owner, cx| {
                        if let Ok(Ok(val)) = task.await {
                            let _ = owner.update_in(cx, |app, _, cx| {
                                if app.generation == generation {
                                    app.task_graph = Some(val);
                                    cx.notify();
                                }
                            });
                        }
                    })
                    .detach();
                }
            }
            AgentsView::Usage => {
                let task = self
                    .runtime
                    .spawn(async move { client.session_stats().await });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok(Ok(val)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                app.session_stats = Some(val);
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            AgentsView::ProjectEnvironments => {
                let task = self
                    .runtime
                    .spawn(async move { client.list_project_environments().await });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok(Ok(val)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                app.project_envs = Some(val);
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            AgentsView::Environments => {
                let task = self
                    .runtime
                    .spawn(async move { client.list_worker_environments().await });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok(Ok(val)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                app.worker_envs = Some(val);
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            AgentsView::Worktrees => {
                let task = self
                    .runtime
                    .spawn(async move { client.list_worktrees(&dir).await });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok(Ok(list)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                app.worktrees = list;
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            AgentsView::Hosts => {
                let task = self
                    .runtime
                    .spawn(async move { client.host_resources().await });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok(Ok(val)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                app.host_resources = Some(val);
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            AgentsView::Memory => {
                let task = self.runtime.spawn(async move {
                    let mem = client.memory_snapshot().await.ok();
                    let caps = client.list_memory_captures().await.unwrap_or_default();
                    (mem, caps)
                });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok((mem, caps)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                app.memory_snapshot = mem;
                                app.memory_captures = caps;
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            _ => {}
        }
    }

    pub fn create_automation_from_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sid) = self
            .selected_session_id
            .clone()
            .or_else(|| self.sessions.first().map(|s| s.id.clone()))
        else {
            self.status_banner = Some("Create or select a session first.".into());
            cx.notify();
            return;
        };
        let name = self.automation_name_input.read(cx).value().trim().to_owned();
        let schedule = self
            .automation_schedule_input
            .read(cx)
            .value()
            .trim()
            .to_owned();
        let prompt = self
            .automation_prompt_input
            .read(cx)
            .value()
            .trim()
            .to_owned();
        if name.is_empty() || prompt.is_empty() {
            return;
        }
        let client = self.client.clone();
        let task = self.runtime.spawn(async move {
            client
                .create_automation(&sid, &name, &schedule, &prompt)
                .await
        });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(_)) => {
                        app.status_banner = Some("Automation created.".into());
                        app.load_agents_view_data(AgentsView::Automations, w, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Automation failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Automation interrupted: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn create_worktree_from_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = self.active_directory(cx);
        let name = self.worktree_name_input.read(cx).value().trim().to_owned();
        let client = self.client.clone();
        let task = self.runtime.spawn(async move {
            client
                .create_worktree(&dir, if name.is_empty() { None } else { Some(&name) })
                .await
        });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(_)) => {
                        app.status_banner = Some("Worktree created.".into());
                        app.load_agents_view_data(AgentsView::Worktrees, w, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Worktree failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Worktree interrupted: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn probe_harness_provider(
        &mut self,
        provider_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.probe_harness(&provider_id).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(_)) => {
                        app.status_banner = Some("Harness probe completed.".into());
                        app.refresh_all(w, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Probe failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Probe interrupted: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn interrupt_harness_run_action(
        &mut self,
        run_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.interrupt_harness_run(&run_id).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(())) = task.await {
                let _ = owner.update_in(cx, |app, w, cx| {
                    app.status_banner = Some("Harness run interrupted.".into());
                    app.refresh_all(w, cx);
                });
            }
        })
        .detach();
    }

    pub fn start_memory_capture_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.start_memory_capture().await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(_)) => {
                        app.status_banner = Some("Memory capture started.".into());
                        app.load_agents_view_data(AgentsView::Memory, w, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Capture failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Capture interrupted: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ---------- M7: Settings (all 16 pages) + Multi-Server + MCP ----------

    pub fn select_settings_section(
        &mut self,
        section: SettingsSection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings_section = section;
        self.load_settings_section_data(section, window, cx);
        cx.notify();
    }

    pub fn load_settings_section_data(
        &mut self,
        section: SettingsSection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let dir = self.active_directory(cx);
        let generation = self.generation;

        match section {
            SettingsSection::Projects => {
                let task = self.runtime.spawn(async move {
                    let projects = client.list_projects().await.unwrap_or_default();
                    let lsp = client.list_lsp_status(&dir).await.ok();
                    (projects, lsp)
                });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok((projects, lsp)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                app.projects = projects;
                                app.lsp_status = lsp;
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            SettingsSection::Providers => {
                let task = self.runtime.spawn(async move {
                    let providers = client.list_providers(&dir).await.unwrap_or_default();
                    let integrations = client.list_integrations().await.ok();
                    (providers, integrations)
                });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok((providers, integrations)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                app.providers = providers;
                                app.integrations = integrations;
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            SettingsSection::Extensions => {
                let task = self.runtime.spawn(async move {
                    let servers = client.list_mcp_servers(&dir).await.unwrap_or_default();
                    let tools = client.list_mcp_tools(&dir).await.unwrap_or_default();
                    (servers, tools)
                });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok((servers, tools)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                app.mcp_servers = servers;
                                app.mcp_tools = tools;
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            SettingsSection::AgentTools => {
                let task = self.runtime.spawn(async move {
                    let saved = client.list_saved_permissions().await.unwrap_or_default();
                    let tools = client.list_agent_tools().await.ok();
                    let creds = client.list_credentials().await.unwrap_or_default();
                    (saved, tools, creds)
                });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok((saved, tools, creds)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                app.saved_permissions = saved;
                                app.agent_tools_snapshot = tools;
                                app.credentials = creds;
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            SettingsSection::Reporting => {
                let task = self
                    .runtime
                    .spawn(async move { client.usage_reporter_snapshot().await });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok(Ok(val)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                app.usage_reporter = Some(val);
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            SettingsSection::Experimental => {
                let task = self
                    .runtime
                    .spawn(async move { client.get_config(&dir).await });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok(Ok(val)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                app.server_config = Some(val);
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            SettingsSection::About => {
                let task = self.runtime.spawn(async move { client.system_info().await });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok(Ok(val)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                app.system_info = Some(val);
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            SettingsSection::Workspaces => {
                self.load_agents_view_data(AgentsView::Worktrees, window, cx);
            }
            SettingsSection::Servers => {
                self.load_inspector_tab_data(InspectorTab::Pairing, window, cx);
            }
            _ => {}
        }
    }

    pub fn save_current_server_profile(&mut self, cx: &mut Context<Self>) {
        let url = self.server_url_input.read(cx).value().trim().to_owned();
        let label = self.server_label_input.read(cx).value().trim().to_owned();
        let pwd = self.server_password_input.read(cx).value().to_string();
        if url.is_empty() {
            return;
        }
        let id = format!("srv-{}", self.saved_servers.len() + 1);
        let entry = SavedServer {
            id,
            label: if label.is_empty() { url.clone() } else { label },
            url,
            password: if pwd.is_empty() { None } else { Some(pwd) },
        };
        self.saved_servers.retain(|s| s.url != entry.url);
        self.saved_servers.push(entry);
        self.persist_prefs();
        self.status_banner = Some("Server saved to multi-server registry.".into());
        cx.notify();
    }

    pub fn connect_saved_server(
        &mut self,
        server: SavedServer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.server_url_input
            .update(cx, |f, cx| f.set_value(server.url.clone(), window, cx));
        self.server_password_input.update(cx, |f, cx| {
            f.set_value(server.password.clone().unwrap_or_default(), window, cx)
        });
        let ep = Endpoint::new(server.url, server.password);
        self.switch_endpoint(ep, window, cx);
    }

    pub fn remove_saved_server(&mut self, url: &str, cx: &mut Context<Self>) {
        self.saved_servers.retain(|s| s.url != url);
        self.persist_prefs();
        cx.notify();
    }

    pub fn toggle_gui_extension_enabled(&mut self, ext_id: String, cx: &mut Context<Self>) {
        if self.disabled_extensions.contains(&ext_id) {
            self.disabled_extensions.remove(&ext_id);
        } else {
            self.disabled_extensions.insert(ext_id);
        }
        self.persist_prefs();
        cx.notify();
    }

    pub fn mcp_connect_toggle(
        &mut self,
        server: String,
        connect: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = self.active_directory(cx);
        let client = self.client.clone();
        let task = self.runtime.spawn(async move {
            if connect {
                client.mcp_connect(&dir, &server).await
            } else {
                client.mcp_disconnect(&dir, &server).await
            }
        });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(())) = task.await {
                let _ = owner.update_in(cx, |app, w, cx| {
                    app.load_settings_section_data(SettingsSection::Extensions, w, cx);
                });
            }
        })
        .detach();
    }

    pub fn mcp_restart_all_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = self.active_directory(cx);
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.mcp_restart_all(&dir).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(())) = task.await {
                let _ = owner.update_in(cx, |app, w, cx| {
                    app.status_banner = Some("MCP servers restarted.".into());
                    app.load_settings_section_data(SettingsSection::Extensions, w, cx);
                });
            }
        })
        .detach();
    }

    pub fn remove_saved_permission_action(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.remove_saved_permission(&id).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(())) = task.await {
                let _ = owner.update_in(cx, |app, w, cx| {
                    app.load_settings_section_data(SettingsSection::AgentTools, w, cx);
                });
            }
        })
        .detach();
    }

    pub fn connect_provider_key_action(
        &mut self,
        provider_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = self.provider_key_input.read(cx).value().trim().to_owned();
        if key.is_empty() {
            self.status_banner = Some("Enter an API key first.".into());
            cx.notify();
            return;
        }
        self.provider_key_input
            .update(cx, |f, cx| f.set_value("", window, cx));
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.connect_integration_key(&provider_id, &key).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(_)) => {
                        app.status_banner = Some("Provider connected.".into());
                        app.load_settings_section_data(SettingsSection::Providers, w, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Provider connect failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Connect task stopped: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn run_websearch_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.websearch_input.read(cx).value().trim().to_owned();
        if query.is_empty() {
            return;
        }
        let client = self.client.clone();
        let generation = self.generation;
        let task = self
            .runtime
            .spawn(async move { client.websearch_query(&query).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(val)) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if app.generation == generation {
                        app.websearch_result = Some(val);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }
}
