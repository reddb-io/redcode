//! M2–M7 interactive actions & daemon async loaders on `RedcodeDesktop`.

use crate::app::{AbortOnDrop, RedcodeDesktop, ResourceSample};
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
use serde_json::Value;
use reddb_design_system_gpui::gpui::{component::input::Position, *};
use tokio::sync::mpsc;

/// Samples this desktop process's live Working Set (resident RAM) in bytes.
pub fn sample_desktop_rss_bytes() -> u64 {
    #[cfg(windows)]
    {
        #[repr(C)]
        #[allow(non_snake_case)]
        struct ProcessMemoryCountersEx {
            cb: u32,
            PageFaultCount: u32,
            PeakWorkingSetSize: usize,
            WorkingSetSize: usize,
            QuotaPeakPagedPoolUsage: usize,
            QuotaPagedPoolUsage: usize,
            QuotaPeakNonPagedPoolUsage: usize,
            QuotaNonPagedPoolUsage: usize,
            PagefileUsage: usize,
            PeakPagefileUsage: usize,
            PrivateUsage: usize,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> isize;
            fn K32GetProcessMemoryInfo(
                process: isize,
                counters: *mut ProcessMemoryCountersEx,
                cb: u32,
            ) -> i32;
        }
        let mut counters = ProcessMemoryCountersEx {
            cb: core::mem::size_of::<ProcessMemoryCountersEx>() as u32,
            PageFaultCount: 0,
            PeakWorkingSetSize: 0,
            WorkingSetSize: 0,
            QuotaPeakPagedPoolUsage: 0,
            QuotaPagedPoolUsage: 0,
            QuotaPeakNonPagedPoolUsage: 0,
            QuotaNonPagedPoolUsage: 0,
            PagefileUsage: 0,
            PeakPagefileUsage: 0,
            PrivateUsage: 0,
        };
        let ok = unsafe {
            K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb)
        };
        if ok != 0 {
            return counters.WorkingSetSize as u64;
        }
        0
    }
    #[cfg(not(windows))]
    {
        0
    }
}

pub fn home_period_bounds_ms(period: &str) -> (Option<i64>, Option<i64>) {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    const DAY_MS: i64 = 86_400_000;
    let start_of_today = now_ms - (now_ms % DAY_MS);
    match period {
        "today" => (Some(start_of_today), Some(now_ms)),
        "yesterday" => (Some(start_of_today - DAY_MS), Some(start_of_today)),
        "this_week" => (Some(now_ms - 7 * DAY_MS), Some(now_ms)),
        "last_7d" => (Some(now_ms - 7 * DAY_MS), Some(now_ms)),
        "last_30d" => (Some(now_ms - 30 * DAY_MS), Some(now_ms)),
        "this_month" => (Some(now_ms - 30 * DAY_MS), Some(now_ms)),
        _ => (None, None),
    }
}

/// Extracts `(cpu_pct, host_used_bytes, host_total_bytes)` from the server's `HostResourcesSnapshot`
/// schema (`cpu.utilization` in `0..1`, `memory.{freeBytes,totalBytes}`), with legacy fallbacks.
pub fn parse_host_resources(val: &serde_json::Value) -> (Option<f64>, Option<f64>, Option<f64>) {
    let root = val.get("data").unwrap_or(val);
    let cpu_pct = root
        .get("cpu")
        .and_then(|c| {
            c.get("utilization")
                .and_then(serde_json::Value::as_f64)
                .map(|u| if u <= 1.0 { u * 100.0 } else { u })
                .or_else(|| c.get("percent").and_then(serde_json::Value::as_f64))
        })
        .or_else(|| root.get("cpuPercent").and_then(serde_json::Value::as_f64))
        .map(|v| v.clamp(0.0, 100.0));

    let mem = root.get("memory");
    let total_bytes = mem
        .and_then(|m| m.get("totalBytes").or_else(|| m.get("total")))
        .and_then(serde_json::Value::as_f64)
        .filter(|v| *v > 0.0);
    let used_bytes = mem
        .and_then(|m| {
            m.get("usedBytes")
                .or_else(|| m.get("used"))
                .and_then(serde_json::Value::as_f64)
                .or_else(|| {
                    let total = m.get("totalBytes").and_then(serde_json::Value::as_f64)?;
                    let free = m.get("freeBytes").and_then(serde_json::Value::as_f64)?;
                    Some((total - free).max(0.0))
                })
        });
    (cpu_pct, used_bytes, total_bytes)
}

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
        self.load_home_data(window, cx);
        self.ensure_home_telemetry_poll(window, cx);
        cx.notify();
    }

    pub fn record_resource_sample(&mut self) {
        self.desktop_rss_bytes = sample_desktop_rss_bytes();
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let (cpu_pct, host_used, _) = self
            .host_resources
            .as_ref()
            .map(parse_host_resources)
            .unwrap_or((None, None, None));
        let server_bytes = self
            .system_info
            .as_ref()
            .and_then(|v| v.get("memory").or_else(|| v.get("data").and_then(|d| d.get("memory"))))
            .and_then(serde_json::Value::as_f64);
        const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
        const MIB: f64 = 1024.0 * 1024.0;
        self.resource_history.push_back(ResourceSample {
            ts_ms: now_ms,
            host_mem_gib: host_used.map(|b| b / GIB),
            server_mem_gib: server_bytes.map(|b| b / GIB),
            cpu_pct,
            desktop_mem_mib: (self.desktop_rss_bytes as f64) / MIB,
        });
        while self.resource_history.len() > 48 {
            self.resource_history.pop_front();
        }
    }

    pub fn load_home_data(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_home_history(window, cx);
        let client = self.client.clone();
        let generation = self.generation;
        let (from_ms, to_ms) = home_period_bounds_ms(self.home_period);
        let scope_dir = self.home_project_scope.clone();
        let worktree = self.home_worktree_filter.clone();
        let project_id = scope_dir.as_deref().and_then(|dir| {
            let key = crate::engine::normalize_workspace_key(dir);
            self.projects.iter().find_map(|p| {
                let pdir = p.directory.as_deref().or(p.worktree.as_deref())?;
                (crate::engine::normalize_workspace_key(pdir) == key).then(|| p.id.clone())
            })
        });
        let fetch_archived = self.home_show_archived;
        let dir = self.active_directory(cx);

        let task = self.runtime.spawn(async move {
            let stats = client
                .session_stats_filtered(
                    from_ms,
                    to_ms,
                    project_id.as_deref(),
                    worktree.as_deref(),
                )
                .await
                .ok();
            let resources = client.host_resources().await.ok();
            let sys = client.system_info().await.ok();
            let perf = client.server_performance().await.ok();
            let projects = client.list_projects().await.ok();
            let wts = if !dir.is_empty() {
                client.list_worktrees(&dir).await.ok()
            } else {
                None
            };
            let archived = if fetch_archived {
                client.list_sessions_filtered(Some(true), 100).await.ok()
            } else {
                None
            };
            (stats, resources, sys, perf, projects, wts, archived)
        });

        cx.spawn_in(window, async move |owner, cx| {
            if let Ok((stats, resources, sys, perf, projects, wts, archived)) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if app.generation != generation {
                        return;
                    }
                    if let Some(v) = stats {
                        app.session_stats = Some(v);
                    }
                    if let Some(v) = resources {
                        app.host_resources = Some(v);
                    }
                    if let Some(v) = sys {
                        app.system_info = Some(v);
                    }
                    if let Some(v) = perf {
                        app.server_performance = Some(v);
                    }
                    if let Some(list) = projects {
                        app.projects = list;
                    }
                    if let Some(list) = wts {
                        app.worktrees = list;
                    }
                    if let Some(list) = archived {
                        app.archived_sessions = list;
                    }
                    app.record_resource_sample();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn ensure_home_telemetry_poll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.home_telemetry_task.is_some() || cfg!(test) {
            return;
        }
        let generation = self.generation;
        self.home_telemetry_task = Some(cx.spawn_in(window, async move |owner, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(5))
                    .await;
                let keep = owner.update_in(cx, |app, window, cx| {
                    if app.generation != generation {
                        return false;
                    }
                    let should_poll = app.page == Page::Home
                        || (app.page == Page::Harnesses
                            && matches!(app.agents_view, AgentsView::Hosts | AgentsView::Memory));
                    if !should_poll {
                        app.home_telemetry_task = None;
                        return false;
                    }
                    let client = app.client.clone();
                    let t = app.runtime.spawn(async move {
                        let res = client.host_resources().await.ok();
                        let sys = client.system_info().await.ok();
                        let perf = client.server_performance().await.ok();
                        (res, sys, perf)
                    });
                    cx.spawn_in(window, async move |owner2, cx| {
                        if let Ok((res, sys, perf)) = t.await {
                            let _ = owner2.update_in(cx, |app, _, cx| {
                                if app.generation != generation {
                                    return;
                                }
                                if let Some(v) = res {
                                    app.host_resources = Some(v);
                                }
                                if let Some(v) = sys {
                                    app.system_info = Some(v);
                                }
                                if let Some(v) = perf {
                                    app.server_performance = Some(v);
                                }
                                app.record_resource_sample();
                                cx.notify();
                            });
                        }
                    })
                    .detach();
                    true
                });
                if !matches!(keep, Ok(true)) {
                    break;
                }
            }
        }));
    }

    pub fn set_home_period(
        &mut self,
        period: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.home_period = period;
        self.load_home_data(window, cx);
        cx.notify();
    }

    pub fn toggle_home_archived(
        &mut self,
        archived: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.home_show_archived = archived;
        self.home_visible_per_bucket = 15;
        self.load_home_data(window, cx);
        cx.notify();
    }

    pub fn restore_session(
        &mut self,
        session_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.archive_session(&sid, false).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(())) => {
                        app.archived_sessions.retain(|s| s.id != session_id);
                        app.status_banner = Some("Session restored from archive.".into());
                        app.refresh_all(window, cx);
                        app.load_home_data(window, cx);
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Restore failed: {err}"));
                        cx.notify();
                    }
                    Err(err) => {
                        app.status_banner = Some(format!("Restore task failed: {err}"));
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    pub fn open_new_session_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.draft_directory.is_none() {
            let dir = self.active_directory(cx);
            if !dir.is_empty() {
                self.draft_directory = Some(dir);
            }
        }
        if self.selected_session_id.is_some() {
            self.leave_thread(window, cx);
            self.selected_session_id = None;
            self.restore_composer(None, window, cx);
        }
        self.page = Page::NewSession;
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
        if self.uploading_attachments.iter().any(|item| item.error.is_none()) {
            self.status_banner = Some("Wait for the attachment upload or cancel it before sending.".into());
            cx.notify();
            return;
        }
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
                Some(SessionMessage::User { id, text, .. }) => Some((id.clone(), text.clone())),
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
                SessionMessage::User { id, text, .. } => Some((id.clone(), text.clone())),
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
        let generation = self.generation;
        let target = self.selected_session_id.clone();
        let dir = self.active_directory(cx);
        let chooser = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Attach files or images to prompt".into()),
        });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(Some(paths))) = chooser.await {
                let _ = owner.update_in(cx, |app, window, cx| {
                    if generation == app.generation {
                        app.attach_paths(paths, target, dir, window, cx);
                    }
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
        self.goal_epoch += 1;
        let goal_epoch = self.goal_epoch;
        let task = self.runtime.spawn(async move { client.get_goal(&sid).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(goal)) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if app.generation == generation
                        && app.selected_session_id.as_deref() == Some(session_id.as_str())
                    {
                        if app.goal_epoch != goal_epoch { return; }
                        app.active_session.goal = goal;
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
        let submitted = goal.clone();
        let generation = self.generation;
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
                        if app.generation != generation || app.selected_session_id.as_ref() != Some(&sid) { return; }
                        if app.goal_input.read(cx).value().trim() == submitted {
                            app.goal_input.update(cx, |f, cx| f.set_value("", w, cx));
                        }
                        app.status_banner = Some("Goal started.".into());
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
        let generation = self.generation;
        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                if app.generation != generation || app.selected_session_id.as_ref() != Some(&sid) { return; }
                match result {
                    Ok(Ok(())) => app.reload_session_goal(sid, w, cx),
                    Ok(Err(err)) => app.status_banner = Some(format!("Could not update goal: {err}")),
                    Err(err) => app.status_banner = Some(err.to_string()),
                }
                cx.notify();
            });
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
        let generation = self.generation;
        let sid_fetch = sid.clone();
        let task = self
            .runtime
            .spawn(async move { client.export_session(&sid_fetch).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(val)) => {
                        let pretty = serde_json::to_string_pretty(&val).unwrap_or_default();
                        cx.write_to_clipboard(ClipboardItem::new_string(pretty.clone()));
                        let default_dir = std::path::PathBuf::from(app.active_directory(cx));
                        let suggested = format!("redcode-session-{sid}.json");
                        let prompt = cx.prompt_for_new_path(&default_dir, Some(&suggested));
                        let rt = app.runtime.clone();
                        app.status_banner = Some(
                            "Session JSON copied to clipboard — choose destination to save file…"
                                .into(),
                        );
                        cx.notify();
                        cx.spawn_in(window, async move |owner2, cx| {
                            if let Ok(Ok(Some(dest))) = prompt.await {
                                let dest_display = dest.display().to_string();
                                let write_res = rt
                                    .spawn(async move { tokio::fs::write(&dest, pretty).await })
                                    .await;
                                let _ = owner2.update_in(cx, |app, _, cx| {
                                    match write_res {
                                        Ok(Ok(())) => {
                                            app.status_banner = Some(format!(
                                                "Session exported to {dest_display} (and clipboard)."
                                            ));
                                        }
                                        Ok(Err(err)) => {
                                            app.status_banner = Some(format!(
                                                "Clipboard copied, but file save failed: {err}"
                                            ));
                                        }
                                        Err(err) => {
                                            app.status_banner = Some(format!(
                                                "Clipboard copied, but save task failed: {err}"
                                            ));
                                        }
                                    }
                                    cx.notify();
                                });
                            }
                        })
                        .detach();
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Session export failed: {err}"));
                        cx.notify();
                    }
                    Err(err) => {
                        app.status_banner = Some(format!("Session export interrupted: {err}"));
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    pub fn stop_local_daemon_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.status_banner = Some("Stopping local Redcode daemon…".into());
        cx.notify();
        let generation = self.generation;
        let task = self
            .runtime
            .spawn(async move { crate::daemon::stop_local_daemon().await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, _, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(())) => {
                        app.status_banner = Some("Local Redcode daemon stopped.".into());
                        app.connection = crate::state::ConnectionState::Disconnected(
                            "Daemon stopped by user.".into(),
                        );
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Stop daemon failed: {err}"));
                    }
                    Err(err) => {
                        app.status_banner = Some(format!("Stop daemon interrupted: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn restart_local_daemon_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.status_banner = Some("Restarting local Redcode daemon…".into());
        cx.notify();
        let generation = self.generation;
        let task = self.runtime.spawn(async move {
            let _ = crate::daemon::stop_local_daemon().await;
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
            crate::daemon::start_and_wait_local_daemon(std::time::Duration::from_secs(30)).await
        });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(ep)) => {
                        app.status_banner = Some("Local Redcode daemon restarted.".into());
                        app.switch_endpoint(ep, window, cx);
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Restart daemon failed: {err}"));
                        cx.notify();
                    }
                    Err(err) => {
                        app.status_banner = Some(format!("Restart daemon interrupted: {err}"));
                        cx.notify();
                    }
                }
            });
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
                let dir_vcs = dir.clone();
                let task = self.runtime.spawn(async move {
                    let entries = client
                        .fs_list(&dir, if path.is_empty() { None } else { Some(&path) })
                        .await
                        .ok();
                    let vcs = client.vcs_file_status(&dir_vcs).await.ok();
                    (entries, vcs)
                });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok((entries, vcs)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                if let Some(list) = entries {
                                    app.active_session.fs_entries = list;
                                }
                                if let Some(val) = vcs {
                                    app.vcs_file_statuses = parse_vcs_file_statuses(&val);
                                }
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

        if let Some(edit_id) = self.editing_review_comment_id.take() {
            if let Some(c) = self
                .active_session
                .review_comments
                .iter_mut()
                .find(|c| c.id == edit_id)
            {
                c.body = body.clone();
            }
            if let Some(chip) = self
                .composer_comments
                .iter_mut()
                .find(|c| c.id == edit_id)
            {
                chip.comment = body;
            }
            self.notify_workbench(cx);
            self.notify_composer(cx);
            return;
        }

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
        if self.editing_review_comment_id.as_deref() == Some(id) {
            self.editing_review_comment_id = None;
        }
        self.active_session.review_comments.retain(|c| c.id != id);
        self.composer_comments.retain(|c| c.id != id);
        self.notify_workbench(cx);
        self.notify_composer(cx);
    }

    pub fn begin_edit_review_comment(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(existing) = self
            .active_session
            .review_comments
            .iter()
            .find(|c| c.id == id)
            .cloned()
        {
            self.editing_review_comment_id = Some(id);
            self.review_comment_input.update(cx, |st, cx| {
                st.set_value(existing.body, window, cx);
                st.focus(window, cx);
            });
            self.notify_workbench(cx);
        }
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
                                        if tab.output.len() > 131_072 {
                                            let drain = tab.output.len() - 98_304;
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

    /// Attaches a live WebSocket stream to a pre-existing daemon PTY tab that wasn't connected yet.
    pub fn attach_existing_pty(
        &mut self,
        pty_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let already_connected = self
            .active_session
            .ptys
            .iter()
            .any(|p| p.info.id == pty_id && p.connected && p.stdin_tx.is_some());
        if already_connected {
            return;
        }
        let dir = self.active_directory(cx);
        if dir.is_empty() {
            return;
        }
        let client = self.client.clone();
        let generation = self.generation;
        let pid_req = pty_id.clone();
        let task = self.runtime.spawn(async move {
            let token = client.create_pty_connect_token(&dir, &pid_req).await?;
            Ok::<_, redcode_client::ClientError>((token, dir))
        });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                if let Ok(Ok((token, dir))) = res {
                    let ws_url =
                        build_pty_ws_url(app.client.endpoint(), &pty_id, &token.ticket, &dir);
                    let (stdin_tx, stdin_rx) = mpsc::unbounded_channel();
                    let (stdout_tx, mut stdout_rx) = mpsc::unbounded_channel();
                    if let Some(tab) = app
                        .active_session
                        .ptys
                        .iter_mut()
                        .find(|p| p.info.id == pty_id)
                    {
                        tab.connected = true;
                        tab.stdin_tx = Some(stdin_tx);
                    }
                    let handle = app.runtime.spawn(async move {
                        let _ = run_pty_websocket(ws_url, stdin_rx, stdout_tx).await;
                    });
                    let abort = AbortOnDrop(handle.abort_handle());
                    let pid_loop = pty_id.clone();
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
                                    .find(|p| p.info.id == pid_loop)
                                {
                                    tab.output.push_str(&chunk);
                                    if tab.output.len() > 131_072 {
                                        let drain = tab.output.len() - 98_304;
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
            });
        })
        .detach();
    }

    pub fn toggle_creator_component(
        &mut self,
        component_id: String,
        enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = self.active_directory(cx);
        let client = self.client.clone();
        let generation = self.generation;
        let task = self.runtime.spawn(async move {
            client
                .creator_component_control(&dir, &component_id, enabled)
                .await
        });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(_)) => {
                        app.status_banner = Some(if enabled {
                            "Creator component enabled.".into()
                        } else {
                            "Creator component disabled.".into()
                        });
                        app.load_inspector_tab_data(InspectorTab::Creator, window, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Component toggle failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Component task failed: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn toggle_creator_plugin(
        &mut self,
        plugin_id: String,
        enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = self.active_directory(cx);
        let client = self.client.clone();
        let generation = self.generation;
        let task = self.runtime.spawn(async move {
            client
                .creator_plugin_control(&dir, &plugin_id, enabled)
                .await
        });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(_)) => {
                        app.status_banner = Some(if enabled {
                            "Creator plugin enabled.".into()
                        } else {
                            "Creator plugin disabled.".into()
                        });
                        app.load_inspector_tab_data(InspectorTab::Creator, window, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Plugin toggle failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Plugin task failed: {e}")),
                }
                cx.notify();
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

    fn showing_harnesses(&self) -> bool {
        matches!(self.page, Page::Harnesses | Page::Workers) && self.agents_view == AgentsView::Harness
    }

    pub(crate) fn schedule_harness_refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.harness_control.poll += 1;
        if !self.showing_harnesses() && !self.has_harness_work() {
            return;
        }
        let poll = self.harness_control.poll;
        let generation = self.generation;
        let delay = if self.showing_harnesses() { 3 } else { 5 };
        cx.spawn_in(window, async move |owner, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(delay)).await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation == generation && app.harness_control.poll == poll
                    && (app.showing_harnesses() || app.has_harness_work())
                {
                    app.load_agents_view_data(AgentsView::Harness, window, cx);
                }
            });
        }).detach();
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
                    let wrk_att = client.workers_attention().await.ok();
                    (forms, perms, wrk_att)
                });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok((forms, perms, wrk_att)) = task.await {
                        let _ = owner.update_in(cx, |app, window, cx| {
                            if app.generation == generation {
                                app.sync_form_drafts(&forms, window, cx);
                                app.global_forms = forms;
                                app.global_permissions = perms;
                                app.workers_attention_items = wrk_att;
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
            AgentsView::Usage if self.harness_control.usage_limits => {
                self.load_agents_view_data(AgentsView::Harness, window, cx);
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
            AgentsView::Sessions => {
                let task = self.runtime.spawn(async move {
                    let sessions = client.list_sessions().await.ok();
                    let active = client.list_active_sessions().await.ok();
                    (sessions, active)
                });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok((sessions, active)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                if let Some(list) = sessions {
                                    app.sessions = list;
                                }
                                if let Some(act) = active {
                                    app.active_sessions = act.into_keys().collect();
                                }
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            AgentsView::Harness => {
                self.harness_control.poll += 1;
                self.harness_control.checking_limits = true;
                let poll = self.harness_control.poll;
                let task = self.runtime.spawn(async move { client.list_harnesses().await });
                cx.spawn_in(window, async move |owner, cx| {
                    let result = task.await;
                    let _ = owner.update_in(cx, |app, window, cx| {
                        if app.generation != generation || app.harness_control.poll != poll {
                            return;
                        }
                        let snap = result.ok().and_then(Result::ok);
                        let stale = snap.is_none();
                        app.harness_control.checking_limits = false;
                        if app.agents_view == AgentsView::Usage && app.harness_control.usage_limits {
                            cx.notify();
                        }
                        if app.harness_control.stale != stale || (!stale && snap != app.harnesses) {
                            app.harness_control.stale = stale;
                            if snap.is_some() {
                                let reload = app.harness_inspected_run.as_ref().and_then(|(id, detail)| {
                                    let current = snap.as_ref()?.runs.iter().find(|run| &run.id == id)?;
                                    let previous = serde_json::from_value::<redcode_client::HarnessRun>(detail["run"].clone()).ok();
                                    (app.showing_harnesses() && previous.as_ref() != Some(current)).then(|| id.clone())
                                });
                                app.harnesses = snap;
                                if let Some(run_id) = reload {
                                    app.inspect_harness_run_action(run_id, window, cx);
                                }
                            }
                            app.sync_keep_awake();
                            cx.notify();
                        }
                        app.schedule_harness_refresh(window, cx);
                    });
                })
                .detach();
            }
            AgentsView::Servers => {
                let task = self.runtime.spawn(async move { client.list_workers().await });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok(Ok(snap)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                app.workers = Some(snap);
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            AgentsView::ProjectEnvironments => {
                let task = self.runtime.spawn(async move {
                    if dir.is_empty() {
                        client.list_project_environments().await
                    } else {
                        client.list_project_environments_for(&dir).await
                    }
                });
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
                self.ensure_home_telemetry_poll(window, cx);
                let task = self.runtime.spawn(async move {
                    let res = client.host_resources().await.ok();
                    let sys = client.system_info().await.ok();
                    (res, sys)
                });
                cx.spawn_in(window, async move |owner, cx| {
                    if let Ok((res, sys)) = task.await {
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.generation == generation {
                                if let Some(val) = res {
                                    app.host_resources = Some(val);
                                }
                                if let Some(val) = sys {
                                    app.system_info = Some(val);
                                }
                                app.record_resource_sample();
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

    pub fn start_memory_capture_kind(
        &mut self,
        kind: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let task = self.runtime.spawn(async move {
            client
                .start_memory_capture_with(serde_json::json!({ "kind": kind }))
                .await
        });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(_)) => {
                        app.status_banner = Some(format!("Memory capture ({kind}) started."));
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

    pub fn cancel_memory_capture_action(
        &mut self,
        capture_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.cancel_memory_capture(&capture_id).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(_)) = task.await {
                let _ = owner.update_in(cx, |app, w, cx| {
                    app.status_banner = Some("Memory capture cancelled.".into());
                    app.load_agents_view_data(AgentsView::Memory, w, cx);
                });
            }
        })
        .detach();
    }

    pub fn delete_memory_capture_action(
        &mut self,
        capture_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.delete_memory_capture(&capture_id).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(())) = task.await {
                let _ = owner.update_in(cx, |app, w, cx| {
                    app.status_banner = Some("Memory capture deleted.".into());
                    app.load_agents_view_data(AgentsView::Memory, w, cx);
                });
            }
        })
        .detach();
    }

    pub fn probe_worker_action(
        &mut self,
        worker_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let wid = worker_id.clone();
        let task = self.runtime.spawn(async move { client.probe_worker(&wid).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(_)) => {
                        app.status_banner = Some(format!("Probed worker {worker_id}."));
                        app.load_agents_view_data(AgentsView::Servers, w, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Probe failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Probe interrupted: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn remove_worker_action(
        &mut self,
        worker_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let wid = worker_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.remove_worker(&wid).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(())) => {
                        app.status_banner = Some(format!("Removed worker {worker_id}."));
                        app.load_agents_view_data(AgentsView::Servers, w, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Remove worker failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Remove worker interrupted: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn toggle_hub_automation(
        &mut self,
        session_id: String,
        automation_id: String,
        enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let task = self.runtime.spawn(async move {
            client
                .control_session_automation(&session_id, &automation_id, enabled)
                .await
        });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(_)) = task.await {
                let _ = owner.update_in(cx, |app, w, cx| {
                    app.status_banner = Some(if enabled {
                        "Automation resumed.".into()
                    } else {
                        "Automation paused.".into()
                    });
                    app.load_agents_view_data(AgentsView::Automations, w, cx);
                });
            }
        })
        .detach();
    }

    pub fn delete_hub_automation(
        &mut self,
        session_id: String,
        automation_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let task = self.runtime.spawn(async move {
            client
                .remove_session_automation(&session_id, &automation_id)
                .await
        });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(())) = task.await {
                let _ = owner.update_in(cx, |app, w, cx| {
                    app.status_banner = Some("Automation deleted.".into());
                    app.load_agents_view_data(AgentsView::Automations, w, cx);
                });
            }
        })
        .detach();
    }

    pub fn remove_worktree_action(
        &mut self,
        worktree_path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.remove_worktree(&worktree_path).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(())) => {
                        app.status_banner = Some("Worktree removed.".into());
                        app.load_agents_view_data(AgentsView::Worktrees, w, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Remove worktree failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Remove worktree interrupted: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Persists a partial configuration patch to `PATCH /api/experimental/config`.
    pub fn patch_server_config(
        &mut self,
        patch: serde_json::Value,
        ok_message: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = self.active_directory(cx);
        let client = self.client.clone();
        let generation = self.generation;
        let task = self
            .runtime
            .spawn(async move { client.update_config(&dir, patch).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, _, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(_)) => app.status_banner = Some(ok_message),
                    Ok(Err(e)) => app.status_banner = Some(format!("Config save failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Config save interrupted: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn flush_usage_reporter_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let generation = self.generation;
        let task = self
            .runtime
            .spawn(async move { client.flush_usage_reporter().await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(())) => {
                        app.status_banner = Some("Usage reporter flushed.".into());
                        app.load_settings_section_data(SettingsSection::Reporting, w, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Flush failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Flush interrupted: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn retry_usage_delivery_action(
        &mut self,
        delivery_id: String,
        current_dest: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let generation = self.generation;
        let task = self
            .runtime
            .spawn(async move { client.retry_usage_delivery(&delivery_id, current_dest).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(_)) => {
                        app.status_banner = Some("Usage delivery retry queued.".into());
                        app.load_settings_section_data(SettingsSection::Reporting, w, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Retry delivery failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Retry delivery interrupted: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn mcp_remove_action(
        &mut self,
        server_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = self.active_directory(cx);
        let client = self.client.clone();
        let generation = self.generation;
        let task = self
            .runtime
            .spawn(async move { client.mcp_remove(&dir, &server_name).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(())) => {
                        app.status_banner = Some("MCP server removed.".into());
                        app.load_settings_section_data(SettingsSection::Extensions, w, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("MCP remove failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("MCP remove interrupted: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn mcp_reload_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = self.active_directory(cx);
        let client = self.client.clone();
        let generation = self.generation;
        let task = self
            .runtime
            .spawn(async move { client.mcp_reload(&dir).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(())) => {
                        app.status_banner = Some("MCP configuration reloaded.".into());
                        app.load_settings_section_data(SettingsSection::Extensions, w, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("MCP reload failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("MCP reload interrupted: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn check_plugins_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let generation = self.generation;
        let task = self
            .runtime
            .spawn(async move { client.check_plugins().await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(_)) => {
                        app.status_banner = Some("Plugin update check complete.".into());
                        app.load_settings_section_data(SettingsSection::Extensions, w, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Plugin check failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Plugin check interrupted: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn refresh_model_catalog_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let dir = self.active_directory(cx);
        let generation = self.generation;
        let task = self
            .runtime
            .spawn(async move { client.refresh_model_catalog().await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(_)) => {
                        app.status_banner = Some("Model catalog refreshed from server.".into());
                        if !dir.is_empty() {
                            app.load_catalog_for_directory(dir, w, cx);
                        }
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Catalog refresh failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Catalog refresh interrupted: {e}")),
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
                .map_err(|e| (format!("Voice encoder task failed: {e}"), None))?
                .map_err(|e| (e, None))?;
                let b64 = encoded.0;
                match client.voice_transcribe(&dir, &b64).await {
                    Ok(text) => Ok::<(String, String), (String, Option<String>)>((text, b64)),
                    Err(e) => Err((e.to_string(), Some(b64))),
                }
            });

            cx.spawn_in(window, async move |owner, cx| {
                let res = task.await;
                let _ = owner.update_in(cx, |app, window, cx| {
                    if app.generation != generation {
                        return;
                    }
                    match res {
                        Ok(Ok((transcript, _))) => {
                            app.last_voice_wav_b64 = None;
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
                        Ok(Err((err, wav_b64))) => {
                            app.last_voice_wav_b64 = wav_b64;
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

    pub fn cancel_voice_recording(&mut self, cx: &mut Context<Self>) {
        self.voice_tick_task = None;
        self.voice_recorder = None;
        self.voice_state = crate::voice::VoiceCaptureState::Idle;
        self.status_banner = Some("Voice recording cancelled.".into());
        cx.notify();
    }

    pub fn retry_voice_transcription(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(b64) = self.last_voice_wav_b64.clone() else {
            return;
        };
        self.voice_state = crate::voice::VoiceCaptureState::Transcribing;
        self.status_banner = Some("Retrying voice transcription…".into());
        cx.notify();
        let client = self.client.clone();
        let dir = self.active_directory(cx);
        let generation = self.generation;
        let task = self
            .runtime
            .spawn(async move { client.voice_transcribe(&dir, &b64).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(transcript)) => {
                        app.last_voice_wav_b64 = None;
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
                        }
                        app.voice_state = crate::voice::VoiceCaptureState::Idle;
                    }
                    Ok(Err(err)) => {
                        let safe = crate::engine::redact_sensitive_text(&err.to_string());
                        app.voice_state = crate::voice::VoiceCaptureState::Error(safe.clone());
                        app.status_banner = Some(format!("Retry failed: {safe}"));
                    }
                    Err(err) => {
                        app.voice_state =
                            crate::voice::VoiceCaptureState::Error(err.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn handle_dropped_paths(
        &mut self,
        paths: Vec<std::path::PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.composer_drag_over = false;
        self.attach_paths(paths, self.selected_session_id.clone(), self.active_directory(cx), window, cx);
    }

    pub(crate) fn attach_paths(
        &mut self,
        paths: Vec<std::path::PathBuf>,
        owner: Option<String>,
        dir: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let files: Vec<std::path::PathBuf> = paths.into_iter().filter(|p| p.is_file()).collect();
        if files.is_empty() {
            cx.notify();
            return;
        }

        let endpoint_url = self.client.endpoint().url.clone();
        let is_local = is_local_endpoint_url(&endpoint_url);

        if is_local {
            let mut added = 0usize;
            let (attachments, _, meta) = self.draft_attachments(owner.as_deref());
            for path in files {
                let att = attachment_from_path(&path);
                if !attachments.iter().any(|a| a.path == att.path) {
                    let size = std::fs::metadata(&path).ok().map(|m| m.len());
                    meta.insert(att.path.clone(), (true, size));
                    attachments.push(att);
                    added += 1;
                }
            }
            if added > 0 {
                self.status_banner = Some(format!(
                    "Attached {added} file{}.",
                    if added == 1 { "" } else { "s" }
                ));
            }
            self.notify_composer(cx);
            cx.notify();
            return;
        }

        // Remote server: stream each dropped file to `/api/experimental/fs/write`
        let generation = self.generation;
        for (idx, path) in files.into_iter().enumerate() {
            let att = attachment_from_path(&path);
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let upload_id = format!(
                "upl-{}-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0),
                idx
            );
            self.draft_attachments(owner.as_deref()).1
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
            let target = owner.clone();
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
                    if app.upload_abort_handles.remove(&upload_id).is_none() {
                        return;
                    }
                    let result = res.unwrap_or_else(|_| Err("Upload stopped.".to_owned()));
                    app.finish_attachment(target.as_deref(), &upload_id, result);
                    app.notify_composer(cx);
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

    // ---------- Wave 10: Workbench, Extensions & Agents Hub Deep Actions ----------

    pub fn resize_active_pty(
        &mut self,
        cols: u16,
        rows: u16,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pty_cols = cols.clamp(40, 240);
        self.pty_rows = rows.clamp(12, 90);
        let Some(pty_id) = self
            .active_session
            .active_pty_id
            .clone()
            .or_else(|| self.active_session.ptys.first().map(|p| p.info.id.clone()))
        else {
            cx.notify();
            return;
        };
        let dir = self.active_directory(cx);
        let client = self.client.clone();
        let c = self.pty_cols;
        let r = self.pty_rows;
        let task = self.runtime.spawn(async move {
            client
                .update_pty(&dir, &pty_id, Some(c), Some(r), None)
                .await
        });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(_)) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    app.status_banner = Some(format!("Resized PTY to {c}×{r}."));
                    app.notify_workbench(cx);
                });
            }
        })
        .detach();
        self.notify_workbench(cx);
    }

    pub fn commit_rename_pty(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pty_id) = self.renaming_pty_id.take() else {
            return;
        };
        let title = self.pty_rename_input.read(cx).value().trim().to_owned();
        if title.is_empty() {
            self.notify_workbench(cx);
            return;
        }
        let dir = self.active_directory(cx);
        let client = self.client.clone();
        let pid = pty_id.clone();
        let t = title.clone();
        let task = self
            .runtime
            .spawn(async move { client.update_pty(&dir, &pid, None, None, Some(&t)).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(_)) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if let Some(p) = app
                        .active_session
                        .ptys
                        .iter_mut()
                        .find(|p| p.info.id == pty_id)
                    {
                        p.info.title = Some(title);
                    }
                    app.notify_workbench(cx);
                });
            }
        })
        .detach();
    }

    pub fn search_workspace_files_action(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let query = self.file_search_input.read(cx).value().trim().to_owned();
        if query.is_empty() {
            self.file_search_results.clear();
            self.notify_workbench(cx);
            return;
        }
        let dir = self.active_directory(cx);
        let client = self.client.clone();
        let generation = self.generation;
        let task = self
            .runtime
            .spawn(async move { client.fs_find(&dir, &query, 60).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(found)) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if app.generation == generation {
                        app.file_search_results = found;
                        app.notify_workbench(cx);
                    }
                });
            }
        })
        .detach();
    }

    pub fn open_file_in_tab(
        &mut self,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.open_file_tabs.iter().any(|p| p == &path) {
            self.open_file_tabs.push(path.clone());
            if self.open_file_tabs.len() > 16 {
                self.open_file_tabs.remove(0);
            }
        }
        self.open_fs_file(path, window, cx);
    }

    pub fn close_file_tab(
        &mut self,
        path: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_file_tabs.retain(|p| p != path);
        if self.active_session.fs_selected_file.as_deref() == Some(path) {
            if let Some(next) = self.open_file_tabs.last().cloned() {
                self.open_fs_file(next, window, cx);
            } else {
                self.active_session.fs_selected_file = None;
                self.active_session.fs_file_content = None;
                self.notify_workbench(cx);
            }
        } else {
            self.notify_workbench(cx);
        }
    }

    pub fn import_claude_hooks_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = self.active_directory(cx);
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.import_claude_hooks(&dir).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(_)) => {
                        app.status_banner = Some("Imported Claude hooks into workspace.".into());
                        app.load_delivery_deep_data(w, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Import hooks failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Import hooks error: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_office_file_preview(
        &mut self,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = self.active_directory(cx);
        let client = self.client.clone();
        let p_req = path.clone();
        self.office_selected_file = Some(path.clone());
        self.office_preview_content = Some("Loading document preview…".into());
        self.notify_workbench(cx);
        let task = self
            .runtime
            .spawn(async move { client.fs_read_text(&dir, &p_req).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, _, cx| {
                match res {
                    Ok(Ok(txt)) => {
                        app.office_preview_content = Some(txt);
                    }
                    Ok(Err(e)) => {
                        app.office_preview_content = Some(format!(
                            "Binary Office document ({e}). Click \"Open in OS\" to launch in Microsoft Office / LibreOffice."
                        ));
                    }
                    Err(e) => {
                        app.office_preview_content = Some(format!("Preview error: {e}"));
                    }
                }
                app.notify_workbench(cx);
            });
        })
        .detach();
    }

    pub fn browser_navigate(&mut self, url: String, window: &mut Window, cx: &mut Context<Self>) {
        let clean = url.trim().to_owned();
        if clean.is_empty() {
            return;
        }
        if let Some(cur) = self.browser_history_cursor {
            self.browser_history.truncate(cur + 1);
        }
        if self.browser_history.last().map(String::as_str) != Some(clean.as_str()) {
            self.browser_history.push(clean.clone());
        }
        self.browser_history_cursor = Some(self.browser_history.len().saturating_sub(1));
        self.browser_url_input
            .update(cx, |st, cx| st.set_value(clean.clone(), window, cx));
        cx.open_url(&clean);
        self.notify_workbench(cx);
    }

    pub fn browser_step_history(
        &mut self,
        delta: isize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(cur) = self.browser_history_cursor else {
            return;
        };
        let next = (cur as isize + delta).clamp(0, self.browser_history.len().saturating_sub(1) as isize) as usize;
        self.browser_history_cursor = Some(next);
        if let Some(url) = self.browser_history.get(next).cloned() {
            self.browser_url_input
                .update(cx, |st, cx| st.set_value(url, window, cx));
        }
        self.notify_workbench(cx);
    }

    pub fn add_ssh_target_from_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let host = self.ssh_host_input.read(cx).value().trim().to_owned();
        if host.is_empty() {
            self.status_banner = Some("Enter an SSH hostname or IP.".into());
            cx.notify();
            return;
        }
        let label = self.ssh_label_input.read(cx).value().trim().to_owned();
        let user = self.ssh_user_input.read(cx).value().trim().to_owned();
        let port: u16 = self
            .ssh_port_input
            .read(cx)
            .value()
            .trim()
            .parse()
            .unwrap_or(22);
        let id = format!("ssh-{}", self.ssh_targets.len() + 1);
        self.ssh_targets.push(crate::persistence::SshTarget {
            id,
            label: if label.is_empty() { host.clone() } else { label },
            host,
            port,
            user: if user.is_empty() { "root".into() } else { user },
            directory: String::new(),
        });
        self.ssh_label_input
            .update(cx, |st, cx| st.set_value("", window, cx));
        self.ssh_host_input
            .update(cx, |st, cx| st.set_value("", window, cx));
        self.persist_prefs();
        self.status_banner = Some("Saved SSH target profile.".into());
        cx.notify();
    }

    pub fn remove_ssh_target(&mut self, id: &str, cx: &mut Context<Self>) {
        self.ssh_targets.retain(|t| t.id != id);
        self.persist_prefs();
        cx.notify();
    }

    pub fn check_for_desktop_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        self.updater_check_status = Some("Checking daemon & release channel…".into());
        self.notify_workbench(cx);
        let task = self.runtime.spawn(async move { client.server_info().await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, _, cx| {
                app.updater_check_status = Some(match res {
                    Ok(Ok(info)) => format!(
                        "Up to date · Desktop 0.1.0 · Daemon v{}",
                        info.version
                    ),
                    _ => "Desktop 0.1.0 (local workspace build · daemon offline)".into(),
                });
                app.notify_workbench(cx);
            });
        })
        .detach();
    }

    // ---------- Wave 10: Agents Hub Deep Actions ----------

    pub fn steer_or_queue_session_from_hub(
        &mut self,
        session_id: String,
        delivery: redcode_client::PromptDelivery,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self.fleet_steer_input.read(cx).value().trim().to_owned();
        if text.is_empty() {
            return;
        }
        self.fleet_steer_input
            .update(cx, |st, cx| st.set_value("", window, cx));
        let client = self.client.clone();
        let sid = session_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.send_prompt_with_options(&sid, &text, Some(delivery), &[]).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, _, cx| {
                match res {
                    Ok(Ok(())) => {
                        app.fleet_steer_session_id = None;
                        app.status_banner = Some("Sent follow-up prompt to session.".into());
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Steer failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Steer error: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn interrupt_session_by_id(
        &mut self,
        session_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.interrupt_session(&session_id).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(_)) = task.await {
                let _ = owner.update_in(cx, |app, w, cx| {
                    app.status_banner = Some("Interrupted session.".into());
                    app.load_agents_view_data(AgentsView::Sessions, w, cx);
                });
            }
        })
        .detach();
    }

    pub fn inspect_harness_run_action(
        &mut self,
        run_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        self.harness_control.revision += 1;
        let revision = self.harness_control.revision;
        if self.harness_control.inspecting.as_ref()!=Some(&run_id) {
            self.harness_control.loading=Some(run_id.clone());
            self.harness_inspected_run=None;
            cx.notify();
        }
        let generation = self.generation;
        let rid = run_id.clone();
        let task = self.runtime.spawn(async move { client.read_harness_run(&rid).await });
        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation || app.harness_control.revision != revision { return; }
                app.harness_control.loading=None;
                match result {
                    Ok(Ok(val)) => {
                        if val["run"]["id"].as_str()!=Some(run_id.as_str()) {
                            app.status_banner=Some("The execution host returned a different run.".into());
                            cx.notify();
                            return;
                        }
                        app.sync_harness_questions(&run_id,&val,window,cx);
                        let output = app.harness_control.output.entry(run_id.clone()).or_default();
                        if output.max_offset().y + output.offset().y < reddb_design_system_gpui::gpui::px(24.) {
                            output.scroll_to_bottom();
                        }
                        if app.harness_control.inspecting.as_ref() != Some(&run_id) {
                            if let Some(id) = app.harness_control.inspecting.replace(run_id.clone()) {
                                let text = app.harness_followup_input.read(cx).value().to_string();
                                if !text.is_empty() {
                                    app.harness_control.selection.insert(id.clone(),app.harness_followup_input.read(cx).selected_range());
                                    app.harness_control.drafts.insert(id, text);
                                }
                            }
                            let draft = app.harness_control.drafts.remove(&run_id).unwrap_or_default();
                            let selection=app.harness_control.selection.remove(&run_id);
                            app.harness_followup_input.update(cx, |st, cx| {
                                st.set_value(draft, window, cx);
                                if let Some(range)=selection && range.end<=st.text().len(){st.set_selected_range(range,cx);}
                            });
                        }
                        let running = matches!(val["run"]["state"].as_str(), Some("starting" | "running" | "waiting"))
                            || val["tasks"].as_array().is_some_and(|tasks| tasks.iter().any(|t| t["status"] == "running"));
                        if running {
                            let rid = run_id.clone();
                            cx.spawn_in(window, async move |owner, cx| {
                                cx.background_executor().timer(std::time::Duration::from_millis(1500)).await;
                                let _ = owner.update_in(cx, |app, w, cx| {
                                    if app.generation == generation && app.harness_control.revision == revision
                                        && matches!(app.page, Page::Harnesses | Page::Workers)
                                        && app.agents_view == AgentsView::Harness {
                                        app.inspect_harness_run_action(rid, w, cx);
                                    }
                                });
                            }).detach();
                        }
                        if let Some(run) = app.harnesses.as_mut().and_then(|snap| snap.runs.iter_mut().find(|r| r.id == run_id))
                            && let Ok(updated) = serde_json::from_value(val["run"].clone()) {
                            *run = updated;
                        }
                        app.harness_inspected_run = Some((run_id, val));
                        app.sync_keep_awake();
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Cannot inspect run: {e}")),
                    Err(e) => app.status_banner = Some(e.to_string()),
                }
                cx.notify();
            });
        }).detach();
    }

    pub fn prompt_harness_run_action(
        &mut self,
        run_id: String,
        steer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self.harness_followup_input.read(cx).value().trim().to_owned();
        let Some(id) = self.harness_control.begin(&run_id, &text) else { return; };
        let client = self.client.clone();
        let rid = run_id.clone();
        let body = text.clone();
        let delivery = if steer { "steer" } else { "queue" };
        let generation=self.generation;
        let task = self.runtime.spawn(async move {
            client.prompt_harness_run(&rid, &id, &body, delivery).await
        });
        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                if app.generation!=generation {return;}
                app.harness_control.finish(&run_id, matches!(result, Ok(Ok(()))));
                match result {
                    Ok(Ok(())) => {
                        if app.harness_control.inspecting.as_ref() == Some(&run_id) {
                            if app.harness_followup_input.read(cx).value().trim() == text {
                                app.harness_followup_input.update(cx, |st, cx| st.set_value("", w, cx));
                            }
                        } else if app.harness_control.drafts.get(&run_id).is_some_and(|s| s.trim() == text) {
                            app.harness_control.drafts.remove(&run_id);
                            app.harness_control.selection.remove(&run_id);
                        }
                        app.status_banner = Some("Instruction accepted.".into());
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Harness prompt failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Harness prompt error: {e}")),
                }
                if app.harness_inspected_run.as_ref().is_some_and(|(id, _)| id == &run_id) {
                    app.inspect_harness_run_action(run_id, w, cx);
                }
                cx.notify();
            });
        }).detach();
    }

    pub fn respond_harness_action(
        &mut self, run: String, answer: Option<Value>, window: &mut Window, cx: &mut Context<Self>,
    ) {
        if !self.harness_control.pending.insert(run.clone()) { return; }
        let generation=self.generation;
        let client = self.client.clone();
        let rid = run.clone();
        let task = self.runtime.spawn(async move {
            match answer {
                Some(payload) => client.answer_harness_run(&rid, payload).await,
                None => client.resume_harness_run(&rid).await.map(|_| ()),
            }
        });
        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation!=generation {return;}
                app.harness_control.pending.remove(&run);
                app.status_banner = match result {
                    Ok(Ok(())) => None,
                    Ok(Err(error)) => Some(error.to_string()),
                    Err(error) => Some(error.to_string()),
                };
                if app.harness_inspected_run.as_ref().is_some_and(|(id, _)| id == &run) {
                    app.inspect_harness_run_action(run, window, cx);
                }
                app.load_agents_view_data(AgentsView::Harness, window, cx);
                cx.notify();
            });
        }).detach();
    }

    pub fn close_or_reconcile_harness_run(
        &mut self,
        run_id: String,
        reconcile: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let rid = run_id.clone();
        let task = self.runtime.spawn(async move {
            if reconcile {
                client.reconcile_harness_run(&rid).await.map(|_| ())
            } else {
                client.close_harness_run(&rid).await
            }
        });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(())) = task.await {
                let _ = owner.update_in(cx, |app, w, cx| {
                    app.status_banner = Some(if reconcile {
                        "Reconciled harness run.".into()
                    } else {
                        "Closed harness run.".into()
                    });
                    if !reconcile
                        && app
                            .harness_inspected_run
                            .as_ref()
                            .is_some_and(|(id, _)| id == &run_id)
                    {
                        app.harness_inspected_run = None;
                    }
                    app.load_agents_view_data(AgentsView::Harness, w, cx);
                });
            }
        })
        .detach();
    }

    pub fn install_or_login_harness(
        &mut self,
        provider_id: String,
        install: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let pid = provider_id.clone();
        let task = self.runtime.spawn(async move {
            if install {
                client.install_harness(&pid).await
            } else {
                client.login_harness(&pid).await
            }
        });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(payload)) => {
                        if install {
                            app.status_banner = Some(format!("Installed harness `{provider_id}`."));
                        } else {
                            let auth_url = payload
                                .get("url")
                                .and_then(|v| v.as_str())
                                .filter(|u| u.starts_with("https://") || u.starts_with("http://"));
                            let device_code = payload.get("code").and_then(|v| v.as_str());
                            if let Some(url) = auth_url {
                                cx.open_url(url);
                            }
                            app.status_banner = Some(match (auth_url, device_code) {
                                (Some(_), Some(code)) => format!(
                                    "Opened sign-in for `{provider_id}` in browser · code: {code}"
                                ),
                                (Some(_), None) => format!(
                                    "Opened sign-in for `{provider_id}` in browser. Complete authorization, then Probe."
                                ),
                                (None, Some(code)) => {
                                    format!("Sign-in started for `{provider_id}` · code: {code}")
                                }
                                (None, None) => {
                                    format!("Started login for harness `{provider_id}`.")
                                }
                            });
                        }
                        app.load_agents_view_data(AgentsView::Harness, w, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Harness action failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Harness task error: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn worktree_lifecycle_action(
        &mut self,
        worktree_path: String,
        action: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let msg = self.worktree_checkpoint_msg.read(cx).value().trim().to_owned();
        let wt = worktree_path.clone();
        let task = self.runtime.spawn(async move {
            let projects = client.list_projects().await.unwrap_or_default();
            let norm_wt = wt.replace('\\', "/").to_lowercase();
            let pid = projects
                .iter()
                .find(|p| {
                    let pd = p.worktree.as_deref().unwrap_or("").replace('\\', "/").to_lowercase();
                    !pd.is_empty() && (norm_wt.starts_with(&pd) || pd.starts_with(&norm_wt))
                })
                .or_else(|| projects.first())
                .map(|p| p.id.clone())
                .unwrap_or_else(|| "default".into());
            match action {
                "inspect" => client.inspect_worktree(&pid, &wt, "main").await,
                "checkpoint" => {
                    client
                        .checkpoint_worktree(
                            &pid,
                            &wt,
                            if msg.is_empty() { "checkpoint" } else { &msg },
                        )
                        .await
                }
                "integrate" => client.integrate_worktree(&pid, &wt, "main", "HEAD", "main").await,
                "archive" => client.archive_worktree(&pid, &wt).await,
                "refresh" => client.refresh_worktrees(&pid).await.map(|_| serde_json::json!({})),
                _ => Ok(serde_json::json!({})),
            }
        });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(val)) => {
                        if action == "inspect" {
                            app.worktree_inspect_result = Some((worktree_path, val));
                        } else {
                            app.status_banner = Some(format!("Worktree `{action}` succeeded."));
                            app.load_agents_view_data(AgentsView::Worktrees, w, cx);
                        }
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Worktree {action} failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Worktree {action} error: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn todo_integration_action(
        &mut self,
        task_id: String,
        apply: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(sid) = self.selected_session_id.clone() else {
            return;
        };
        let target_wt = self
            .worktrees
            .first()
            .map(|w| w.path.clone())
            .unwrap_or_else(|| self.active_directory(cx));
        let client = self.client.clone();
        let task = self.runtime.spawn(async move {
            if apply {
                client.apply_todo_integration(&sid, &task_id).await
            } else {
                client
                    .prepare_todo_integration(&sid, &task_id, &target_wt)
                    .await
            }
        });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(_)) => {
                        app.status_banner = Some(if apply {
                            "Applied task worktree integration.".into()
                        } else {
                            "Prepared task worktree integration.".into()
                        });
                        app.load_agents_view_data(AgentsView::Tasks, w, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Integration failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Integration error: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn run_project_env_action(
        &mut self,
        recipe_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = self.active_directory(cx);
        let client = self.client.clone();
        let task = self.runtime.spawn(async move {
            client
                .run_project_environment(&dir, serde_json::json!({ "id": recipe_id }))
                .await
        });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(_)) => {
                        app.status_banner = Some("Triggered project environment recipe.".into());
                        app.load_agents_view_data(AgentsView::ProjectEnvironments, w, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Run recipe failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Run recipe error: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn answer_worker_attention_action(
        &mut self,
        payload: Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.workers_answer(payload).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(_)) => {
                        app.status_banner = Some("Answered worker batch approval.".into());
                        app.load_agents_view_data(AgentsView::Inbox, w, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Worker answer failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Worker answer error: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ---------- Wave 11: Deep Settings Actions ----------

    pub fn save_usage_reporter_config(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.usage_url_input.read(cx).value().trim().to_owned();
        let queue = self.usage_queue_input.read(cx).value().trim().to_owned();
        let secret = self.usage_secret_input.read(cx).value().trim().to_owned();
        let mut payload = serde_json::json!({
            "enabled": self.usage_enabled_draft,
            "transport": self.usage_transport,
            "url": url,
            "queue": queue,
        });
        if !secret.is_empty()
            && let Some(obj) = payload.as_object_mut()
        {
            obj.insert("secret".into(), serde_json::json!(secret));
        }
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.configure_usage_reporter(payload).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(val)) => {
                        app.usage_reporter = Some(val);
                        app.status_banner = Some("Saved Usage Reporting configuration.".into());
                        app.load_settings_section_data(
                            crate::state::SettingsSection::Reporting,
                            w,
                            cx,
                        );
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Save usage config failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Save usage config error: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn add_mcp_server_from_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.mcp_name_input.read(cx).value().trim().to_owned();
        let target = self.mcp_cmd_or_url_input.read(cx).value().trim().to_owned();
        if name.is_empty() || target.is_empty() {
            self.status_banner = Some("Enter both MCP server name and command or URL.".into());
            cx.notify();
            return;
        }
        let dir = self.active_directory(cx);
        let config = if self.mcp_transport == "remote"
            || target.starts_with("http://")
            || target.starts_with("https://")
        {
            serde_json::json!({ "type": "remote", "url": target })
        } else {
            let parts: Vec<&str> = target.split_whitespace().collect();
            serde_json::json!({ "type": "local", "command": parts })
        };
        let client = self.client.clone();
        let n = name.clone();
        let task = self
            .runtime
            .spawn(async move { client.mcp_add(&dir, &n, config).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(_)) => {
                        app.mcp_name_input
                            .update(cx, |st, cx| st.set_value("", w, cx));
                        app.mcp_cmd_or_url_input
                            .update(cx, |st, cx| st.set_value("", w, cx));
                        app.status_banner = Some(format!("Added MCP server `{name}`."));
                        app.load_settings_section_data(
                            crate::state::SettingsSection::Extensions,
                            w,
                            cx,
                        );
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Add MCP failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Add MCP error: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn update_plugin_action(
        &mut self,
        plugin_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = self.active_directory(cx);
        let client = self.client.clone();
        let pid = plugin_id.clone();
        let task = self.runtime.spawn(async move {
            client
                .update_plugin(serde_json::json!({ "id": pid, "directory": dir }))
                .await
        });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(_)) => {
                        app.status_banner = Some(format!("Updated plugin `{plugin_id}`."));
                        app.load_settings_section_data(
                            crate::state::SettingsSection::Extensions,
                            w,
                            cx,
                        );
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Update plugin failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Update plugin error: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn provider_maintenance_action(
        &mut self,
        provider_id: String,
        action: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let pid = provider_id.clone();
        let task = self.runtime.spawn(async move {
            match action {
                "refresh" => client.refresh_provider(&pid).await,
                "check" => client.check_integration(&pid).await,
                "remove" => client.remove_provider(&pid, false).await,
                _ => Ok(serde_json::json!({})),
            }
        });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(_)) => {
                        app.status_banner =
                            Some(format!("Provider `{provider_id}` {action} succeeded."));
                        app.load_settings_section_data(
                            crate::state::SettingsSection::Providers,
                            w,
                            cx,
                        );
                    }
                    Ok(Err(e)) => {
                        app.status_banner = Some(format!("Provider {action} failed: {e}"));
                    }
                    Err(e) => app.status_banner = Some(format!("Provider {action} error: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn connect_external_provider_from_inputs(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = self.ext_provider_name_input.read(cx).value().trim().to_owned();
        let url = self.ext_provider_url_input.read(cx).value().trim().to_owned();
        let key = self.ext_provider_key_input.read(cx).value().trim().to_owned();
        if name.is_empty() || url.is_empty() {
            self.status_banner = Some("Enter provider ID and OpenAI-compatible base URL.".into());
            cx.notify();
            return;
        }
        let payload = serde_json::json!({
            "id": name,
            "name": name,
            "baseURL": url,
            "apiKey": if key.is_empty() { serde_json::Value::Null } else { serde_json::json!(key) },
            "compatibility": "openai",
        });
        let client = self.client.clone();
        let id_ext = name.clone();
        let task = self
            .runtime
            .spawn(async move { client.connect_integration_external(&id_ext, payload).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(_)) => {
                        app.ext_provider_name_input
                            .update(cx, |st, cx| st.set_value("", w, cx));
                        app.ext_provider_url_input
                            .update(cx, |st, cx| st.set_value("", w, cx));
                        app.ext_provider_key_input
                            .update(cx, |st, cx| st.set_value("", w, cx));
                        app.status_banner = Some("Connected OpenAI-compatible provider.".into());
                        app.load_settings_section_data(
                            crate::state::SettingsSection::Providers,
                            w,
                            cx,
                        );
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Connect provider failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Connect provider error: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn commit_rename_credential(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(cred_id) = self.renaming_cred_id.take() else {
            return;
        };
        let label = self.cred_rename_input.read(cx).value().trim().to_owned();
        if label.is_empty() {
            cx.notify();
            return;
        }
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.update_credential(&cred_id, &label).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(_)) = task.await {
                let _ = owner.update_in(cx, |app, w, cx| {
                    app.status_banner = Some("Renamed credential.".into());
                    app.load_settings_section_data(
                        crate::state::SettingsSection::Providers,
                        w,
                        cx,
                    );
                });
            }
        })
        .detach();
    }

    pub fn discover_evaluator_models_action(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.discover_intelligence_models(serde_json::json!({})).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(val)) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    let list = val
                        .get("data")
                        .unwrap_or(&val)
                        .as_array()
                        .or_else(|| val.get("models").and_then(Value::as_array))
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|m| {
                                    m.as_str()
                                        .or_else(|| m.get("id").and_then(Value::as_str))
                                        .or_else(|| m.get("name").and_then(Value::as_str))
                                        .map(str::to_owned)
                                })
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    app.discovered_eval_models = list;
                    app.status_banner = Some(format!(
                        "Discovered {} evaluator model(s).",
                        app.discovered_eval_models.len()
                    ));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn commit_rename_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pid) = self.renaming_project_id.take() else {
            return;
        };
        let name = self.project_rename_input.read(cx).value().trim().to_owned();
        if name.is_empty() {
            cx.notify();
            return;
        }
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.update_project(&pid, serde_json::json!({ "name": name })).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(_)) = task.await {
                let _ = owner.update_in(cx, |app, w, cx| {
                    app.status_banner = Some("Updated project.".into());
                    app.load_settings_section_data(crate::state::SettingsSection::Projects, w, cx);
                });
            }
        })
        .detach();
    }

    pub fn delete_project_action(
        &mut self,
        project_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.delete_project(&project_id).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(())) => {
                        app.status_banner = Some("Removed project.".into());
                        app.load_settings_section_data(
                            crate::state::SettingsSection::Projects,
                            w,
                            cx,
                        );
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Remove project failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Remove project error: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn toggle_agent_tool_enabled(
        &mut self,
        tool_id: String,
        enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let payload = serde_json::json!({ "id": tool_id, "enabled": enabled });
        let task = self
            .runtime
            .spawn(async move { client.configure_agent_tool(payload).await });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(_)) = task.await {
                let _ = owner.update_in(cx, |app, w, cx| {
                    app.status_banner = Some(if enabled {
                        "Enabled agent tool.".into()
                    } else {
                        "Disabled agent tool.".into()
                    });
                    app.load_settings_section_data(
                        crate::state::SettingsSection::AgentTools,
                        w,
                        cx,
                    );
                });
            }
        })
        .detach();
    }

    pub fn cancel_active_pairing_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(code) = self.active_session.latest_pairing_code.take() else {
            return;
        };
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.cancel_pairing_code(&code).await });
        cx.spawn_in(window, async move |owner, cx| {
            let _ = task.await;
            let _ = owner.update_in(cx, |app, _, cx| {
                app.status_banner = Some("Pairing code cancelled.".into());
                cx.notify();
            });
        })
        .detach();
    }

    pub fn configure_custom_relay_action(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let relay = self.relay_url_input.read(cx).value().trim().to_owned();
        if relay.is_empty() {
            return;
        }
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.configure_remote_access(&relay, true).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                match res {
                    Ok(Ok(_)) => {
                        app.status_banner = Some("Updated HTTPS relay configuration.".into());
                        app.load_inspector_tab_data(InspectorTab::Pairing, w, cx);
                    }
                    Ok(Err(e)) => app.status_banner = Some(format!("Relay update failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("Relay update error: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn parse_vcs_file_statuses(val: &Value) -> std::collections::BTreeMap<String, String> {
    let mut map = std::collections::BTreeMap::new();
    let root = val.get("data").unwrap_or(val);
    if let Some(arr) = root.as_array() {
        for item in arr {
            if let Some(path) = item
                .get("path")
                .or_else(|| item.get("file"))
                .and_then(Value::as_str)
            {
                let st = item
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("M")
                    .to_owned();
                map.insert(path.replace('\\', "/"), st);
            }
        }
    } else if let Some(obj) = root.as_object() {
        for (k, v) in obj {
            if let Some(st) = v.as_str() {
                map.insert(k.replace('\\', "/"), st.to_owned());
            }
        }
    }
    map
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
