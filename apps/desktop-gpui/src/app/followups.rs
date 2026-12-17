//! Keep the edit, its displaced draft and the admission tied to one conversation.
use super::rich_context::file_uri;
use super::*;
use redcode_client::InboxItem;
use serde_json::json;

impl SessionComposerDraft {
    pub(super) fn persistent_text(&self) -> String {
        self.queue_edit
            .as_ref()
            .map_or(&self.text, |(_, d)| &d.text)
            .clone()
    }
}

enum Mutation {
    Move(usize, usize),
    Replace {
        id: String,
        payload: Value,
        steer: bool,
    },
    Withdraw {
        id: String,
        restore: bool,
    },
    Steer(String),
}

fn message_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
        * 4096;
    let last = LAST
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |v| {
            Some(now.max(v + 1))
        })
        .unwrap();
    let stamp = now.max(last + 1);
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(stamp);
    format!(
        "msg_{:012x}{:014x}",
        stamp & 0xffffffffffff,
        h.finish() & 0xffffffffffffff
    )
}

fn readmission(item: &InboxItem, change: &Mutation) -> Result<Value, String> {
    let source = &item.payload;
    let mut body =
        json!({"id":message_id(),"delivery":"queue","resume":false,"text":source["text"]});
    if !source["metadata"].is_null() {
        body["metadata"] = source["metadata"].clone()
    }
    if let Mutation::Replace { id, payload, steer } = change
        && id == &item.id
    {
        let mut edited = payload.clone();
        edited["id"] = body["id"].clone();
        edited["delivery"] = json!(if *steer { "steer" } else { "queue" });
        if !*steer {
            edited["resume"] = json!(false)
        }
        return Ok(edited);
    }
    for key in ["files", "agents", "skills"] {
        let mut items = vec![];
        for src in source[key].as_array().into_iter().flatten() {
            let input = if key == "files" {
                let mut input =
                    json!({"uri":file_uri(src).ok_or("Cannot preserve a queued file.")?});
            for field in ["name", "description", "mime", "mention"] {
                    if !src[field].is_null() {
                        input[field] = src[field].clone()
                    }
                }
                input
            } else {
                src.clone()
            };
            items.push(input)
        }
        if !items.is_empty() {
            body[key] = json!(items)
        }
    }
    Ok(body)
}

// The server only supports append, change delivery and withdraw. Stage the new
// suffix first, including the ID of a request whose response may be lost.
async fn mutate(
    client: &RedcodeClient,
    sid: &str,
    original: &[InboxItem],
    op: &Mutation,
) -> Result<Option<InboxItem>, String> {
    let live = client
        .list_inbox(sid)
        .await
        .map_err(|_| "Cannot verify the current queue.")?;
    if live != original {
        return Err("The queue changed. Check the latest entries before retrying.".into());
    }
    let find = |id: &str| {
        live.iter()
            .find(|v| v.id == id)
            .ok_or("This prompt was already delivered.")
    };
    match op {
        Mutation::Withdraw { id, restore } => {
            let row = find(id)?;
            if *restore
                && (row.kind.as_deref() != Some("user")
                    || row.payload["files"]
                        .as_array()
                        .is_some_and(|fs| fs.iter().any(|f| file_uri(f).is_none())))
            {
                return Err("Edit this item in place to preserve its context.".into());
            }
            client
                .cancel_inbox_item(sid, id)
                .await
                .map_err(|_| "Withdrawal was not confirmed. Check the queue.")?;
            return Ok(restore.then(|| row.clone()));
        }
        Mutation::Steer(id) => {
            find(id)?;
            client
                .update_inbox_delivery(sid, id, PromptDelivery::Steer)
                .await
                .map_err(|_| "Could not steer this prompt.")?;
            return Ok(None);
        }
        _ => {}
    }
    if !client.can_rewrite_inbox(sid).await.unwrap_or(false) {
        return Err(
            "Check the session and resolve any staged revert before editing the queue.".into(),
        );
    }
    let queue = live
        .iter()
        .filter(|i| i.delivery.as_deref() == Some("queue"))
        .collect::<Vec<_>>();
    if queue.iter().any(|i| i.kind.as_deref() != Some("user")) {
        return Err("Wait for queued control actions to finish.".into());
    }
    let index = |id: &str| {
        queue
            .iter()
            .position(|row| row.id == id)
            .ok_or("The selected prompt is no longer queued.")
    };
    let mut order = queue.clone();
    let mut steer = false;
    let start = match op {
        Mutation::Move(from, to) => {
            let a = index(&live[*from].id)?;
            let b = index(&live[*to].id)?;
            let row = order.remove(a);
            order.insert(b, row);
            a.min(b)
        }
        Mutation::Replace { id, steer: now, .. } => {
            steer = *now;
            index(id)?
        }
        _ => unreachable!(),
    };
    let end = if steer { start + 1 } else { order.len() };
    let bodies = order[start..end]
        .iter()
        .map(|i| readmission(i, op))
        .collect::<Result<Vec<_>, _>>()?;
    for (n, body) in bodies.iter().enumerate() {
        if client.admit_inbox(sid, body).await.is_err() {
            if steer {
                return Err("Delivery uncertain. Check the session before retrying.".into());
            }
            let mut rolled_back = true;
            for prior in &bodies[..=n] {
                rolled_back &= client
                    .cancel_inbox_item(sid, prior["id"].as_str().unwrap())
                    .await
                    .is_ok();
            }
            return Err(if rolled_back {
                "Could not replace the queued prompts. Original entries retained."
            } else {
                "Cleanup was not confirmed. Check for duplicate prompts."
            }
            .into());
        }
    }
    for item in &queue[start..end] {
        if client.cancel_inbox_item(sid, &item.id).await.is_err() {
            return Err("Replacement accepted but withdrawal was not confirmed. Check the queue before retrying.".into());
        }
    }
    Ok(None)
}

impl RedcodeDesktop {
    pub(crate) fn park_input(&mut self, cx: &mut Context<Self>) -> SessionComposerDraft {
        let text = self.composer_input.read(cx).value().to_string();
        self.record_composer_snapshot(&text);
        let reasoning = std::mem::replace(&mut self.reasoning_mode, ReasoningMode::Default);
        SessionComposerDraft {
            text,
            context: std::mem::take(&mut self.composer_context),
            queue_edit: self.queue_edit.take(),
            reasoning: (reasoning != ReasoningMode::Default).then_some(reasoning),
            mode: std::mem::take(&mut self.composer_mode),
            selection: Some(self.composer_input.read(cx).selected_range()),
            attachments: std::mem::take(&mut self.composer_attachments),
            uploads: std::mem::take(&mut self.uploading_attachments),
            metadata: std::mem::take(&mut self.attachment_meta),
            comments: std::mem::take(&mut self.composer_comments),
            undo_stack: std::mem::take(&mut self.composer_undo_stack),
            redo_stack: std::mem::take(&mut self.composer_redo_stack),
        }
    }
    pub(crate) fn apply_input(
        &mut self,
        draft: SessionComposerDraft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.composer_context = draft.context;
        self.queue_edit = draft.queue_edit;
        self.reasoning_mode = draft.reasoning.unwrap_or(ReasoningMode::Default);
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

    pub fn edit_queue_item_in_composer(
        &mut self,
        id: String,
        _text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.queue_edit.is_some()
            || !self.uploading_attachments.is_empty()
            || self.busy_queue()
            || !self.active_session.inbox.iter().any(|r| {
                r.id == id
                    && r.kind.as_deref() == Some("user")
                    && r.delivery.as_deref() == Some("queue")
            })
        {
            return;
        }
        let row = self
            .active_session
            .inbox
            .iter()
            .find(|r| r.id == id)
            .unwrap();
        if row.payload["files"]
            .as_array()
            .is_some_and(|files| files.iter().any(|f| file_uri(f).is_none()))
        {
            self.status_banner =
                Some("This prompt contains unsupported attachments. It remains queued.".into());
            cx.notify();
            return;
        }
        let mut editing = SessionComposerDraft::default();
        editing.append_payload(&row.payload);
        let draft = self.park_input(cx);
        editing.reasoning = draft.reasoning;
        editing.queue_edit = Some((id, Box::new(draft)));
        self.apply_input(editing, window, cx);
        self.composer_input
            .update(cx, |field, cx| field.focus(window, cx));
        cx.notify();
    }
    fn busy_queue(&self) -> bool {
        self.selected_session_id
            .as_ref()
            .is_some_and(|id| self.queue_pending.contains(id))
    }
    pub(crate) fn cancel_queue_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy_queue() {
            return;
        }
        if let Some((_, mut draft)) = self.queue_edit.take() {
            draft.reasoning = Some(self.reasoning_mode);
            self.apply_input(*draft, window, cx);
            self.status_banner = None;
            cx.notify()
        }
    }
    pub(super) fn submit_queue_edit(
        &mut self,
        id: String,
        text: String,
        steer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let payload = self.composer_context.build(
            &text,
            &self.composer_attachments,
            &self.composer_comments,
            &self.active_directory(cx),
        );
        self.change_queue(Mutation::Replace { id, payload, steer }, window, cx);
    }
    pub fn move_queue_item(
        &mut self,
        from: usize,
        to: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if from >= self.active_session.inbox.len()
            || to >= self.active_session.inbox.len()
            || from == to
        {
            return;
        }
        self.change_queue(Mutation::Move(from, to), window, cx)
    }
    pub fn cancel_inbox_item(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.change_queue(Mutation::Withdraw { id, restore: false }, window, cx)
    }
    pub fn undo_queue_item_to_draft(
        &mut self,
        id: String,
        _text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.composer_mode == ComposerMode::Shell {
            return;
        }
        self.change_queue(Mutation::Withdraw { id, restore: true }, window, cx)
    }
    pub(crate) fn first_queued_prompt(&self) -> Option<String> {
        self.active_session
            .inbox
            .iter()
            .find(|row| row.delivery.as_deref() == Some("queue"))
            .filter(|row| row.kind.as_deref() == Some("user"))
            .map(|row| row.id.clone())
    }
    pub fn promote_inbox_to_steer(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change_queue(Mutation::Steer(id), window, cx)
    }

    fn change_queue(&mut self, op: Mutation, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sid) = self.selected_session_id.clone() else {
            return;
        };
        if self.queue_edit.is_some() && !matches!(op, Mutation::Replace { .. }) {
            return;
        }
        if !self.queue_pending.insert(sid.clone()) {
            return;
        }
        let original = self.active_session.inbox.clone();
        let client = self.client.clone();
        let generation = self.generation;
        let session = sid.clone();
        let submitted = self.composer_input.read(cx).value().to_string();
        let editing = matches!(op, Mutation::Replace { .. });
        let submitted_files = self.composer_attachments.clone();
        let submitted_comments = self.composer_comments.clone();
        let task = self.runtime.spawn(async move {
            let result = mutate(&client, &session, &original, &op).await;
            (result, client.list_inbox(&session).await.ok())
        });
        self.status_banner = Some("Updating queue…".into());
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                app.queue_pending.remove(&sid);
                let active = app.selected_session_id.as_ref() == Some(&sid);
                let (result, rows) = result
                    .unwrap_or_else(|_| (Err("Check the queue before retrying.".into()), None));
                let mut warning = rows
                    .is_none()
                    .then(|| "Refresh to verify the queue.".to_string());
                if active && let Some(rows) = rows {
                    app.active_session.inbox = rows
                }
                match result {
                    Err(error) => warning = Some(error),
                    Ok(restore) => {
                        let mut draft = if active {
                            app.park_input(cx)
                        } else {
                            app.session_drafts.remove(&sid).unwrap_or_default()
                        };
                        if editing
                            && draft.text == submitted
                            && draft.attachments == submitted_files
                            && draft.comments == submitted_comments
                            && let Some((_, mut old)) = draft.queue_edit.take()
                        {
                            old.reasoning = draft.reasoning;
                            draft = *old
                        } else if editing {
                            warning = Some(
                                "Saved the previous edit. More recent typing was kept.".into(),
                            );
                        }
                        if let Some(item) = restore {
                            draft.append_payload(&item.payload);
                        }
                        if active {
                            app.apply_input(draft, window, cx)
                        } else {
                            app.session_drafts.insert(sid.clone(), draft);
                        }
                    }
                }
                app.persist_prefs();
                app.status_banner = warning;
                app.persist_prefs();
                app.notify_composer(cx);
                cx.notify();
            });
        })
        .detach();
    }
}
