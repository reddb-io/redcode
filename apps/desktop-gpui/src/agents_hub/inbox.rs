//! Native Inbox controls for local and assigned worker questions.
use super::*;
use redcode_client::agents_forms::{Draft, Kind, Projection, Question};
use reddb_design_system_gpui::gpui::component::input::{InputEvent, InputState};
use std::collections::BTreeMap;

pub(crate) struct AnswerDraft {
    generation: u64,
    question: Question,
    state: Draft,
    fields: BTreeMap<usize, Entity<InputState>>,
    _subscriptions: Vec<Subscription>,
    pub(super) busy: bool,
    sent: bool,
    error: Option<String>,
}
impl AnswerDraft {
    fn project(&self, cx: &App) -> Projection {
        self.question.project(&self.state, |i| {
            self.fields
                .get(&i)
                .map(|f| f.read(cx).value().to_string())
                .unwrap_or_default()
        })
    }
}

#[derive(Clone)]
pub(super) enum Owner {
    Local {
        session: String,
        form: String,
    },
    Worker {
        batch: String,
        task: String,
        form: String,
    },
}

#[cfg(test)]
mod tests {
    use super::{BTreeMap, Question, Value};
    use reddb_design_system_gpui::gpui::test::TestWindowExt as _;

    #[test]
    fn answers_are_delivered_once_to_their_owner_and_removed_on_refresh() {
        use super::Owner;
        use crate::state::{AgentsView, Page};
        use redcode_client::{Endpoint, RedcodeClient};
        use serde_json::json;
        use std::{
            io::{BufRead, BufReader, Read, Write},
            net::TcpListener,
            time::{Duration, Instant},
        };

        let (mut app, handle, entity) = crate::tests_headless::open_headless_desktop();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = Endpoint::new(format!("http://{}", listener.local_addr().unwrap()), None);
        let server = std::thread::spawn(move || {
            let attention = json!({"session":{"id":"ses_x"},"permissions":[],"forms":[{
                "id":"frm_x","sessionID":"ses_x","title":"Build target",
                "fields":[{"key":"run","type":"boolean","required":true},
                    {"key":"count","type":"integer","default":3,"when":[{"key":"run","op":"eq","value":true}]}]
            }]});
            let mut local = true;
            let mut worker = true;
            loop {
                let (mut conn, _) = listener.accept().unwrap();
                conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut reader = BufReader::new(&conn);
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let mut len = 0;
                for header in reader.by_ref().lines() {
                    let header = header.unwrap();
                    if header.is_empty() {
                        break;
                    }
                    if let Some(value) = header.to_ascii_lowercase().strip_prefix("content-length:")
                    {
                        len = value.trim().parse().unwrap();
                    }
                }
                let mut bytes = vec![0; len];
                reader.read_exact(&mut bytes).unwrap();
                let path = line
                    .split_whitespace()
                    .take(2)
                    .collect::<Vec<_>>()
                    .join(" ");
                let response=match path.as_str(){
                    "GET /api/attention" if local => json!({"data":[attention]}),
                    "GET /api/attention" => json!({"data":[]}),
                    "GET /api/workers" if worker => json!({"batches":[{
                        "id":"batch_x","report":{"tasks":[{"id":"job_x","state":"working"}]}
                    }]}),
                    "GET /api/workers" => json!({"batches":[]}),
                    "GET /api/workers/batches/batch_x/attention"=>json!({"data":[{
                        "task":{"id":"job_x"},"attention":attention
                    }]}),
                    "POST /api/session/ses_x/form/frm_x/reply" if local=>{
                        assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(),json!({"answer":{"run":true,"count":3}}));
                        local=false;
                        json!({})
                    }
                    "POST /api/workers/batches/batch_x/answer" if worker=>{
                        assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(),json!({
                            "kind":"question","task":"job_x","formID":"frm_x","answer":{"run":false}
                        }));
                        worker=false;
                        json!({})
                    }
                    _=>panic!("unexpected or duplicate request {path}")
                }.to_string();
                write!(conn,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",response.len()).unwrap();
                if !worker && !local && path == "GET /api/workers" {
                    break;
                }
            }
        });
        app.update_window(handle, |_, w, cx| {
            entity.update(cx, |desktop, cx| {
                desktop.client = RedcodeClient::new(endpoint);
                desktop.page = Page::Harnesses;
                desktop.agents_view = AgentsView::Inbox;
                desktop.load_agents_view_data(AgentsView::Inbox, w, cx);
            });
        })
        .unwrap();
        for remaining in (0..=2).rev() {
            let deadline = Instant::now() + Duration::from_secs(15);
            loop {
                app.run_until_parked();
                if app.update(|cx| {
                    let desktop = entity.read(cx);
                    desktop.inbox_drafts.len() == remaining
                        && desktop.global_forms.len() == usize::from(remaining == 2)
                        && desktop
                            .workers_attention_items
                            .as_ref()
                            .and_then(|v| v["questions"].as_array())
                            .map(Vec::len)
                            == Some(usize::from(remaining > 0))
                }) {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "waiting for {remaining} pending forms"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            if remaining == 0 {
                break;
            }
            app.update_window(handle, |_, w, cx| {
                w.render_frame(cx);
                entity.update(cx, |desktop, cx| {
                    let (key, owner) = if remaining == 2 {
                        (
                            json!(["ses_x", "frm_x"]),
                            Owner::Local {
                                session: "ses_x".into(),
                                form: "frm_x".into(),
                            },
                        )
                    } else {
                        (
                            json!(["batch_x", "job_x", "frm_x", "ses_x"]),
                            Owner::Worker {
                                batch: "batch_x".into(),
                                task: "job_x".into(),
                                form: "frm_x".into(),
                            },
                        )
                    };
                    let key = key.to_string();
                    let d = desktop.inbox_drafts.get_mut(&key).unwrap();
                    d.question.fields[0].choose(&mut d.state, json!(remaining == 2));
                    desktop.send_inbox(key.clone(), owner.clone(), w, cx);
                    desktop.send_inbox(key, owner, w, cx);
                });
            })
            .unwrap();
        }
        server.join().unwrap();
    }

    #[test]
    fn native_inbox_keeps_drafts_separate_and_rebuilds_changed_fields() {
        use crate::state::{AgentsView, Page};
        use serde_json::json;
        let (mut app, handle, entity) = crate::tests_headless::open_headless_desktop();
        let mut form = json!({
            "id":"frm_x","sessionID":"ses_x","title":"Build target","metadata":{"kind":"question"},
            "fields":[
                {"key":"run","type":"boolean","title":"Run checks","required":true},
                {"key":"checks","type":"multiselect","options":[{"value":"unit","label":"Unit tests"}],
                 "when":[{"key":"run","op":"eq","value":true}]},
                {"key":"count","type":"integer","minimum":1,"maximum":5,"default":3,
                 "when":[{"key":"checks","op":"eq","value":"unit"}]}
            ]
        });
        let local = json!(["ses_x", "frm_x"]).to_string();
        let remote = json!(["batch_x", "task_x", "frm_x", "ses_x"]).to_string();
        let schemas = |form: &Value| {
            let schema = Question::parse(form).unwrap();
            BTreeMap::from([(local.clone(), schema.clone()), (remote.clone(), schema)])
        };
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |desktop, cx| {
            desktop.page = Page::Harnesses;
            desktop.agents_view = AgentsView::Inbox;
            desktop.global_forms = vec![serde_json::from_value(form.clone()).unwrap()];
            desktop.workers_attention_items = Some(json!({"questions":[{
                "key":remote,"id":"frm_x","batch":"batch_x","task":"task_x","title":"Build target"
            }]}));
            desktop.sync_inbox(schemas(&form), window, cx);
            let d = desktop.inbox_drafts.get_mut(&local).unwrap();
            d.question.fields[0].choose(&mut d.state, json!(true));
            d.question.fields[1].choose(&mut d.state, json!("unit"));
            d.fields[&2].update(cx, |input, cx| input.set_value("4", window, cx));
            desktop.sync_inbox(schemas(&form), window, cx);
            let answer = desktop.inbox_drafts[&local].project(cx);
            assert_eq!(answer.visible, vec![0, 1, 2]);
            assert_eq!(answer.answers["count"], 4);
            assert!(answer.error.is_none());
            assert_eq!(desktop.inbox_drafts[&remote].project(cx).visible, vec![0]);
            cx.notify();
        });
            window.render_frame(cx);
            entity.update(cx, |desktop, cx| {
                form["fields"][2]["maximum"] = json!(2);
                desktop.sync_inbox(schemas(&form), window, cx);
                assert_eq!(desktop.inbox_drafts[&local].project(cx).visible, vec![0]);
                assert_eq!(
                    desktop.inbox_drafts[&local].fields[&2]
                        .read(cx)
                        .value()
                        .to_string(),
                    "3"
                );
            });
        })
        .expect("render both Inbox owners");
    }
}

impl RedcodeDesktop {
    pub(crate) fn sync_inbox(
        &mut self,
        schemas: BTreeMap<String, Question>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut old = std::mem::take(&mut self.inbox_drafts);
        for (key, question) in schemas {
            if let Some(d) = old
                .remove(&key)
                .filter(|d| d.generation == self.generation && d.question == question)
            {
                self.inbox_drafts.insert(key, d);
                continue;
            }
            let mut fields = BTreeMap::new();
            let mut subscriptions = Vec::new();
            for (i, f) in question
                .fields
                .iter()
                .enumerate()
                .filter(|(_, f)| f.input())
            {
                let input = cx.new(|cx| {
                    InputState::new(window, cx)
                        .default_value(f.initial())
                        .placeholder(if f.custom && !f.choices.is_empty() {
                            "Other answer"
                        } else {
                            "Answer"
                        })
                });
                let id = key.clone();
                subscriptions.push(cx.subscribe_in(
                    &input,
                    window,
                    move |app, _, event: &InputEvent, _, cx| {
                        if matches!(event, InputEvent::Change) {
                            if let Some(d) = app.inbox_drafts.get_mut(&id) {
                                d.error = None;
                            }
                            cx.notify();
                        }
                    },
                ));
                fields.insert(i, input);
            }
            self.inbox_drafts.insert(
                key,
                AnswerDraft {
                    generation: self.generation,
                    state: question.start(),
                    question,
                    fields,
                    _subscriptions: subscriptions,
                    busy: false,
                    sent: false,
                    error: None,
                },
            );
        }
    }
    fn send_inbox(
        &mut self,
        key: String,
        owner: Owner,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(d) = self
            .inbox_drafts
            .get_mut(&key)
            .filter(|d| d.generation == self.generation && !d.busy)
        else {
            return;
        };
        let projection = d.project(cx);
        if let Some(reason) = projection.error {
            d.error = Some(reason);
            cx.notify();
            return;
        }
        d.busy = true;
        d.error = None;
        cx.notify();
        let client = self.client.clone();
        let generation = self.generation;
        let request = self.runtime.spawn(async move {
            match owner {
                Owner::Local { session, form } => {
                    client
                        .reply_form(&session, &form, &projection.answers)
                        .await
                }
                Owner::Worker { batch, task, form } => client
                    .workers_answer(
                        &batch,
                        serde_json::json!({
                            "kind":"question","task":task,"formID":form,"answer":projection.answers
                        }),
                    )
                    .await
                    .map(|_| ()),
            }
        });
        cx.spawn_in(window, async move |app, cx| {
            let result = request.await;
            let _ = app.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                if matches!(result, Ok(Ok(()))) {
                    // Keep the completed form read-only until the new snapshot
                    // drops it. A slow refresh must never expose another Submit.
                    if let Some(d) = app.inbox_drafts.get_mut(&key).filter(|d| d.busy) {
                        d.sent = true;
                    }
                    app.status_banner = Some("Answer sent.".into());
                    app.load_agents_view_data(AgentsView::Inbox, window, cx);
                } else if let Some(d) = app.inbox_drafts.get_mut(&key).filter(|d| d.busy) {
                    d.busy = false;
                    d.error =
                        Some("Answer not confirmed. Refresh the Inbox before retrying.".into());
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn inbox_controls(
        &self,
        a: &Appearance,
        key: String,
        owner: Owner,
        slot: String,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let draft = self
            .inbox_drafts
            .get(&key)
            .filter(|d| d.generation == self.generation)?;
        if draft.busy {
            let status = if draft.sent {
                "Answer sent. Waiting for refresh…"
            } else {
                "Sending answer…"
            };
            return Some(Text::new(a, status).into_any_element());
        }
        let mut form = div().flex().flex_col().w_full().gap(a.spatial().gap_sm());
        for i in draft.project(cx).visible {
            let field = &draft.question.fields[i];
            let title = format!(
                "{}{}",
                sanitize_text(&field.label),
                if field.required { " *" } else { "" }
            );
            form = form.child(Text::new(a, title).medium(true));
            if !field.description.is_empty() {
                form = form.child(
                    Text::new(a, sanitize_text(&field.description))
                        .role(TextRole::Caption)
                        .muted(true),
                );
            }
            let mut buttons = div().flex().flex_wrap().gap(a.spatial().gap_sm());
            let choices = field.buttons();
            if !choices.is_empty() {
                for (j, (value, label)) in choices.into_iter().enumerate() {
                    let id = key.clone();
                    let selected = field.checked(&draft.state, &value)
                        && (field.kind != Kind::Text
                            || draft
                                .fields
                                .get(&i)
                                .is_none_or(|v| v.read(cx).value().trim().is_empty()));
                    buttons = buttons.child(
                        Button::new(
                            a,
                            SharedString::from(format!("{slot}-{i}-{j}")),
                            sanitize_text(&label),
                        )
                        .variant(if selected {
                            ButtonVariant::Primary
                        } else {
                            ButtonVariant::Secondary
                        })
                        .size(ControlSize::Sm)
                        .on_click(cx.listener(
                            move |app, _, window, cx| {
                                let Some(d) = app
                                    .inbox_drafts
                                    .get_mut(&id)
                                    .filter(|d| !d.busy && d.generation == app.generation)
                                else {
                                    return;
                                };
                                let Some(f) = d.question.fields.get(i) else {
                                    return;
                                };
                                if f.kind == Kind::Text
                                    && let Some(input) = d.fields.get(&i)
                                    && !input.read(cx).value().is_empty()
                                {
                                    input.update(cx, |input, cx| input.set_value("", window, cx));
                                    d.state.selected.remove(&f.key);
                                }
                                f.choose(&mut d.state, value.clone());
                                d.error = None;
                                cx.notify();
                            },
                        )),
                    );
                }
                form = form.child(buttons);
            }
            if let Some(input) = draft.fields.get(&i) {
                form = form.child(a.field(
                    SharedString::from(format!("{slot}-input-{i}")),
                    input,
                    "Answer",
                ));
            }
        }
        if let Some(msg) = &draft.error {
            form = form.child(Text::new(a, msg.clone()).medium(true));
        }
        Some(
            form.child(
                Button::new(a, SharedString::from(format!("{slot}-send")), "Send answer")
                    .variant(ButtonVariant::Primary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.send_inbox(key.clone(), owner.clone(), window, cx)
                    })),
            )
            .into_any_element(),
        )
    }
}
