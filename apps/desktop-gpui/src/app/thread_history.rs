//! Inactive tabs own a short preview, never a projection or a history page.
use super::*;

const TAIL: usize = 10;
const PAGE: usize = 20;

#[derive(Default)]
pub(super) struct ThreadHistory {
    tails: BTreeMap<String, Vec<SessionMessage>>,
    older: Option<String>,
    loading: bool,
    revision: u64,
    resumed: bool,
    prepended: Cell<bool>,
}

impl ThreadHistory {
    pub(super) fn suspend(&mut self, id: &str, mut rows: Vec<SessionMessage>) {
        if rows.is_empty() {
            return;
        }
        let tail = rows.split_off(rows.len().saturating_sub(TAIL));
        self.tails.insert(id.to_owned(), tail);
    }

    pub(super) fn resume(&mut self, id: &str) -> Vec<SessionMessage> {
        let rows = self.tails.remove(id);
        self.resumed = rows.is_some();
        rows.unwrap_or_default()
    }

    pub(super) fn forget(&mut self, id: &str) {
        self.tails.remove(id);
    }

    pub(super) fn retain(&mut self, open: &[String]) {
        self.tails.retain(|id, _| open.contains(id));
    }

    pub(super) fn leave(&mut self) {
        self.refresh_complete(None);
        self.resumed = false;
        self.prepended.set(false);
    }

    pub(super) fn refresh_limit(&self, detail: &str, loaded: usize) -> usize {
        let initial = if self.resumed {
            TAIL
        } else if detail == "compact" {
            40
        } else {
            PAGE
        };
        initial.max(loaded).min(200)
    }

    pub(super) fn refresh_complete(&mut self, cursor: Option<String>) {
        self.revision += 1;
        self.loading = false;
        self.older = cursor;
    }
}

impl RedcodeDesktop {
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
