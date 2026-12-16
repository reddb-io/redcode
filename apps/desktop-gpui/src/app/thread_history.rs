//! Inactive tabs own a short preview, never a projection or a history page.
use super::*;
use std::time::Instant;
use sysinfo::{MemoryRefreshKind, RefreshKind, System};

const PAGE: usize = 20;
use crate::retention::{RECENT, idle_window};

struct Preview {
    since: Instant,
    rows: Vec<SessionMessage>,
}

impl Preview {
    fn trim(&mut self, now: Instant) -> usize {
        let (limit, _) = idle_window(now.duration_since(self.since).as_secs());
        if self.rows.len() > limit {
            self.rows = self.rows.split_off(self.rows.len() - limit);
        }
        limit
    }
}

fn memory_pressure() -> bool {
    let memory = System::new_with_specifics(
        RefreshKind::new().with_memory(MemoryRefreshKind::new().with_ram()),
    );
    memory.total_memory() > 0 && memory.available_memory() <= memory.total_memory() / 10
}

#[derive(Default)]
pub(super) struct ThreadHistory {
    tails: BTreeMap<String, Preview>,
    maintenance: Option<Task<()>>,
    older: Option<String>,
    loading: bool,
    revision: u64,
    resumed: Option<usize>,
    prepended: Cell<bool>,
    // Number of prepended rows and the exact server cursor at the retained page boundary.
    recent_boundary: Option<(usize, String)>,
}

impl ThreadHistory {
    pub(super) fn suspend(&mut self, id: &str, mut rows: Vec<SessionMessage>) {
        if rows.is_empty() {
            return;
        }
        let rows = rows.split_off(rows.len().saturating_sub(RECENT));
        self.tails.insert(
            id.to_owned(),
            Preview {
                since: Instant::now(),
                rows,
            },
        );
    }

    fn rebalance(&mut self, pressure: bool) {
        if pressure {
            self.tails.clear();
            return;
        }
        let now = Instant::now();
        for preview in self.tails.values_mut() {
            preview.trim(now);
        }
    }

    pub(super) fn resume(&mut self, id: &str) -> Vec<SessionMessage> {
        let Some(mut preview) = self.tails.remove(id) else {
            self.resumed = None;
            return Vec::new();
        };
        self.resumed = Some(preview.trim(Instant::now()));
        preview.rows
    }

    pub(super) fn forget(&mut self, id: &str) {
        self.tails.remove(id);
    }

    pub(super) fn retain(&mut self, open: &[String]) {
        self.tails.retain(|id, _| open.contains(id));
    }

    pub(super) fn leave(&mut self) {
        self.refresh_complete(None);
        self.resumed = None;
        self.prepended.set(false);
    }

    pub(super) fn refresh_limit(&self, detail: &str, loaded: usize) -> usize {
        let initial = self
            .resumed
            .unwrap_or(if detail == "compact" { 40 } else { PAGE });
        initial.max(loaded).min(200)
    }

    pub(super) fn refresh_complete(&mut self, cursor: Option<String>) {
        self.recent_boundary = None;
        self.revision += 1;
        self.loading = false;
        self.older = cursor;
    }

    fn record_prepend(&mut self, loaded: usize, count: usize, cursor: String) {
        if loaded <= 4 * PAGE {
            self.recent_boundary = Some((count, cursor));
        } else if let Some((prefix, _)) = self.recent_boundary.as_mut() {
            *prefix += count;
        }
    }

    fn return_to_latest(&mut self, rows: &mut Vec<SessionMessage>) -> bool {
        if self.loading || rows.len() <= 6 * PAGE {
            return false;
        }
        let Some((prefix, cursor)) = self.recent_boundary.take() else {
            return false;
        };
        if prefix == 0 || prefix >= rows.len() {
            return false;
        }
        *rows = rows.split_off(prefix);
        self.refresh_complete(Some(cursor));
        self.prepended.set(false);
        true
    }
}

impl RedcodeDesktop {
    pub(crate) fn return_to_latest(&mut self, cx: &mut Context<Self>) {
        if self
            .tab_memory
            .history
            .return_to_latest(&mut self.active_session.messages)
        {
            self.timeline_cache.take();
            self.notify_thread(cx);
        }
        self.scroll_timeline_to_end(cx);
    }

    pub(super) fn maintain_previews(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let history = &mut self.tab_memory.history;
        if history.tails.is_empty() || history.maintenance.is_some() {
            return;
        }
        history.maintenance = Some(cx.spawn_in(window, async move |owner, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(30))
                    .await;
                let pressure = cx
                    .background_executor()
                    .spawn(async { memory_pressure() })
                    .await;
                let keep = owner.update_in(cx, |desktop, _, _| {
                    let history = &mut desktop.tab_memory.history;
                    history.rebalance(pressure);
                    if history.tails.is_empty() {
                        history.maintenance = None;
                        return false;
                    }
                    true
                });
                if !matches!(keep, Ok(true)) {
                    break;
                }
            }
        }));
    }

    pub(crate) fn older_messages_label(&self) -> Option<&'static str> {
        let history = &self.tab_memory.history;
        history.older.as_ref()?;
        Some(if history.loading {
            "Loading earlier messages…"
        } else {
            "Load earlier messages"
        })
    }

    pub(crate) fn take_history_prepend(&self) -> bool {
        self.tab_memory.history.prepended.replace(false)
    }

    pub(crate) fn load_older_messages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.selected_session_id.clone() else {
            return;
        };
        let history = &mut self.tab_memory.history;
        if history.loading || self.active_session.loading {
            return;
        }
        let Some(cursor) = history.older.clone() else {
            return;
        };
        history.loading = true;
        let revision = history.revision;
        let generation = self.generation;
        let epoch = self.tab_memory.load_epoch;
        let client = self.client.clone();
        let id = session.clone();
        let boundary = cursor.clone();
        let task = self.runtime.spawn(async move {
            let (mut rows, older) = client.message_page(&id, PAGE, Some(&cursor)).await?;
            compact_session_messages(&mut rows);
            Ok::<_, redcode_client::ClientError>((rows, older.filter(|next| *next != cursor)))
        });
        self.notify_thread(cx);
        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, _, cx| {
                let history = &mut app.tab_memory.history;
                if app.generation != generation
                    || history.revision != revision
                    || app.selected_session_id.as_deref() != Some(&session)
                {
                    return;
                }
                history.loading = false;
                if app.tab_memory.load_epoch != epoch {
                    return;
                }
                match result {
                    Ok(Ok((mut rows, next))) => {
                        history.older = next;
                        if !rows.is_empty() {
                            history.record_prepend(
                                app.active_session.messages.len(),
                                rows.len(),
                                boundary,
                            );
                            rows.append(&mut app.active_session.messages);
                            app.active_session.messages = rows;
                            history.prepended.set(true);
                            app.timeline_cache.take();
                        }
                        app.notify_thread(cx);
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("Failed to load earlier messages: {err}"));
                        cx.notify();
                    }
                    Err(err) => {
                        app.status_banner = Some(format!("History task stopped: {err}"));
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, PAGE, SessionMessage, ThreadHistory};

    fn rows() -> Vec<SessionMessage> {
        (0..30)
            .map(|i| {
                serde_json::from_value(serde_json::json!({
                    "type":"user", "id":format!("msg_{i}"), "text":"Row"
                }))
                .unwrap()
            })
            .collect()
    }

    #[test]
    fn sleeping_tabs_age_independently_and_revalidate_only_the_retained_range() {
        let mut history = ThreadHistory::default();
        for (id, seconds) in [("recent", 0), ("idle", 300), ("old", 1800)] {
            history.suspend(id, rows());
            history.tails.get_mut(id).unwrap().since -= Duration::from_secs(seconds);
        }
        history.rebalance(false);
        for (id, count) in [("recent", 15), ("idle", 10), ("old", 3)] {
            assert_eq!(history.tails[id].rows.len(), count);
            let retained = history.resume(id);
            assert!(
                matches!(&retained[0], SessionMessage::User { id, .. } if id == &format!("msg_{}", 30-count))
            );
            assert_eq!(history.refresh_limit("compact", count), count);
            assert_eq!(history.refresh_limit("compact", 25), 25);
            history.leave();
        }
    }

    #[test]
    fn jumping_back_releases_only_prepended_pages_and_restores_the_right_cursor() {
        let mut history = ThreadHistory::default();
        let mut messages = rows();
        for cursor in ["a", "b", "c", "d", "e"] {
            history.record_prepend(messages.len(), PAGE, cursor.into());
            let mut page = rows();
            page.truncate(PAGE);
            page.append(&mut messages);
            messages = page;
        }
        assert!(history.return_to_latest(&mut messages));
        assert_eq!(messages.len(), 70);
        assert_eq!(history.older.as_deref(), Some("c"));
        assert!(!history.return_to_latest(&mut messages));
    }

    #[test]
    fn pressure_keeps_the_current_tab_and_reopens_evicted_tabs_with_a_fresh_page() {
        let mut history = ThreadHistory::default();
        history.suspend("active", rows());
        let active = history.resume("active");
        history.suspend("idle", rows());
        history.rebalance(true);
        assert_eq!(history.refresh_limit("compact", active.len()), 15);
        history.leave();
        assert!(history.resume("idle").is_empty());
        assert_eq!(history.refresh_limit("full", 0), PAGE);
        assert_eq!(history.refresh_limit("compact", 0), 40);
    }
}
