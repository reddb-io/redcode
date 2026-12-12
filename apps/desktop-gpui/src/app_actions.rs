//! M2–M7 interactive actions & daemon async loaders on `RedcodeDesktop`.

use crate::app::{AbortOnDrop, RedcodeDesktop};
use crate::composer::{
    ComposerCommentChip, ComposerMode, ComposerPopup, ReasoningMode,
    apply_mention_completion_at_cursor, attachment_from_path, detect_composer_popup_at_cursor,
    filter_mentions, filter_slash_commands, safe_char_boundary,
};
use crate::new_session::DraftWorkspaceTarget;
use crate::persistence::SavedServer;
use crate::state::{
    AgentsView, BtwMessage, InspectorTab, Page, PtyTabState, ReviewComment, SettingsSection,
    SseDebugEntry,
};
use redcode_client::{
    Endpoint, PromptDelivery, SessionMessage, build_pty_ws_url, run_pty_websocket,
};
use reddb_design_system_gpui::gpui::{component::input::Position, *};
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
        let debug_visible = self.debug_bar_open
            || (self.inspector_open && self.inspector_tab == InspectorTab::Debug);
        if !debug_visible {
            return;
        }
        let event_type = serde_json::from_str::<serde_json::Value>(raw)
            .ok()
            .and_then(|v| v.get("type").and_then(|t| t.as_str()).map(str::to_owned))
            .unwrap_or_else(|| "event".into());
        let preview: String = raw.chars().take(120).collect();
        let raw_json: String = raw.chars().take(2048).collect();
        self.sse_debug_log.push_back(SseDebugEntry {
            seq: self.sse_seq,
            event_type,
            preview,
            raw_json,
        });
        while self.sse_debug_log.len() > 60 {
            self.sse_debug_log.pop_front();
        }
    }

    // ---------- Wave 1: Power Composer, 5 Modes, Shell Mode, S1/S2, Queue & New Session ----------

    pub fn set_composer_text_and_focus(
        &mut self,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let end_pos = byte_offset_to_position(&text, text.len());
        self.composer_input.update(cx, |f, cx| {
            f.set_value(text, window, cx);
            f.set_cursor_position(end_pos, window, cx);
            f.focus(window, cx);
        });
    }

    fn set_composer_text_and_cursor(
        &mut self,
        text: String,
        cursor_byte: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pos = byte_offset_to_position(&text, cursor_byte);
        self.composer_input.update(cx, |f, cx| {
            f.set_value(text, window, cx);
            f.set_cursor_position(pos, window, cx);
            f.focus(window, cx);
        });
    }

    pub(crate) fn active_composer_popup(&self, cx: &App) -> Option<ComposerPopup> {
        let state = self.composer_input.read(cx);
        let draft = state.value().to_string();
        if self.popup_dismissed_text.as_deref() == Some(draft.as_str()) {
            return None;
        }
        let cursor_byte = state.cursor();
        detect_composer_popup_at_cursor(&draft, cursor_byte, self.composer_mode)
    }

    pub fn move_composer_popup_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = match self.active_composer_popup(cx) {
            Some(ComposerPopup::SlashCommands { query }) => {
                filter_slash_commands(&self.commands, &query).len()
            }
            Some(ComposerPopup::Mentions { query }) => filter_mentions(
                &query,
                &self.references,
                &self.skills,
                &self.agents,
                &self.recent_files,
                &self.project_files,
            )
            .len(),
            None => 0,
        };
        if count == 0 {
            self.popup_selected_index = 0;
        } else {
            let total = count as isize;
            let current = (self.popup_selected_index % count) as isize;
            let step = delta.rem_euclid(total);
            self.popup_selected_index = ((current + step) % total) as usize;
        }
        self.notify_composer(cx);
    }

    pub fn accept_active_composer_popup(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(popup) = self.active_composer_popup(cx) else {
            return false;
        };
        match popup {
            ComposerPopup::SlashCommands { query } => {
                let items = filter_slash_commands(&self.commands, &query);
                if items.is_empty() {
                    return false;
                }
                let idx = self.popup_selected_index.min(items.len() - 1);
                let name = items[idx].name.clone();
                self.popup_selected_index = 0;
                self.popup_dismissed_text = None;
                self.apply_slash_completion(name, window, cx);
                true
            }
            ComposerPopup::Mentions { query } => {
                let items = filter_mentions(
                    &query,
                    &self.references,
                    &self.skills,
                    &self.agents,
                    &self.recent_files,
                    &self.project_files,
                );
                if items.is_empty() {
                    return false;
                }
                let idx = self.popup_selected_index.min(items.len() - 1);
                let insert_text = items[idx].insert_text.clone();
                self.popup_selected_index = 0;
                self.popup_dismissed_text = None;
                self.apply_mention_item(insert_text, window, cx);
                true
            }
        }
    }

    pub fn dismiss_composer_popup(&mut self, cx: &mut Context<Self>) {
        let current_draft = self.composer_input.read(cx).value().to_string();
        self.popup_dismissed_text = Some(current_draft);
        self.popup_selected_index = 0;
        self.notify_composer(cx);
    }

    pub fn handle_composer_paste(
        &mut self,
        item: &ClipboardItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut paths: Vec<std::path::PathBuf> = Vec::new();
        let mut pending_images: Vec<(std::path::PathBuf, Vec<u8>)> = Vec::new();
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);

        for (idx, entry) in item.entries().iter().enumerate() {
            match entry {
                ClipboardEntry::Image(img) if !img.bytes().is_empty() => {
                    let ext = img.format().extension();
                    let file_path = std::env::temp_dir()
                        .join(format!("redcode-paste-{now_ms}-{}-{idx}.{ext}", img.id()));
                    pending_images.push((file_path, img.bytes().to_vec()));
                }
                ClipboardEntry::ExternalPaths(ext_paths) if !ext_paths.paths().is_empty() => {
                    paths.extend(ext_paths.paths().iter().cloned());
                }
                _ => {}
            }
        }

        if paths.is_empty() && pending_images.is_empty() {
            return false;
        }
        if !paths.is_empty() {
            self.handle_dropped_paths(paths, window, cx);
        }
        if !pending_images.is_empty() {
            let generation = self.generation;
            let task = self.runtime.spawn(async move {
                let mut saved = Vec::with_capacity(pending_images.len());
                for (path, bytes) in pending_images {
                    tokio::fs::write(&path, bytes)
                        .await
                        .map_err(|err| err.to_string())?;
                    saved.push(path);
                }
                Ok::<Vec<std::path::PathBuf>, String>(saved)
            });
            cx.spawn_in(window, async move |owner, cx| {
                let res = task.await;
                let _ = owner.update_in(cx, |app, window, cx| {
                    if app.generation != generation {
                        return;
                    }
                    match res {
                        Ok(Ok(saved_paths)) => {
                            app.handle_dropped_paths(saved_paths, window, cx);
                        }
                        Ok(Err(err)) => {
                            app.status_banner =
                                Some(format!("Could not save pasted image: {err}"));
                            cx.notify();
                        }
                        Err(err) => {
                            app.status_banner =
                                Some(format!("Pasted image save task stopped: {err}"));
                            cx.notify();
                        }
                    }
                });
            })
            .detach();
        }
        true
    }

    pub fn toggle_settings_modal(&mut self, cx: &mut Context<Self>) {
        self.settings_modal_open = !self.settings_modal_open;
        cx.notify();
    }

    pub fn prompt_history_prev(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.composer_input.read(cx).value().to_string();
        let prev = match self.composer_mode {
            ComposerMode::Normal => self.prompt_history.previous(&current).map(str::to_owned),
            ComposerMode::Shell => self.shell_history.previous(&current).map(str::to_owned),
        };
        if let Some(prev) = prev {
            self.set_composer_text_and_focus(prev, window, cx);
            cx.notify();
        }
    }

    pub fn prompt_history_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = match self.composer_mode {
            ComposerMode::Normal => self.prompt_history.next().map(str::to_owned),
            ComposerMode::Shell => self.shell_history.next().map(str::to_owned),
        };
        if let Some(next) = next {
            self.set_composer_text_and_focus(next, window, cx);
            cx.notify();
        }
    }

    pub fn enter_shell_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.composer_mode = ComposerMode::Shell;
        let current = self.composer_input.read(cx).value().to_string();
        if current.trim() == "!" {
            self.set_composer_text_and_focus(String::new(), window, cx);
        } else {
            self.composer_input.update(cx, |f, cx| f.focus(window, cx));
        }
        self.notify_composer(cx);
    }

    pub fn exit_shell_mode(&mut self, cx: &mut Context<Self>) {
        if self.composer_mode == ComposerMode::Shell {
            self.composer_mode = ComposerMode::Normal;
            self.notify_composer(cx);
        }
    }

    pub fn open_home_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.page = Page::Home;
        self.load_agents_view_data(AgentsView::Usage, window, cx);
        self.load_agents_view_data(AgentsView::Hosts, window, cx);
        self.load_agents_view_data(AgentsView::Memory, window, cx);
        cx.notify();
    }

    pub fn open_new_session_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.page = Page::NewSession;
        self.composer_mode = ComposerMode::Normal;
        if self.draft_directory.is_none() {
            let dir = self.active_directory(cx);
            if !dir.is_empty() {
                self.draft_directory = Some(dir);
            }
        }
        self.load_draft_branches(window, cx);
        self.load_agents_view_data(AgentsView::Worktrees, window, cx);
        self.composer_input.update(cx, |f, cx| f.focus(window, cx));
        cx.notify();
    }

    pub fn select_draft_directory(
        &mut self,
        dir: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.draft_directory = Some(dir.clone());
        self.draft_workspace = DraftWorkspaceTarget::Local;
        self.draft_branch = None;
        self.new_session_dir_input
            .update(cx, |f, cx| f.set_value(dir, window, cx));
        self.load_draft_branches(window, cx);
        cx.notify();
    }

    pub fn load_draft_branches(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = self
            .draft_directory
            .clone()
            .unwrap_or_else(|| self.active_directory(cx));
        if dir.is_empty() {
            return;
        }
        let client = self.client.clone();
        let generation = self.generation;
        let task = self.runtime.spawn(async move {
            let branches = client.list_vcs_branches(&dir, None).await.unwrap_or_default();
            let wts = client.list_worktrees(&dir).await.unwrap_or_default();
            (branches, wts)
        });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok((branches, wts)) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if app.generation == generation {
                        app.draft_branches = branches;
                        if !wts.is_empty() {
                            app.worktrees = wts;
                        }
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    /// 3-phase New Session Draft pipeline (`worktree` -> `session.create` -> `reasoning.apply` -> `prompt`).
    pub fn submit_new_session_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prompt_text = self.composer_input.read(cx).value().trim().to_owned();
        let base_dir = self
            .draft_directory
            .clone()
            .unwrap_or_else(|| self.active_directory(cx));
        if base_dir.is_empty() {
            self.status_banner = Some("Choose a project folder first.".into());
            cx.notify();
            return;
        }
        let target = self.draft_workspace.clone();
        let branch = self.draft_branch.clone();
        let agent = self.draft_agent.clone();
        let model = self
            .draft_model
            .clone()
            .or_else(|| self.agent_models.get(&agent).cloned());
        let reasoning = self.reasoning_mode;
        let attachments = self.clear_composer_attachments();
        if target == DraftWorkspaceTarget::CreateWorktree {
            self.preparing_worktree = true;
        }
        self.set_composer_text_and_focus(String::new(), window, cx);
        cx.notify();

        let client = self.client.clone();
        let generation = self.generation;
        let task = self.runtime.spawn(async move {
            // Phase 1: resolve workspace directory / create worktree
            let resolved_dir = match target {
                DraftWorkspaceTarget::Local => base_dir,
                DraftWorkspaceTarget::ExistingWorktree(d) => d,
                DraftWorkspaceTarget::CreateWorktree => {
                    let wt_name = branch
                        .as_deref()
                        .map(|b| format!("wt-{}", b.replace('/', "-")))
                        .unwrap_or_else(|| "wt-session".into());
                    match client.create_worktree(&base_dir, Some(&wt_name)).await {
                        Ok(wt) => wt
                            .get("directory")
                            .or_else(|| wt.get("path"))
                            .or_else(|| wt.get("data").and_then(|d| d.get("directory").or_else(|| d.get("path"))))
                            .and_then(|v| v.as_str())
                            .map(str::to_owned)
                            .unwrap_or(base_dir),
                        Err(_) => base_dir,
                    }
                }
            };
            // Phase 2: create session
            let created = client
                .create_session(&resolved_dir, None, Some(&agent))
                .await?;
            // Phase 3: apply model & non-default reasoning mode before admitting prompt
            if let Some(m) = model.as_ref() {
                let _ = client.switch_model(&created.id, m).await;
            }
            if reasoning != ReasoningMode::Default {
                let _ = client
                    .set_session_reasoning_mode(&created.id, reasoning.api_value())
                    .await;
            }
            if !prompt_text.is_empty() {
                let _ = client
                    .send_prompt_with_options(&created.id, &prompt_text, None, &attachments)
                    .await;
            }
            Ok::<_, redcode_client::ClientError>(created)
        });

        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                app.preparing_worktree = false;
                match res {
                    Ok(Ok(created)) => {
                        let sid = created.id.clone();
                        app.sessions.insert(0, created);
                        app.page = Page::Threads;
                        app.status_banner = None;
                        app.select_session(sid, window, cx);
                    }
                    Ok(Err(e)) => {
                        app.status_banner = Some(format!("Could not launch draft session: {e}"));
                    }
                    Err(e) => {
                        app.status_banner = Some(format!("Draft launch interrupted: {e}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn set_reasoning_mode(
        &mut self,
        mode: ReasoningMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.reasoning_mode = mode;
        cx.notify();
        let Some(sid) = self.selected_session_id.clone() else {
            return;
        };
        let client = self.client.clone();
        let generation = self.generation;
        let api_val = mode.api_value().to_owned();
        let task = self.runtime.spawn(async move {
            let _ = client.set_session_reasoning_mode(&sid, &api_val).await;
            client.intelligence_status(Some(&sid)).await
        });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(status)) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if app.generation == generation {
                        app.intelligence_status = Some(status);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub fn open_intelligence_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.intelligence_dialog_open = true;
        let sid = self.selected_session_id.clone();
        let client = self.client.clone();
        let generation = self.generation;
        let task = self.runtime.spawn(async move {
            let status = client.intelligence_status(sid.as_deref()).await.ok();
            let history = client.intelligence_history(sid.as_deref()).await.ok();
            (status, history)
        });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok((status, history)) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if app.generation == generation {
                        if let Some(s) = status {
                            app.intelligence_status = Some(s);
                        }
                        if let Some(h) = history {
                            app.intelligence_history = Some(h);
                        }
                        cx.notify();
                    }
                });
            }
        })
        .detach();
        cx.notify();
    }

    /// Stop active generation; if composer is empty and last user prompt is unanswered,
    /// performs Stop & Take-Back (stages `files: false` revert and restores prompt into composer).
    pub fn stop_or_take_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let draft_empty = self.composer_input.read(cx).value().trim().is_empty();
        let unanswered_user = if draft_empty && self.active_session.inbox.is_empty() {
            match self.active_session.messages.last() {
                Some(SessionMessage::User { id, text }) => Some((id.clone(), text.clone())),
                _ => None,
            }
        } else {
            None
        };
        self.interrupt_active_session(window, cx);
        if let Some((mid, text)) = unanswered_user
            && let Some(sid) = self.selected_session_id.clone()
        {
            self.set_composer_text_and_focus(text, window, cx);
            let client = self.client.clone();
            self.runtime
                .spawn(async move {
                    let _ = client.stage_revert(&sid, &mid, false).await;
                });
            self.status_banner = Some("Stopped and restored unanswered prompt to composer.".into());
            cx.notify();
        }
    }

    pub fn undo_last_turn(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sid) = self.selected_session_id.clone() else {
            return;
        };
        let last_user = self
            .active_session
            .messages
            .iter()
            .rev()
            .find_map(|m| match m {
                SessionMessage::User { id, text } => Some((id.clone(), text.clone())),
                _ => None,
            });
        let Some((mid, text)) = last_user else {
            self.status_banner = Some("Nothing to undo in this session.".into());
            cx.notify();
            return;
        };
        self.revert_to_message(sid, mid, text, window, cx);
    }

    pub fn revert_to_message(
        &mut self,
        session_id: String,
        message_id: String,
        restore_text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let mid = message_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.stage_revert(&sid, &mid, true).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(_)) => {
                        app.set_composer_text_and_focus(restore_text, window, cx);
                        app.status_banner =
                            Some("Reverted turn — prompt restored to composer (/redo to restore).".into());
                        app.reload_active_session(session_id, window, cx);
                    }
                    Ok(Err(e)) => {
                        app.status_banner = Some(format!("Revert failed: {e}"));
                    }
                    Err(e) => {
                        app.status_banner = Some(format!("Revert interrupted: {e}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn redo_staged_revert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sid) = self.selected_session_id.clone() else {
            return;
        };
        let client = self.client.clone();
        let generation = self.generation;
        let sid_c = sid.clone();
        let task = self
            .runtime
            .spawn(async move { client.clear_revert(&sid_c).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(())) => {
                        app.status_banner = Some("Cleared staged revert.".into());
                        app.reload_active_session(sid, window, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Redo failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Redo interrupted: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn edit_queue_item_in_composer(
        &mut self,
        item_id: String,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editing_queue_item_id = Some(item_id);
        self.composer_mode = ComposerMode::Normal;
        self.set_composer_text_and_focus(text, window, cx);
        self.status_banner = Some("Editing queued prompt — Ctrl+Enter saves, Esc cancels.".into());
        cx.notify();
    }

    pub fn undo_queue_item_to_draft(
        &mut self,
        item_id: String,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.composer_mode == ComposerMode::Shell {
            self.status_banner = Some("Exit shell mode before returning queued prompt to draft.".into());
            cx.notify();
            return;
        }
        let existing = self.composer_input.read(cx).value().to_string();
        let merged = if existing.trim().is_empty() {
            text
        } else {
            format!("{existing}\n{text}")
        };
        self.set_composer_text_and_focus(merged, window, cx);
        self.cancel_inbox_item(item_id, window, cx);
    }

    pub fn add_composer_comment(&mut self, chip: ComposerCommentChip, cx: &mut Context<Self>) {
        self.composer_comments.push(chip);
        cx.notify();
    }

    pub fn remove_composer_comment(&mut self, id: &str, cx: &mut Context<Self>) {
        self.composer_comments.retain(|c| c.id != id);
        cx.notify();
    }

    pub fn toggle_favorite_model(&mut self, model_id: String, cx: &mut Context<Self>) {
        if !self.favorite_models.remove(&model_id) {
            self.favorite_models.insert(model_id);
        }
        self.persist_prefs();
        cx.notify();
    }

    pub fn apply_slash_completion(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match name.as_str() {
            "goal" => {
                self.goal_dialog_open = true;
                self.set_composer_text_and_focus(String::new(), window, cx);
                if let Some(sid) = self.selected_session_id.clone() {
                    self.reload_session_goal(sid, window, cx);
                }
                cx.notify();
                return;
            }
            "new" => {
                self.set_composer_text_and_focus(String::new(), window, cx);
                self.open_new_session_draft(window, cx);
                return;
            }
            "intelligence" => {
                self.set_composer_text_and_focus(String::new(), window, cx);
                self.open_intelligence_dialog(window, cx);
                return;
            }
            "undo" | "redo" | "compact" | "fork" | "export" | "open" | "mcp" | "model"
            | "connect" | "reload" => {
                self.set_composer_text_and_focus(format!("/{name}"), window, cx);
                self.send_prompt(window, cx);
                return;
            }
            _ => {}
        }
        self.set_composer_text_and_focus(format!("/{name} "), window, cx);
        cx.notify();
    }

    pub fn apply_mention_item(
        &mut self,
        insert_text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (current, cursor) = {
            let state = self.composer_input.read(cx);
            (state.value().to_string(), state.cursor())
        };
        let (next, next_cursor) = apply_mention_completion_at_cursor(&current, cursor, &insert_text);
        self.set_composer_text_and_cursor(next, next_cursor, window, cx);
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
                        app.record_attachment(att);
                    }
                    app.notify_composer(cx);
                });
            }
        })
        .detach();
    }

    pub fn remove_composer_attachment(&mut self, path: &str, cx: &mut Context<Self>) {
        self.composer_attachments.retain(|a| a.path != path);
        self.attachment_meta.remove(path);
        self.notify_composer(cx);
    }

    #[allow(dead_code)]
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

        let pending = self.review_pending_range.take();
        let (target_file, line, line_end, is_original) = if let Some(ref range) = pending {
            let start = range.start().min(range.end()) as u32;
            let end = range.start().max(range.end()) as u32;
            let end_opt = (end != start).then_some(end);
            (
                range.path().to_string(),
                Some(start),
                end_opt,
                matches!(
                    range.side(),
                    reddb_design_system_gpui::gpui::component::diff::DiffSide::Original
                ),
            )
        } else {
            (file, None, None, false)
        };

        let label = match (line, line_end) {
            (Some(s), Some(e)) => format!("{target_file}:L{s}-{e}"),
            (Some(s), None) => format!("{target_file}:L{s}"),
            _ => target_file.clone(),
        };

        let comment_id = format!(
            "rev-{}-{}",
            self.active_session.review_comments.len() + 1,
            self.composer_comments.len() + 1
        );
        self.add_composer_comment(
            ComposerCommentChip {
                id: comment_id.clone(),
                origin: "review".into(),
                label,
                comment: body.clone(),
                path: Some(target_file.clone()),
            },
            cx,
        );
        self.active_session.review_comments.push(ReviewComment {
            id: comment_id,
            file: target_file,
            line,
            line_end,
            is_original,
            body,
        });
        self.notify_workbench(cx);
        self.notify_composer(cx);
    }

    pub fn remove_review_comment(&mut self, id: &str, cx: &mut Context<Self>) {
        self.active_session.review_comments.retain(|c| c.id != id);
        self.composer_comments.retain(|c| c.id != id);
        self.notify_workbench(cx);
        self.notify_composer(cx);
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
            match (c.line, c.line_end) {
                (Some(s), Some(e)) => {
                    draft.push_str(&format!("- `{}:L{}-{}`: {}\n", c.file, s, e, c.body))
                }
                (Some(ln), None) => draft.push_str(&format!("- `{}:L{}`: {}\n", c.file, ln, c.body)),
                _ => draft.push_str(&format!("- `{}`: {}\n", c.file, c.body)),
            }
        }
        self.active_session.review_comments.clear();
        self.set_composer_text_and_focus(draft, window, cx);
        self.notify_workbench(cx);
        self.notify_composer(cx);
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

    pub fn send_pty_raw_bytes(
        &mut self,
        data: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let _ = window;
        let active_tab = self
            .active_session
            .active_pty_id
            .as_deref()
            .and_then(|id| self.active_session.ptys.iter().find(|p| p.info.id == id))
            .or_else(|| self.active_session.ptys.first());
        match active_tab.and_then(|tab| tab.stdin_tx.as_ref()) {
            Some(tx) => {
                if !data.is_empty() && tx.send(data).is_err() {
                    self.status_banner =
                        Some("Active PTY stream disconnected. Start a new PTY session.".into());
                }
            }
            None => {
                self.status_banner =
                    Some("Start a PTY session first to send live keystrokes.".into());
            }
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
        self.recent_files.retain(|existing| existing != &rel_path);
        self.recent_files.insert(0, rel_path.clone());
        self.recent_files.truncate(20);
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

    // ---------- Interactive Shortcuts, Thread Search, Mentions, Queue & Tab Reordering ----------

    pub fn start_recording_shortcut(&mut self, action_id: String, cx: &mut Context<Self>) {
        self.recording_shortcut_id = Some(action_id);
        let focus = self.shortcut_recorder_focus.clone();
        cx.defer(move |cx| {
            if let Some(handle) = cx
                .active_window()
                .or_else(|| cx.windows().into_iter().next())
            {
                let _ = handle.update(cx, |_, window, cx| {
                    focus.focus(window, cx);
                });
            }
        });
        cx.notify();
    }

    pub fn cancel_recording_shortcut(&mut self, cx: &mut Context<Self>) {
        self.recording_shortcut_id = None;
        cx.notify();
    }

    pub fn set_custom_shortcut(
        &mut self,
        action_id: String,
        combo: Option<String>,
        cx: &mut Context<Self>,
    ) {
        match combo.map(|c| c.trim().to_owned()).filter(|c| !c.is_empty()) {
            Some(binding) => {
                self.custom_shortcuts.insert(action_id, binding);
            }
            None => {
                self.custom_shortcuts.remove(&action_id);
            }
        }
        self.recording_shortcut_id = None;
        self.persist_prefs();
        crate::apply_keybindings(&self.custom_shortcuts, cx);
        cx.notify();
    }

    pub fn reset_custom_shortcuts(&mut self, cx: &mut Context<Self>) {
        self.custom_shortcuts.clear();
        self.recording_shortcut_id = None;
        self.persist_prefs();
        crate::apply_keybindings(&self.custom_shortcuts, cx);
        cx.notify();
    }

    pub fn count_thread_search_matches(&self, cx: &App) -> usize {
        if !self.thread_search_open {
            return 0;
        }
        let needle = self
            .thread_search_input
            .read(cx)
            .value()
            .trim()
            .to_lowercase();
        if needle.is_empty() {
            return 0;
        }
        let is_running = self
            .selected_session_id
            .as_deref()
            .is_some_and(|id| self.active_sessions.contains(id));
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let queued_compaction_ids: Vec<String> = self
            .active_session
            .inbox
            .iter()
            .filter(|item| {
                item.kind
                    .as_deref()
                    .is_some_and(|k| k.eq_ignore_ascii_case("compaction"))
            })
            .map(|item| item.id.clone())
            .collect();
        let sid = self
            .selected_session_id
            .as_deref()
            .unwrap_or_default();
        let projected =
            self.cached_canonical_timeline(sid, is_running, &queued_compaction_ids, now_ms);
        projected
            .entries
            .iter()
            .filter(|entry| crate::timeline_view::canonical_entry_matches(entry, &needle))
            .count()
    }

    pub fn step_thread_search(
        &mut self,
        delta: isize,
        total_matches: usize,
        cx: &mut Context<Self>,
    ) {
        if total_matches == 0 {
            self.thread_search_match_index = 0;
        } else {
            let total = total_matches as isize;
            let current = (self.thread_search_match_index % total_matches) as isize;
            let step = delta.rem_euclid(total);
            self.thread_search_match_index = ((current + step) % total) as usize;
            let reveal_ix = 1 + self.thread_search_match_index;
            self.timeline_list_state.scroll_to(ListOffset {
                item_ix: reveal_ix,
                offset_in_item: px(0.),
            });
        }
        self.notify_thread(cx);
    }

    pub fn remove_draft_mention(
        &mut self,
        token: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.composer_input.read(cx).value().to_string();
        let next = strip_draft_mention(&current, &token);
        if next != current {
            self.set_composer_text_and_focus(next, window, cx);
        }
        cx.notify();
    }

    pub fn move_queue_item(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let len = self.active_session.inbox.len();
        if from >= len || to >= len || from == to {
            return;
        }
        let item = self.active_session.inbox.remove(from);
        self.active_session.inbox.insert(to, item);
        cx.notify();
    }

    pub fn move_open_tab(&mut self, session_id: String, delta: isize, cx: &mut Context<Self>) {
        if delta == 0 {
            return;
        }
        let Some(pos) = self.open_tabs.iter().position(|id| id == &session_id) else {
            return;
        };
        let len = self.open_tabs.len();
        if len < 2 {
            return;
        }
        let target = (pos as isize)
            .saturating_add(delta)
            .clamp(0, (len - 1) as isize) as usize;
        if target == pos {
            return;
        }
        let tab = self.open_tabs.remove(pos);
        self.open_tabs.insert(target, tab);
        self.persist_prefs();
        self.notify_titlebar(cx);
    }

    // ---------- Milestone 4: Voice Dictation Capture & Drag-and-Drop / Remote Uploads ----------

    pub fn toggle_voice_recording(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.voice_state, crate::voice::VoiceCaptureState::Transcribing) {
            return;
        }
        if matches!(self.voice_state, crate::voice::VoiceCaptureState::Recording { .. }) {
            self.voice_tick_task = None;
            let Some(handle) = self.voice_recorder.take() else {
                self.voice_state = crate::voice::VoiceCaptureState::Idle;
                cx.notify();
                return;
            };
            self.voice_state = crate::voice::VoiceCaptureState::Transcribing;
            self.status_banner = Some("Transcribing recorded voice…".into());
            cx.notify();

            let client = self.client.clone();
            let dir = self.active_directory(cx);
            let generation = self.generation;
            let task = self.runtime.spawn(async move {
                let encoded = tokio::task::spawn_blocking(move || {
                    crate::voice::stop_and_encode_wav_base64(handle)
                })
                .await
                .map_err(|e| format!("Voice encoder task failed: {e}"))??;
                let text = client
                    .voice_transcribe(&dir, &encoded.0)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok::<String, String>(text)
            });

            cx.spawn_in(window, async move |owner, cx| {
                let res = task.await;
                let _ = owner.update_in(cx, |app, window, cx| {
                    if app.generation != generation {
                        return;
                    }
                    match res {
                        Ok(Ok(transcript)) => {
                            let clean = transcript.trim();
                            if !clean.is_empty() {
                                let existing = app.composer_input.read(cx).value().to_string();
                                let next = if existing.trim().is_empty() {
                                    clean.to_owned()
                                } else {
                                    format!("{} {}", existing.trim_end(), clean)
                                };
                                app.set_composer_text_and_focus(next, window, cx);
                                app.status_banner = Some("Voice transcription inserted.".into());
                            } else {
                                app.status_banner = Some("No speech detected in recording.".into());
                            }
                            app.voice_state = crate::voice::VoiceCaptureState::Idle;
                        }
                        Ok(Err(err)) => {
                            let safe = crate::engine::redact_sensitive_text(&err);
                            app.voice_state =
                                crate::voice::VoiceCaptureState::Error(safe.clone());
                            app.status_banner = Some(format!("Voice transcription failed: {safe}"));
                        }
                        Err(err) => {
                            let msg = format!("Voice task interrupted: {err}");
                            app.voice_state = crate::voice::VoiceCaptureState::Error(msg.clone());
                            app.status_banner = Some(msg);
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
            return;
        }

        match crate::voice::start_recording() {
            Ok(handle) => {
                let now_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                self.voice_recorder = Some(handle);
                self.voice_state = crate::voice::VoiceCaptureState::Recording {
                    started_epoch_ms: now_ms,
                };
                self.voice_enabled = true;
                self.status_banner = Some("Recording audio… click microphone again to stop & transcribe.".into());
                let (tx, mut rx) = mpsc::unbounded_channel::<()>();
                let tick_handle = self.runtime.spawn(async move {
                    let mut interval = tokio::time::interval(std::time::Duration::from_secs(1));
                    loop {
                        interval.tick().await;
                        if tx.send(()).is_err() {
                            break;
                        }
                    }
                });
                self.voice_tick_task = Some(AbortOnDrop(tick_handle.abort_handle()));
                cx.spawn_in(window, async move |owner, cx| {
                    while rx.recv().await.is_some() {
                        let keep_going = owner
                            .update_in(cx, |app, _, cx| {
                                let recording = matches!(
                                    app.voice_state,
                                    crate::voice::VoiceCaptureState::Recording { .. }
                                );
                                if recording {
                                    cx.notify();
                                }
                                recording
                            })
                            .unwrap_or(false);
                        if !keep_going {
                            break;
                        }
                    }
                })
                .detach();
            }
            Err(err) => {
                self.voice_state = crate::voice::VoiceCaptureState::Error(err.clone());
                self.status_banner = Some(format!("Microphone error: {err}"));
            }
        }
        cx.notify();
    }

    pub fn handle_dropped_paths(
        &mut self,
        paths: Vec<std::path::PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.composer_drag_over = false;
        let files: Vec<std::path::PathBuf> = paths.into_iter().filter(|p| p.is_file()).collect();
        if files.is_empty() {
            cx.notify();
            return;
        }

        let endpoint_url = self.client.endpoint().url.clone();
        let is_local = is_local_endpoint_url(&endpoint_url);

        if is_local {
            let mut added = 0usize;
            for path in files {
                let att = attachment_from_path(&path);
                if !self.composer_attachments.iter().any(|a| a.path == att.path) {
                    self.record_attachment(att);
                    added += 1;
                }
            }
            if added > 0 {
                self.status_banner = Some(format!(
                    "Attached {added} dropped file{}.",
                    if added == 1 { "" } else { "s" }
                ));
            }
            cx.notify();
            return;
        }

        // Remote server: stream each dropped file to `/api/experimental/fs/write`
        let dir = self.active_directory(cx);
        let generation = self.generation;
        for (idx, path) in files.into_iter().enumerate() {
            let att = attachment_from_path(&path);
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let upload_id = format!(
                "upl-{}-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0),
                idx
            );
            self.uploading_attachments
                .push(crate::composer_media::AttachmentUploadStatus {
                    id: upload_id.clone(),
                    filename: att.name.clone(),
                    size,
                    loaded: 0,
                    error: None,
                });

            let client = self.client.clone();
            let dir_c = dir.clone();
            let filename = att.name.clone();
            let mime = att.mime.clone();
            let uid = upload_id.clone();
            let base_url = endpoint_url.clone();

            let task = self.runtime.spawn(async move {
                let bytes = tokio::fs::read(&path)
                    .await
                    .map_err(|e| format!("Failed reading file: {e}"))?;
                let tmp = client
                    .server_tmp_path(&dir_c)
                    .await
                    .unwrap_or_else(|_| "/tmp".to_owned());
                // Validate canonical upload URL path construction via `redcode_app`.
                let _ = redcode_app::composer::attachments::destination::build_upload_url(
                    &base_url,
                    &dir_c,
                    &tmp,
                    &uid,
                    &filename,
                )
                .map_err(|e| format!("Invalid upload URL: {e}"))?;
                let remote_target = format!("{tmp}/uploads/{uid}/{filename}");
                let resolved_path = client
                    .fs_write_upload(&dir_c, &remote_target, bytes)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok::<redcode_client::PromptAttachment, String>(redcode_client::PromptAttachment {
                    path: resolved_path,
                    name: filename,
                    mime,
                })
            });
            self.upload_abort_handles
                .insert(upload_id.clone(), task.abort_handle());

            cx.spawn_in(window, async move |owner, cx| {
                let res = task.await;
                let _ = owner.update_in(cx, |app, _, cx| {
                    if app.generation != generation {
                        return;
                    }
                    app.upload_abort_handles.remove(&upload_id);
                    match res {
                        Ok(Ok(uploaded_att)) => {
                            app.uploading_attachments.retain(|u| u.id != upload_id);
                            app.record_attachment(uploaded_att);
                        }
                        Ok(Err(err)) => {
                            if let Some(entry) = app
                                .uploading_attachments
                                .iter_mut()
                                .find(|u| u.id == upload_id)
                            {
                                entry.error = Some(crate::engine::redact_sensitive_text(&err));
                            }
                        }
                        Err(_) => {
                            app.uploading_attachments.retain(|u| u.id != upload_id);
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        }
        cx.notify();
    }

    pub fn cancel_attachment_upload(&mut self, id: String, cx: &mut Context<Self>) {
        if let Some(handle) = self.upload_abort_handles.remove(&id) {
            handle.abort();
        }
        self.uploading_attachments.retain(|u| u.id != id);
        cx.notify();
    }
}

fn byte_offset_to_position(text: &str, byte_offset: usize) -> Position {
    let boundary = safe_char_boundary(text, byte_offset);
    let prefix = &text[..boundary];
    let line = prefix.bytes().filter(|&b| b == b'\n').count() as u32;
    let last_line = prefix.rsplit('\n').next().unwrap_or("");
    let character = last_line.chars().count() as u32;
    Position::new(line, character)
}

pub(crate) fn is_local_endpoint_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.contains("://127.0.0.1")
        || lower.contains("://localhost")
        || lower.contains("://[::1]")
        || lower.contains("://0.0.0.0")
}

fn strip_draft_mention(draft: &str, token: &str) -> String {
    let trimmed = token.trim();
    let clean = trimmed.strip_prefix('@').unwrap_or(trimmed);
    if clean.is_empty() {
        return draft.to_owned();
    }
    let needle = format!("@{clean}");
    let mut removed_any = false;
    let mut lines: Vec<String> = Vec::new();
    for line in draft.split('\n') {
        let mut line_removed = false;
        let mut kept: Vec<&str> = Vec::new();
        for part in line.split_whitespace() {
            if part == needle {
                removed_any = true;
                line_removed = true;
            } else {
                kept.push(part);
            }
        }
        if line_removed {
            if !kept.is_empty() {
                lines.push(kept.join(" "));
            }
        } else {
            lines.push(line.to_owned());
        }
    }
    if !removed_any {
        let replaced = draft.replacen(&needle, "", 1);
        let fallback_lines: Vec<String> = replaced
            .split('\n')
            .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
            .collect();
        return fallback_lines.join("\n").trim().to_owned();
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::{byte_offset_to_position, strip_draft_mention};
    use reddb_design_system_gpui::gpui::component::input::Position;

    #[test]
    fn computes_end_and_multiline_positions_in_characters() {
        assert_eq!(byte_offset_to_position("", 0), Position::new(0, 0));
        assert_eq!(byte_offset_to_position("hello", 5), Position::new(0, 5));
        assert_eq!(
            byte_offset_to_position("line1\ncafé", "line1\ncafé".len()),
            Position::new(1, 4)
        );
        assert_eq!(
            byte_offset_to_position("line1\n", "line1\n".len()),
            Position::new(1, 0)
        );
    }

    #[test]
    fn strip_draft_mention_collapses_whitespace_and_preserves_other_tokens() {
        assert_eq!(
            strip_draft_mention("please check @src/app.rs today", "src/app.rs"),
            "please check today"
        );
        assert_eq!(
            strip_draft_mention("@src/app.rs check this", "@src/app.rs"),
            "check this"
        );
        assert_eq!(
            strip_draft_mention("check @src/app.rs and @src/app.rs.bak", "src/app.rs"),
            "check and @src/app.rs.bak"
        );
        assert_eq!(
            strip_draft_mention("line1\n@src/app.rs\nline2", "src/app.rs"),
            "line1\nline2"
        );
        assert_eq!(strip_draft_mention("@src/app.rs", "src/app.rs"), "");
    }
}
