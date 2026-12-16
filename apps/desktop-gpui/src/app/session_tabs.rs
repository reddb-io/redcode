//! Window-local tab state. Never carry an attachment or a selection to another host.
use super::*;
use crate::persistence::SavedTabs;
use crate::timeline_view::canonical_entry_key;

// Reuse the client profile hash. Keep distinct base paths apart without writing
// endpoint URLs, authentication headers or passwords into the preference keys.
pub(super) fn tab_scope(url: &str) -> String {
    use redcode_app::gui_extensions::browser::profile::{ProfileServer, profile_key};
    let server = ProfileServer {
        id: "desktop-tabs".into(),
        url: url.into(),
        ..Default::default()
    };
    profile_key(&server, url.trim_end_matches('/')).unwrap_or_else(|_| "invalid-endpoint".into())
}

impl DesktopPrefs {
    pub(super) fn select_tab_scope(&mut self, url: &str) {
        let next = tab_scope(url);
        // Older preference files have only one set of tabs. Adopt it on first use.
        let Some(old) = self.tab_scope.replace(next.clone()) else {
            return;
        };
        if old == next {
            return;
        }
        let saved = SavedTabs {
            open: std::mem::take(&mut self.open_tabs),
            selected: self.selected_session_id.take(),
            pins: std::mem::take(&mut self.pinned_sessions),
            drafts: std::mem::take(&mut self.session_drafts),
        };
        if saved != SavedTabs::default() {
            self.parked_tabs.insert(old, saved);
        }
        let saved = self.parked_tabs.remove(&next).unwrap_or_default();
        self.open_tabs = saved.open;
        self.selected_session_id = saved.selected;
        self.pinned_sessions = saved.pins;
        self.session_drafts = saved.drafts;
    }
}

struct Position {
    entry: Option<String>,
    offset: ListOffset,
}

#[derive(Default)]
pub(crate) struct TabMemory {
    pub(crate) recent: RecentTabs,
    pub(super) history: super::thread_history::ThreadHistory,
    pub(super) parked_tabs: BTreeMap<String, SavedTabs>,
    pub(super) load_epoch: u64,
    pub(super) list_epoch: u64,
    unavailable: Option<String>,
    sidebar: RefCell<Option<(bool, String, Vec<u64>)>>,
    positions: BTreeMap<String, Position>,
    pending: RefCell<Option<(String, Position)>>,
    untitled: SessionComposerDraft,
    hosts: BTreeMap<String, (BTreeMap<String, SessionComposerDraft>, SessionComposerDraft)>,
}

impl TabMemory {
    pub(super) fn from_prefs(parked_tabs: BTreeMap<String, SavedTabs>) -> Self {
        Self {
            parked_tabs,
            ..Default::default()
        }
    }

    pub(super) fn switch_host(
        &mut self,
        old: &str,
        new: &str,
        drafts: &mut BTreeMap<String, SessionComposerDraft>,
    ) {
        for draft in drafts
            .values_mut()
            .chain(std::iter::once(&mut self.untitled))
        {
            draft.uploads.retain(|item| item.error.is_some());
        }
        self.positions.clear();
        self.recent = RecentTabs::default();
        self.history = Default::default();
        self.sidebar.take();
        self.pending.take();
        self.hosts.insert(
            old.to_owned(),
            (std::mem::take(drafts), std::mem::take(&mut self.untitled)),
        );
        (*drafts, self.untitled) = self.hosts.remove(new).unwrap_or_default();
    }
}

/// Visits belong to one window and host. Cycling only changes the preview.
#[derive(Default)]
pub(crate) struct RecentTabs {
    visits: Vec<String>,
    cycle: Vec<String>,
    index: usize,
}

impl RecentTabs {
    pub(super) fn visit(&mut self, id: &str, open: &[String]) {
        self.cancel();
        self.visits.retain(|key| key != id && open.contains(key));
        self.visits.insert(0, id.to_owned());
    }

    pub(crate) fn cancel(&mut self) -> bool {
        self.index = 0;
        let active = !self.cycle.is_empty();
        self.cycle.clear();
        active
    }

    fn step(&mut self, current: &str, visible: &[String], delta: isize) {
        if self.cycle.is_empty() {
            if visible.len() < 2 || !visible.iter().any(|key| key == current) {
                return;
            }
            self.cycle.push(current.to_owned());
            for key in self.visits.iter().chain(visible) {
                if visible.contains(key) && !self.cycle.contains(key) {
                    self.cycle.push(key.clone());
                }
            }
        }
        self.index = (self.index as isize + delta).rem_euclid(self.cycle.len() as isize) as usize;
    }

    pub(crate) fn preview(&self) -> Option<(&str, usize, usize)> {
        Some((
            self.cycle.get(self.index)?,
            self.index + 1,
            self.cycle.len(),
        ))
    }

    fn finish(&mut self, current: Option<&str>, open: &[String]) -> Option<String> {
        let target = self
            .cycle
            .get(self.index)
            .filter(|key| {
                self.cycle.first().map(String::as_str) == current
                    && Some(key.as_str()) != current
                    && open.contains(key)
            })
            .cloned();
        self.cancel();
        target
    }
}

impl RedcodeDesktop {
    pub(crate) fn preview_recent_tab(
        &mut self,
        delta: isize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mods = window.modifiers();
        if !mods.control || mods.alt || self.selected_session_id.is_none() {
            self.tab_memory.recent.cancel();
            self.cycle_tab(delta, window, cx);
            return;
        }
        let visible = crate::state::visible_session_tabs(&self.open_tabs, &self.sessions)
            .into_iter()
            .map(|session| session.id.clone())
            .collect::<Vec<_>>();
        if let Some(current) = self.selected_session_id.as_deref() {
            self.tab_memory.recent.step(current, &visible, delta);
            cx.notify();
        }
    }

    pub(crate) fn finish_recent_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab_memory.recent.preview().is_none() {
            return;
        }
        let target = self
            .tab_memory
            .recent
            .finish(self.selected_session_id.as_deref(), &self.open_tabs);
        if let Some(id) = target
            && window.is_window_active()
            && self.sessions.iter().any(|session| session.id == id)
        {
            self.select_session(id, window, cx);
        } else {
            cx.notify();
        }
    }
}

#[cfg(test)]
mod recent_tests {
    use super::RecentTabs;

    #[test]
    fn tab_cycle_previews_never_reorder_visits_or_reopen_a_closed_tab() {
        let mut recent = RecentTabs::default();
        let open = ["a", "b", "c", "d"].map(String::from);
        for key in ["d", "b", "c", "a"] {
            recent.visit(key, &open);
        }
        recent.step("a", &open, 1);
        assert_eq!(recent.preview(), Some(("c", 2, 4)));
        recent.step("a", &open, 1);
        assert_eq!(recent.preview(), Some(("b", 3, 4)));
        recent.cancel();
        assert_eq!(recent.finish(Some("a"), &open), None);
        recent.step("a", &open, -1);
        assert_eq!(recent.preview(), Some(("d", 4, 4)));
        assert_eq!(recent.finish(Some("a"), &open[..3]), None);
        recent.step("a", &open, 1);
        assert_eq!(recent.finish(Some("a"), &open).as_deref(), Some("c"));
    }
}

impl RedcodeDesktop {
    pub(crate) fn unavailable_thread(&self) -> Option<&str> {
        self.tab_memory.unavailable.as_deref().filter(|id| {
            self.selected_session_id.as_deref() == Some(*id)
                && !self.sessions.iter().any(|session| session.id == *id)
        })
    }

    pub(super) fn session_removed(&mut self, id: &str, cx: &mut Context<Self>) {
        self.tab_memory.history.forget(id);
        self.selection.forget(id);
        self.tab_memory.list_epoch += 1;
        self.closed_tabs.retain(|sid| sid != id);
        self.nav_history.retain(|sid| sid != id);
        self.nav_cursor = self
            .nav_history
            .iter()
            .rposition(|sid| Some(sid) == self.selected_session_id.as_ref());
        self.pinned_sessions.remove(id);
        if self.selected_session_id.as_deref() == Some(id) {
            // Let the user recover unsent text before closing the missing thread.
            self.tab_memory.load_epoch += 1;
            self.tab_memory.unavailable = Some(id.to_owned());
            self.active_session.loading = false;
            self.notify_thread(cx);
        } else {
            self.open_tabs.retain(|sid| sid != id);
        }
        self.notify_sidebar(cx);
        self.notify_titlebar(cx);
        self.persist_prefs();
    }

    pub(crate) fn track_sidebar_rows<'a>(
        &self,
        projects: bool,
        filter: &str,
        rows: impl Iterator<Item = (u8, &'a str)>,
    ) {
        let state = self.sidebar_scroll_handle.0.borrow();
        let mut memory = self.tab_memory.sidebar.borrow_mut();
        let position = state.base_handle.offset();
        let (mode, query, previous) =
            memory.get_or_insert_with(|| (projects, filter.to_owned(), Vec::new()));
        let height = state
            .last_item_size
            .map(|size| size.item.height.as_f32())
            .unwrap_or_default();
        let same_view = *mode == projects && query == filter;
        // The list never mounts off-screen rows. Keep only a compact identity per row,
        // and carry the fractional scroll offset across insertions and collapses.
        let index = if same_view && position.y < px(0.) && height > 0. {
            Some((-position.y.as_f32() / height).floor() as usize)
        } else {
            None
        };
        let anchor = index.and_then(|first| previous.get(first).copied().map(|key| (first, key)));
        previous.clear();
        previous.extend(rows.map(|row| {
            let mut hash = DefaultHasher::new();
            row.hash(&mut hash);
            hash.finish()
        }));
        if !same_view {
            *mode = projects;
            filter.clone_into(query);
            state.base_handle.set_offset(point(position.x, px(0.)));
        } else if let Some((first, key)) = anchor
            && previous.get(first) != Some(&key)
            && let Some(next) = previous.iter().position(|item| *item == key)
        {
            state.base_handle.set_offset(point(
                position.x,
                position.y + px((first as f32 - next as f32) * height),
            ));
        }
    }

    /// Restore a saved selection only while the conversation is still in front.
    /// A server's recent history is independent of this window's open tabs.
    pub(crate) fn reconcile_session_tabs(&mut self) -> Option<String> {
        self.open_tabs.retain(|id| self.sessions.iter().any(|s| &s.id == id));
        if self.page != Page::Threads || self.browser_tabs.current().is_some() {
            return None;
        }
        if let Some(id) = &self.selected_session_id
            && self.sessions.iter().any(|s| &s.id == id)
        {
            return Some(id.clone());
        }
        self.selected_session_id = None;
        self.page = Page::Home;
        None
    }

    pub(crate) fn leave_thread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.tab_memory.unavailable.take()
            && !self.sessions.iter().any(|session| session.id == id)
        {
            self.open_tabs.retain(|sid| sid != &id);
        }
        self.tab_memory.load_epoch += 1;
        let text = self.composer_input.read(cx).value().to_string();
        self.record_composer_snapshot(&text);
        let draft = SessionComposerDraft {
            text,
            mode: std::mem::take(&mut self.composer_mode),
            selection: Some(self.composer_input.read(cx).selected_range()),
            attachments: std::mem::take(&mut self.composer_attachments),
            uploads: std::mem::take(&mut self.uploading_attachments),
            metadata: std::mem::take(&mut self.attachment_meta),
            comments: std::mem::take(&mut self.composer_comments),
            undo_stack: std::mem::take(&mut self.composer_undo_stack),
            redo_stack: std::mem::take(&mut self.composer_redo_stack),
        };
        if let Some(id) = self.selected_session_id.clone() {
            self.remember_thread_position(&id);
            if draft.text.is_empty()
                && draft.attachments.is_empty()
                && draft.uploads.is_empty()
                && draft.comments.is_empty()
                && draft.undo_stack.is_empty()
                && draft.redo_stack.is_empty()
                && draft.mode == ComposerMode::Normal
            {
                self.session_drafts.remove(&id);
            } else {
                self.session_drafts.insert(id, draft);
            }
        } else if self.page == Page::NewSession
            || !draft.text.is_empty()
            || !draft.uploads.is_empty()
            || !draft.attachments.is_empty()
        {
            self.tab_memory.untitled = draft;
        }
        self.composer_last_snapshot.clear();
        self.composer_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.popup_dismissed_text = None;
        self.popup_selected_index = 0;
        self.selectable_message_id = None;
        self.expanded_work.clear();
        self.thread_search_match_index = 0;
        self.timeline_list_key.take();
        self.timeline_cache.take();
        self.timeline_list_state.reset(0);
        self.scroll_timeline_to_end(cx);
        // Clear the old transcript and decisions before the next host request starts.
        // PTYs are shared by this window and retain their live handles.
        let old = &mut self.active_session;
        let messages = std::mem::take(&mut old.messages);
        if let Some(id) = &self.selected_session_id
            && self.open_tabs.contains(id)
            && self.sessions.iter().any(|session| &session.id == id)
        {
            self.tab_memory.history.suspend(id, messages);
        }
        self.tab_memory.history.leave();
        old.forms.clear();
        old.permissions.clear();
        old.inbox.clear();
        old.todos.clear();
        old.goal = None;
        old.sending = false;
        old.loading = false;
        old.diffs.clear();
        old.selected_diff_file = None;
        old.terminals.clear();
        old.context_messages.clear();
        old.fs_file_content = None;
        self.maintain_previews(window, cx);
        self.review_diff_fingerprint.set(0);
        self.review_diff_state
            .update(cx, |state, cx| state.set_files(Vec::new(), cx));
        crate::markdown::clear_markdown_caches();
        crate::engine::clear_redact_cache();
        crate::vt100::clear_vt100_cache();
    }

    pub(crate) fn restore_composer(
        &mut self,
        id: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let draft = if let Some(id) = id {
            *self.tab_memory.pending.borrow_mut() = self
                .tab_memory
                .positions
                .remove(id)
                .map(|p| (id.to_owned(), p));
            self.session_drafts.remove(id).unwrap_or_default()
        } else {
            std::mem::take(&mut self.tab_memory.untitled)
        };
        self.composer_attachments = draft.attachments;
        self.uploading_attachments = draft.uploads;
        self.attachment_meta = draft.metadata;
        self.composer_comments = draft.comments;
        self.composer_mode = draft.mode;
        self.composer_undo_stack = draft.undo_stack;
        self.composer_redo_stack = draft.redo_stack;
        self.composer_last_snapshot = draft.text.clone();
        self.composer_input.update(cx, |field, cx| {
            let selection = draft.selection.filter(|range| {
                range.start <= range.end && draft.text.get(range.clone()).is_some()
            });
            field.set_value(draft.text, window, cx);
            if let Some(range) = selection {
                field.set_selected_range(range, cx);
            }
        });
        self.notify_composer(cx);
    }

    fn remember_thread_position(&mut self, id: &str) {
        // A fast A → B → A switch may leave B before its content was mounted.
        if let Some((owner, position)) = self.tab_memory.pending.take() {
            self.tab_memory.positions.insert(owner, position);
            return;
        }
        self.tab_memory
            .positions
            .retain(|key, _| self.open_tabs.contains(key) || self.closed_tabs.contains(key));
        if self.timeline_list_state.is_following_tail()
            || !self
                .timeline_list_key
                .borrow()
                .as_ref()
                .is_some_and(|(owner, _, filter)| owner == id && filter.is_empty())
        {
            return;
        }
        let offset = self.timeline_list_state.logical_scroll_top();
        let cache = self.timeline_cache.borrow();
        let entry = offset
            .item_ix
            .checked_sub(1)
            .and_then(|idx| cache.as_ref()?.projected.entries.get(idx))
            .map(canonical_entry_key);
        self.tab_memory
            .positions
            .insert(id.to_owned(), Position { entry, offset });
    }

    pub(crate) fn restore_thread_position(&self, id: &str, projected: &CanonicalTimeline) {
        if !self
            .tab_memory
            .pending
            .borrow()
            .as_ref()
            .is_some_and(|(owner, _)| owner == id)
        {
            return;
        }
        let Some((_, mut position)) = self.tab_memory.pending.take() else {
            return;
        };
        if let Some(key) = position.entry {
            let Some(index) = projected
                .entries
                .iter()
                .position(|row| canonical_entry_key(row) == key)
            else {
                return;
            };
            position.offset.item_ix = index + 1;
        }
        self.timeline_list_state.scroll_to(position.offset);
    }

    pub(crate) fn draft_attachments(
        &mut self,
        owner: Option<&str>,
    ) -> (
        &mut Vec<PromptAttachment>,
        &mut Vec<crate::composer_media::AttachmentUploadStatus>,
        &mut BTreeMap<String, (bool, Option<u64>)>,
    ) {
        if self.selected_session_id.as_deref() == owner {
            (
                &mut self.composer_attachments,
                &mut self.uploading_attachments,
                &mut self.attachment_meta,
            )
        } else {
            let draft = match owner {
                Some(id) => self.session_drafts.entry(id.to_owned()).or_default(),
                None => &mut self.tab_memory.untitled,
            };
            (
                &mut draft.attachments,
                &mut draft.uploads,
                &mut draft.metadata,
            )
        }
    }

    pub(crate) fn finish_attachment(
        &mut self,
        owner: Option<&str>,
        upload: &str,
        result: Result<PromptAttachment, String>,
    ) {
        let (files, uploads, meta) = self.draft_attachments(owner);
        let Some(index) = uploads.iter().position(|item| item.id == upload) else {
            return;
        };
        match result {
            Ok(file) => {
                let status = uploads.remove(index);
                if !files.iter().any(|f| f.path == file.path) {
                    meta.insert(file.path.clone(), (true, Some(status.size)));
                    files.push(file);
                }
            }
            Err(error) => uploads[index].error = Some(crate::engine::redact_sensitive_text(&error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{SessionComposerDraft, TabMemory};
    use crate::composer_media::AttachmentUploadStatus;
    use crate::timeline_projection::CanonicalTimelineEntry;
    use redcode_client::PromptAttachment;
    use reddb_design_system_gpui::gpui::{ListOffset, px};
    use std::collections::BTreeMap;

    #[test]
    fn switching_threads_preserves_selection_undo_and_the_owner_of_a_late_drop() {
        let (mut app, handle, entity) = crate::tests_headless::open_headless_desktop();
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |desktop, cx| {
                let text = "🚀 check old tests";
                let start = text.find("old").unwrap();
                desktop.record_composer_snapshot("previous");
                desktop.composer_input.update(cx, |field, cx| {
                    field.set_value(text, window, cx);
                    field.set_selected_range(start..start + 3, cx);
                });
                desktop.uploading_attachments.push(AttachmentUploadStatus {
                    id: "drop".into(),
                    filename: "a.md".into(),
                    size: 8,
                    loaded: 0,
                    error: None,
                });
                let old_epoch = desktop.tab_memory.load_epoch;
                for event in [
                    r#"{"type":"session.agent.selected","data":{"sessionID":"ses_root","agent":"plan"}}"#,
                    r#"{"type":"session.model.selected","data":{"sessionID":"ses_root","model":{"id":"alternate","providerID":"opencode"}}}"#,
                ] {
                    let effect = super::apply_sse_event(
                        event, Some("ses_root"), false, &mut desktop.sessions,
                        &mut desktop.active_session.messages, &mut desktop.active_sessions,
                        &mut desktop.attention_sessions,
                    );
                    assert!(effect.changed);
                    assert!(!effect.reload_messages);
                }
                desktop.select_session("ses_child".into(), window, cx);
                assert!(desktop.active_session.messages.is_empty());
                assert!(desktop.active_session.permissions.is_empty());
                assert!(desktop.composer_input.read(cx).value().is_empty());
                assert!(desktop.uploading_attachments.is_empty());
                desktop.finish_attachment(
                    Some("ses_root"),
                    "drop",
                    Ok(PromptAttachment {
                        path: "/remote/a.md".into(),
                        name: "a.md".into(),
                        mime: None,
                    }),
                );
                let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
                desktop.attach_paths(
                    vec![path.clone(), path],
                    Some("ses_root".into()),
                    String::new(),
                    window,
                    cx,
                );
                assert!(desktop.composer_attachments.is_empty());
                desktop
                    .composer_input
                    .update(cx, |field, cx| field.set_value("other", window, cx));
                desktop.select_session("ses_root".into(), window, cx);
                assert_ne!(desktop.tab_memory.load_epoch, old_epoch);
                let session = desktop.sessions.iter().find(|s| s.id == "ses_root").unwrap();
                assert_eq!(session.agent.as_deref(), Some("plan"));
                assert_eq!(session.model.as_ref().unwrap().model_id.as_deref(), Some("alternate"));
                let field = desktop.composer_input.read(cx);
                assert_eq!(&field.value()[field.selected_range()], "old");
                assert_eq!(desktop.composer_attachments[0].name, "a.md");
                assert_eq!(desktop.composer_attachments.len(), 2);
                assert_eq!(desktop.composer_attachments[1].name, "Cargo.toml");
                assert_eq!(desktop.attachment_meta["/remote/a.md"], (true, Some(8)));
                assert!(desktop.composer_undo(window, cx));
                assert_eq!(desktop.composer_input.read(cx).value().as_ref(), "previous");
                assert!(desktop.composer_redo(window, cx));
                assert_eq!(desktop.composer_input.read(cx).value().as_ref(), text);
                // The native send uses the durable session selection. No stale model
                // override should be sent along with the text or the attachments.
                use std::io::{BufRead, BufReader, Read, Write};
                use std::net::TcpListener;
                use std::time::Duration;
                let listener = TcpListener::bind("127.0.0.1:0").unwrap();
                let url = format!("http://{}", listener.local_addr().unwrap());
                let client = desktop.client.clone();
                desktop.client = redcode_client::RedcodeClient::new(redcode_client::Endpoint::new(url, None));
                desktop.send_prompt(window, cx);
                desktop.send_prompt(window, cx);
                desktop.client = client;
                let (tx, rx) = std::sync::mpsc::sync_channel(1);
                std::thread::spawn(move || {
                    let _ = tx.send(listener.accept().unwrap().0);
                });
                let mut socket = rx.recv_timeout(Duration::from_secs(5)).unwrap();
                socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut reader = BufReader::new(&socket);
                let mut lines = reader.by_ref().lines();
                assert!(lines.next().unwrap().unwrap().starts_with("POST /api/session/ses_root/prompt "));
                let headers = lines.map(Result::unwrap).take_while(|s| !s.is_empty());
                let size = headers.filter_map(|s| s.to_lowercase().strip_prefix("content-length: ")?.parse::<usize>().ok()).last().unwrap();
                let mut body = vec![0; size];
                reader.read_exact(&mut body).unwrap();
                socket.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n").unwrap();
                let payload: serde_json::Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(payload["text"], text);
                assert_eq!(payload["files"][0]["filename"], "a.md");
                assert_eq!(payload["files"][1]["filename"], "Cargo.toml");
                assert!(payload.get("metadata").is_none());
                desktop.open_new_session_draft(window, cx);
                assert!(desktop.composer_input.read(cx).value().is_empty());
                desktop
                    .composer_input
                    .update(cx, |input, cx| input.set_value("new", window, cx));
                desktop.select_session("ses_child".into(), window, cx);
                assert_eq!(desktop.composer_input.read(cx).value().as_ref(), "other");
                desktop.open_new_session_draft(window, cx);
                assert_eq!(desktop.composer_input.read(cx).value().as_ref(), "new");
            })
        })
        .unwrap();
    }

    #[test]
    fn pins_do_not_repeat_in_projects_and_changing_groups_keeps_the_same_row_in_view() {
        use reddb_design_system_gpui::gpui::point;
        let (mut app, handle, entity) = crate::tests_headless::open_headless_desktop();
        app.update_window(handle, |_, _, cx| {
            entity.update(cx, |desktop, _| {
                assert!(
                    desktop
                        .cached_sidebar_groups("")
                        .iter()
                        .flat_map(|g| g.sessions.iter())
                        .any(|s| s.id == "ses_root")
                );
                desktop.pinned_sessions.insert("ses_root".into());
                assert!(
                    !desktop
                        .cached_sidebar_groups("")
                        .iter()
                        .flat_map(|g| g.sessions.iter())
                        .any(|s| s.id == "ses_root")
                );
                desktop.track_sidebar_rows(
                    true,
                    "",
                    [(1, "header"), (4, "a"), (4, "b"), (4, "c")].into_iter(),
                );
                let handle = desktop.sidebar_scroll_handle.0.clone();
                handle
                    .borrow_mut()
                    .last_item_size
                    .get_or_insert_default()
                    .item
                    .height = px(30.);
                handle
                    .borrow()
                    .base_handle
                    .set_offset(point(px(0.), px(-65.)));
                desktop.track_sidebar_rows(
                    true,
                    "",
                    [(1, "header"), (4, "b"), (4, "c")].into_iter(),
                );
                assert_eq!(handle.borrow().base_handle.offset().y, px(-35.));
                desktop.track_sidebar_rows(true, "filter", [(4, "c")].into_iter());
                assert_eq!(handle.borrow().base_handle.offset().y, px(0.));
            })
        })
        .unwrap();
    }

    #[test]
    fn remote_removal_keeps_unsent_text_available_until_the_user_closes_the_tab() {
        let (mut app, handle, entity) = crate::tests_headless::open_headless_desktop();
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |desktop, cx| {
                desktop.open_tabs = vec!["ses_root".into(), "ses_child".into()];
                desktop.pinned_sessions.insert("ses_root".into());
                desktop
                    .composer_input
                    .update(cx, |field, cx| field.set_value("unsent", window, cx));
                let before = desktop.tab_memory.list_epoch;
                let event = super::apply_sse_event(
                    r#"{"type":"session.deleted","data":{"sessionID":"ses_root"}}"#,
                    Some("ses_root"),
                    false,
                    &mut desktop.sessions,
                    &mut desktop.active_session.messages,
                    &mut desktop.active_sessions,
                    &mut desktop.attention_sessions,
                );
                desktop.session_removed(event.unavailable_session.as_deref().unwrap(), cx);
                assert_ne!(desktop.tab_memory.list_epoch, before);
                assert_eq!(desktop.unavailable_thread(), Some("ses_root"));
                assert!(!desktop.pinned_sessions.contains("ses_root"));
                desktop.send_prompt(window, cx);
                assert_eq!(desktop.composer_input.read(cx).value().as_ref(), "unsent");
                desktop.close_tab("ses_root", window, cx);
                assert_eq!(desktop.selected_session_id.as_deref(), Some("ses_child"));
                assert!(desktop.closed_tabs.is_empty());
                assert!(desktop.composer_input.read(cx).value().is_empty());
            })
        })
        .unwrap();
    }

    #[test]
    fn serialized_tabs_and_pins_follow_their_host_even_after_restart() {
        let mut prefs = super::DesktopPrefs::default();
        prefs.session_drafts.insert("s".into(), "one".into());
        prefs.pinned_sessions.push("s".into());
        prefs.selected_session_id = Some("s".into());
        prefs.select_tab_scope("https://example.test/one");
        prefs.select_tab_scope("https://example.test/two");
        assert!(prefs.pinned_sessions.is_empty() && prefs.session_drafts.is_empty());
        assert!(prefs.selected_session_id.is_none());
        prefs.session_drafts.insert("s".into(), "two".into());
        let json = serde_json::to_string(&prefs).unwrap();
        assert!(!json.contains("example.test"));
        let mut loaded: super::DesktopPrefs = serde_json::from_str(&json).unwrap();
        loaded.select_tab_scope("https://example.test/one/");
        assert_eq!(loaded.session_drafts["s"], "one");
        assert_eq!(loaded.pinned_sessions, ["s"]);
        assert_eq!(loaded.selected_session_id.as_deref(), Some("s"));
        loaded.select_tab_scope("https://example.test/two");
        assert_eq!(loaded.session_drafts["s"], "two");
    }

    #[test]
    fn same_id_on_another_server_cannot_read_a_draft_or_its_undo_history() {
        let mut tabs = TabMemory::default();
        let mut drafts = BTreeMap::from([(
            "s".into(),
            SessionComposerDraft {
                text: "first".into(),
                undo_stack: vec!["old".into()],
                ..Default::default()
            },
        )]);
        tabs.switch_host("first", "second", &mut drafts);
        assert!(drafts.is_empty());
        drafts.insert(
            "s".into(),
            SessionComposerDraft {
                text: "second".into(),
                ..Default::default()
            },
        );
        tabs.switch_host("second", "first", &mut drafts);
        assert_eq!(drafts["s"].text, "first");
        assert_eq!(drafts["s"].undo_stack, ["old"]);
    }

    #[test]
    fn the_visible_message_survives_a_cold_switch_and_a_prepended_row() {
        let (mut app, handle, entity) = crate::tests_headless::open_headless_desktop();
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |desktop, cx| {
                let initial = desktop.cached_canonical_timeline("ses_root", false, &[], 0);
                assert!(!initial.entries.is_empty());
                let count = initial.entries.len() + 1;
                desktop.timeline_list_state.reset(count);
                *desktop.timeline_list_key.borrow_mut() =
                    Some(("ses_root".into(), count, String::new()));
                desktop.timeline_list_state.scroll_to(ListOffset {
                    item_ix: 1,
                    offset_in_item: px(9.),
                });
                desktop.select_session("ses_child".into(), window, cx);
                desktop.select_session("ses_root".into(), window, cx);
                let mut updated = (*initial).clone();
                updated.entries.insert(
                    0,
                    CanonicalTimelineEntry::TurnDivider {
                        id: "earlier".into(),
                    },
                );
                desktop.timeline_list_state.reset(count + 1);
                desktop.restore_thread_position("ses_root", &updated);
                let position = desktop.timeline_list_state.logical_scroll_top();
                assert_eq!(position.item_ix, 2);
                assert_eq!(position.offset_in_item, px(9.));
                assert!(!desktop.timeline_list_state.is_following_tail());
            })
        })
        .unwrap();
    }
}
