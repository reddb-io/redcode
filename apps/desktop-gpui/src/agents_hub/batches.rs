//! Worker actions are bound to a reviewed batch, task and session.
use super::*;
use redcode_client::{WorkerBatch, WorkerSnapshot, agents_operations::id_ok};
use serde_json::json;
use std::collections::BTreeSet;
#[derive(Default)]
pub(crate) struct State {
    selected: BTreeSet<String>,
    review: Option<Request>,
    busy: bool,
    notice: String,
    preview: Option<(String, String)>,
}

#[derive(Clone)]
enum Request {
    Submit(Vec<String>, String),
    Task {
        batch: String,
        id: String,
        session: Option<String>,
        op: Op,
        text: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Cancel,
    Interrupt,
    Steer,
    Queue,
    Recover,
    Patch,
}
impl Op {
    fn label(self) -> &'static str {
        match self {
            Self::Cancel => "Cancel queued",
            Self::Interrupt => "Interrupt",
            Self::Steer => "Steer",
            Self::Queue => "Queue",
            Self::Recover => "Recover",
            Self::Patch => "Review patch",
        }
    }
    fn needs_text(self) -> bool {
        matches!(self, Self::Queue | Self::Steer)
    }
    fn available(task: &Value, observing: bool) -> &'static [Self] {
        let assigned = task["sessionID"].as_str().is_some_and(|id| !id.is_empty());
        match task["state"].as_str() {
            Some("queued") if !assigned => &[Self::Cancel],
            Some("running" | "waiting") if assigned => &[Self::Steer, Self::Queue, Self::Interrupt],
            Some("dispatching" | "unknown") if !observing => &[Self::Recover],
            Some("succeeded" | "failed" | "interrupted") if assigned => &[Self::Patch],
            _ => &[],
        }
    }
    fn payload(self, task: &str, text: &str) -> (&'static str, Value) {
        match self {
            Self::Cancel => ("control", json!({"task":task,"kind":"cancel"})),
            Self::Interrupt => ("control", json!({"task":task,"kind":"interrupt"})),
            Self::Queue | Self::Steer => {
                let nonce = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos();
                (
                    "control",
                    json!({"task":task,"kind":"prompt","id":format!("msg_{nonce}"),"text":text,
                    "delivery":if self==Self::Queue{"queue"}else{"steer"}}),
                )
            }
            Self::Recover => ("recover", json!({"task":task})),
            Self::Patch => ("collect", json!({"task":task})),
        }
    }
}

impl Request {
    fn description(&self) -> String {
        match self {
            Self::Submit(ids, text) => format!("Submit to {} · {text}", ids.join(", ")),
            Self::Task {
                batch,
                id,
                op,
                text,
                ..
            } => format!("{} · {batch} / {id}   {text}", op.label()),
        }
    }
    fn valid(&self, snapshot: &WorkerSnapshot) -> bool {
        if !snapshot.available {
            return false;
        }
        match self {
            Self::Submit(ids, text) => {
                !text.is_empty()
                    && !ids.is_empty()
                    && ids
                        .iter()
                        .all(|target| snapshot.workers.iter().any(|w| w.worker.id() == target))
            }
            Self::Task {
                batch,
                id,
                op,
                session,
                text,
            } => snapshot.batches.iter().any(|b| {
                b.id == *batch
                    && b.report["tasks"].as_array().into_iter().flatten().any(|t| {
                        t["id"] == *id
                            && t["sessionID"].as_str() == session.as_deref()
                            && Op::available(t, b.observing).contains(op)
                            && (!op.needs_text() || !text.is_empty())
                    })
            }),
        }
    }
    async fn send(
        self,
        client: redcode_client::RedcodeClient,
    ) -> Result<Option<(String, String)>, &'static str> {
        let snapshot = client
            .list_workers()
            .await
            .map_err(|_| "Could not refresh the workers.")?;
        if !self.valid(&snapshot) {
            return Err("Task or worker state changed. Review the current list.");
        }
        let error = "Action not confirmed. Refresh before retrying.";
        match self {
            Self::Submit(ids, text) => {
                let tasks = ids
                    .iter()
                    .enumerate()
                    .map(|(i, id)| json!({"id":format!("task_{}",i+1),"worker":id,"prompt":text}))
                    .collect::<Vec<_>>();
                client
                    .submit_worker_batch(json!({"tasks":tasks}))
                    .await
                    .map_err(|_| error)?;
            }
            Self::Task {
                batch,
                id,
                op,
                text,
                ..
            } => {
                let (path, body) = op.payload(&id, &text);
                let result = client
                    .worker_batch_action(&batch, path, body)
                    .await
                    .map_err(|_| error)?;
                if op == Op::Patch {
                    let result = result.get("data").unwrap_or(&result);
                    if result["task"]["id"] != id {
                        return Err("The patch does not match this task.");
                    }
                    let patch = result["patch"].as_str().ok_or("No patch returned.")?;
                    let mut preview = patch
                        .lines()
                        .take(400)
                        .map(|line| sanitize_text(line))
                        .collect::<Vec<_>>()
                        .join("\n");
                    if patch.lines().nth(400).is_some() {
                        preview.push_str("\nPreview limited to 400 lines.");
                    }
                    if preview.is_empty() {
                        preview = "No changes.".into();
                    }
                    return Ok(Some((format!("{batch} / {id}"), preview)));
                }
            }
        }
        Ok(None)
    }
}

impl RedcodeDesktop {
    fn preview_batch(&mut self, request: Request, cx: &mut Context<Self>) {
        if self.batch_ui.busy {
            return;
        }
        if !self
            .workers
            .as_ref()
            .is_some_and(|snap| request.valid(snap))
        {
            self.batch_ui.notice =
                "Select workers and enter an instruction, or refresh the task.".into();
        } else {
            self.batch_ui.review = Some(request);
            self.batch_ui.notice.clear();
            self.batch_ui.preview = None;
        }
        cx.notify();
    }
    fn submit_batch(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.batch_ui.busy {
            return;
        }
        let Some(request) = self.batch_ui.review.take() else {
            return;
        };
        let generation = self.generation;
        let client = self.client.clone();
        self.batch_ui.busy = true;
        let task = self.runtime.spawn(request.send(client));
        cx.notify();
        cx.spawn_in(w, async move |owner, cx| {
            let result = task.await.unwrap_or(Err("Worker action interrupted."));
            let _ = owner.update_in(cx, |app, w, cx| {
                if generation != app.generation {
                    return;
                }
                app.batch_ui.busy = false;
                match result {
                    Ok(preview) => {
                        app.batch_ui.preview = preview;
                        app.batch_ui.notice = "Request accepted.".into();
                        app.load_agents_view_data(AgentsView::Servers, w, cx);
                    }
                    Err(reason) => app.batch_ui.notice = reason.into(),
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn batch_composer(
        &self,
        a: &Appearance,
        snap: &WorkerSnapshot,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut form = div().flex().flex_col().gap(a.spatial().gap_sm());
        if self.batch_ui.busy {
            return Text::new(a, "Checking worker state…").into_any_element();
        }
        if let Some(request) = &self.batch_ui.review {
            return Card::new(a)
                .child(
                    form.child(Text::new(a, request.description())).child(
                        div()
                            .flex()
                            .gap(a.spatial().gap_sm())
                            .child(
                                Button::new(a, "confirm-batch", "Confirm")
                                    .variant(ButtonVariant::Primary)
                                    .on_click(cx.listener(|app, _, w, cx| app.submit_batch(w, cx))),
                            )
                            .child(Button::new(a, "dismiss-batch", "Cancel").on_click(
                                cx.listener(|app, _, _, cx| {
                                    app.batch_ui.review = None;
                                    cx.notify();
                                }),
                            )),
                    ),
                )
                .into_any_element();
        }
        if !self.batch_ui.notice.is_empty() {
            form = form.child(Text::new(a, self.batch_ui.notice.clone()));
        }
        if let Some((title, patch)) = &self.batch_ui.preview {
            form = form
                .child(Heading::new(a, title.clone()).level(4))
                .child(CodeBlock::new(a, "worker-patch", patch.clone()).language("diff"))
                .child(
                    Button::new(a, "close-patch", "Close preview")
                        .size(ControlSize::Sm)
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.batch_ui.preview = None;
                            cx.notify();
                        })),
                );
        }
        if !snap.available || (snap.workers.is_empty() && snap.batches.is_empty()) {
            return form.into_any_element();
        }
        let mut workers = div().flex().flex_wrap().gap(a.spatial().gap_sm());
        for (i, w) in snap.workers.iter().enumerate() {
            let id = w.worker.id().to_owned();
            if !id_ok(&id) {
                continue;
            }
            workers = workers.child(
                Button::new(
                    a,
                    SharedString::from(format!("worker-choice-{i}")),
                    id.clone(),
                )
                .variant(if self.batch_ui.selected.contains(&id) {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Secondary
                })
                .size(ControlSize::Sm)
                .on_click(cx.listener(move |app, _, _, cx| {
                    if !app.batch_ui.selected.remove(&id) {
                        app.batch_ui.selected.insert(id.clone());
                    }
                    cx.notify();
                })),
            );
        }
        let recipients = self
            .batch_ui
            .selected
            .iter()
            .filter(|id| snap.workers.iter().any(|w| w.worker.id() == id.as_str()))
            .cloned()
            .collect::<Vec<_>>();
        Card::new(a)
            .child(
                form.child(Heading::new(a, "Batch instructions").level(4))
                    .child(workers)
                    .child(a.field(
                        "batch-text",
                        &self.batch_text,
                        "Instruction for a batch, queue or steer",
                    ))
                    .child(
                        Button::new(
                            a,
                            "new-worker-batch",
                            format!("Submit batch · {}", recipients.len()),
                        )
                        .size(ControlSize::Sm)
                        .disabled(recipients.is_empty())
                        .on_click(cx.listener(move |app, _, _, cx| {
                            let text = app.batch_text.read(cx).value().trim().to_owned();
                            app.preview_batch(Request::Submit(recipients.clone(), text), cx);
                        })),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn batch_tasks(
        &self,
        a: &Appearance,
        index: usize,
        b: &WorkerBatch,
        available: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut rows = div().flex().flex_col().gap(a.spatial().gap_sm());
        for (i, t) in b.report["tasks"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let Some(id) = t["id"].as_str().filter(|id| id_ok(id)) else {
                continue;
            };
            let state = sanitize_text(t["state"].as_str().unwrap_or("unknown"));
            let worker = sanitize_text(t["worker"].as_str().unwrap_or("Unassigned"));
            let mut row = div()
                .flex()
                .items_center()
                .gap(a.spatial().gap_sm())
                .flex_wrap()
                .child(Text::new(a, format!("{id} · {worker} · {state}")));
            if available && id_ok(&b.id) && !self.batch_ui.busy && self.batch_ui.review.is_none() {
                for &op in Op::available(t, b.observing) {
                    let batch = b.id.clone();
                    let id = id.to_owned();
                    let session = t["sessionID"].as_str().map(str::to_owned);
                    row = row.child(
                        Button::new(
                            a,
                            SharedString::from(format!("batch-{index}-{i}-{op:?}")),
                            op.label(),
                        )
                        .size(ControlSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(move |app, _, _, cx| {
                            let text = if op.needs_text() {
                                app.batch_text.read(cx).value().trim().to_owned()
                            } else {
                                String::new()
                            };
                            app.preview_batch(
                                Request::Task {
                                    batch: batch.clone(),
                                    id: id.clone(),
                                    op,
                                    session: session.clone(),
                                    text,
                                },
                                cx,
                            );
                        })),
                    );
                }
                if matches!(state.as_str(), "waiting" | "running") {
                    row = row.child(
                        Button::new(
                            a,
                            SharedString::from(format!("batch-inbox-{index}-{i}")),
                            "Inbox",
                        )
                        .size(ControlSize::Sm)
                        .on_click(cx.listener(|app, _, w, cx| {
                            app.select_agents_view(AgentsView::Inbox, w, cx)
                        })),
                    );
                }
            }
            rows = rows.child(row);
        }
        rows.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Op, Request, WorkerSnapshot};
    use reddb_design_system_gpui::gpui::test::TestWindowExt as _;
    use serde_json::json;
    #[test]
    fn reviewed_batch_rejects_reassigned_tasks_and_keeps_actions_scoped() {
        let mut snap: WorkerSnapshot =
            serde_json::from_value(json!({"available":true,"workers":[],"batches":[{
                "id":"batch_1","observing":true,"createdAt":"2026-12-16","report":{"tasks":[
                    {"id":"job","state":"running","worker":"dev","sessionID":"ses_x"},
                    {"id":"other","state":"queued"}
                ]}
            }]}))
            .unwrap();
        let request = Request::Task {
            batch: "batch_1".into(),
            id: "job".into(),
            session: Some("ses_x".into()),
            op: Op::Queue,
            text: "Check".into(),
        };
        assert!(request.valid(&snap));
        let (_, payload) = Op::Queue.payload("job", "Check");
        assert_eq!(payload["delivery"], "queue");
        assert_eq!(payload["task"], "job");
        assert_eq!(
            Op::Cancel.payload("other", "").1,
            json!({"kind":"cancel","task":"other"})
        );
        snap.batches[0].report["tasks"][0]["sessionID"] = json!("ses_reassigned");
        assert!(!request.valid(&snap));
        let (mut app, handle, entity) = crate::tests_headless::open_headless_desktop();
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |d, cx| {
                d.page = crate::state::Page::Harnesses;
                d.agents_view = crate::state::AgentsView::Servers;
                d.workers = Some(snap);
                cx.notify();
            });
            window.render_frame(cx);
        })
        .unwrap();
    }
}
