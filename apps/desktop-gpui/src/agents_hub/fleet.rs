//! Native controls for reviewed Fleet actions and session-bound schedules.
#[cfg(test)]
mod tests {
    use super::{Bulk, Trigger};
    use crate::state::{AgentsView, Page};
    use reddb_design_system_gpui::gpui::test::TestWindowExt as _;
    use serde_json::json;
    #[test]
    fn fleet_and_all_scheduler_modes_render_with_a_real_target() {
        let (mut app, handle, entity) = crate::tests_headless::open_headless_desktop();
        app.update_window(handle,|_,window,cx|{
            entity.update(cx,|d,cx|{
                d.page=Page::Harnesses;
                d.agents_view=AgentsView::Sessions;
                d.agent_ops.selecting=true;
                cx.notify();
            });
            window.render_frame(cx);
            entity.update(cx,|d,cx|{
                d.agent_ops.selection.toggle("ses_one");
                d.agent_ops.selection.prepare(Bulk::Archive,&["ses_one".into()]);
                cx.notify();
            });
            window.render_frame(cx);
            entity.update(cx,|d,cx|{
                d.agents_view=AgentsView::Environments;
                d.worker_envs=Some(json!({"engine":"test","available":true,"environments":[
                    {"state":"stopped","id":"dev","phase":"complete","image":"example"},
                    {"state":"ready","id":"active","phase":"complete","image":"example"}
                ]}));
                d.agent_ops.environment=Some(("dev".into(),redcode_client::agents_operations::EnvironmentAction::Start));
                cx.notify();
            });
            window.render_frame(cx);
            for t in Trigger::ALL{
                entity.update(cx,|d,cx|{
                    d.agents_view=AgentsView::Automations;
                    d.agent_ops.session=Some("ses_one".into());
                    d.choose_trigger(t,window,cx);
                    d.automations=vec![serde_json::from_value(json!({"id":"auto_1","sessionID":"ses_one","title":"Daily review","schedule":{"type":"fixed_time","timeOfDay":"09:00","timeZone":"UTC"}})).unwrap()];
                    assert_eq!(d.automations[0].name.as_deref(),Some("Daily review"));
                    d.agent_ops.history=Some(("ses_one".into(),"auto_1".into(),vec![json!({"id":"arun_one","status":"admitted","trigger":"manual","delivery":"confirmed","created":10000})]));
                    cx.notify();
                });
                window.render_frame(cx);
            }
        }).unwrap();
    }
}
use super::*;
use redcode_client::agents_operations::{Bulk, Selection, Trigger, id_ok, timestamp};
use reddb_design_system_gpui::base::Table;

#[derive(Default)]
pub(crate) struct State {
    environment: Option<(String, redcode_client::agents_operations::EnvironmentAction)>,
    environment_busy: bool,
    environment_notice: String,
    pub selecting: bool,
    pub choosing_target: bool,
    pub selection: Selection,
    pub busy: bool,
    pub notice: String,
    pub trigger: Trigger,
    pub creating: bool,
    pub session: Option<String>,
    pub history: Option<(String, String, Vec<Value>)>,
    pub reading: bool,
    pub running: bool,
    pub schedule_notice: String,
    pub split_usage: bool,
    pub spend_line: bool,
}

fn small(a: &Appearance, key: impl Into<String>, label: impl Into<String>, active: bool) -> Button {
    Button::new(
        a,
        SharedString::from(key.into()),
        SharedString::from(label.into()),
    )
    .variant(if active {
        ButtonVariant::Primary
    } else {
        ButtonVariant::Ghost
    })
    .size(ControlSize::Sm)
}
impl RedcodeDesktop {
    pub(super) fn environment_controls(
        &self,
        a: &Appearance,
        snapshot: &Value,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use redcode_client::agents_operations::EnvironmentAction;
        let mut list = div().flex().flex_col().w_full().gap(a.spatial().gap_sm());
        let available = snapshot["available"] == true;
        let rows = snapshot["environments"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        let engine = sanitize_text(snapshot["engine"].as_str().unwrap_or("Unknown engine"));
        let ready = rows.iter().filter(|e| e["state"] == "ready").count();
        list = list.child(
            MetricStrip::new(a, "worker-engine", "Worker environments")
                .child(KpiCard::new(a, "env-engine", "Engine", engine))
                .child(KpiCard::new(
                    a,
                    "env-total",
                    "Environments",
                    rows.len().to_string(),
                ))
                .child(KpiCard::new(a, "env-ready", "Ready", ready.to_string())),
        );
        if !available || rows.is_empty() {
            list = list.child(EmptyState::new(
                a,
                "no-worker-env",
                if available {
                    "No worker environments"
                } else {
                    "The environment engine is unavailable."
                },
            ));
        }
        if !self.agent_ops.environment_notice.is_empty() {
            list = list.child(Text::new(a, self.agent_ops.environment_notice.clone()));
        }
        for (i, env) in rows.iter().enumerate() {
            let Some(id) = env["id"].as_str().filter(|id| id_ok(id)) else {
                continue;
            };
            let field = |key: &str| match &env[key] {
                Value::String(s) => sanitize_text(s),
                Value::Number(n) => n.to_string(),
                _ => "—".into(),
            };
            let mut content = div()
                .flex()
                .flex_col()
                .gap(a.spatial().gap_sm())
                .child(Heading::new(a, format!("{id} · {}", field("image"))).level(4))
                .child(
                    Text::new(
                        a,
                        format!(
                            "{} · {} · {} · {} CPU · {} MiB",
                            field("state"),
                            field("phase"),
                            field("ref"),
                            field("cpu"),
                            field("memoryMiB")
                        ),
                    )
                    .role(TextRole::Caption),
                );
            if let Some(message) = env["error"].as_str() {
                content = content.child(Text::new(a, sanitize_text(message)));
            }
            let mut row = div().flex().flex_wrap().gap(a.spatial().gap_sm());
            if available {
                for op in EnvironmentAction::targets(env) {
                    let target = id.to_owned();
                    let confirm =
                        self.agent_ops.environment.as_ref() == Some(&(target.clone(), op));
                    let label = if confirm {
                        format!("Confirm {}", op.label().to_lowercase())
                    } else {
                        op.label().into()
                    };
                    row = row.child(
                        small(a, format!("env-{i}-{op:?}"), label, confirm)
                            .disabled(self.agent_ops.environment_busy)
                            .on_click(cx.listener(move |app, _, w, cx| {
                                let selected = (target.clone(), op);
                                if confirm && app.agent_ops.environment.as_ref() == Some(&selected)
                                {
                                    app.control_environment(w, cx)
                                } else {
                                    app.agent_ops.environment = Some(selected);
                                    cx.notify();
                                }
                            })),
                    );
                    if confirm {
                        row = row.child(
                            small(a, format!("env-cancel-{i}"), "Cancel", false)
                                .disabled(self.agent_ops.environment_busy)
                                .on_click(cx.listener(|app, _, _, cx| {
                                    app.agent_ops.environment = None;
                                    cx.notify();
                                })),
                        );
                    }
                }
            }
            content = content.child(row);
            list = list.child(Card::new(a).child(content));
        }
        list.into_any_element()
    }
    fn control_environment(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.agent_ops.environment_busy {
            return;
        }
        let Some((id, action)) = self.agent_ops.environment.take() else {
            return;
        };
        self.agent_ops.environment_busy = true;
        self.agent_ops.environment_notice = format!("Updating {id}…");
        let client = self.client.clone();
        let generation = self.generation;
        let task = self
            .runtime
            .spawn(async move { client.control_environment(&id, action).await });
        cx.notify();
        cx.spawn_in(w, async move |owner, cx| {
            let ok = matches!(task.await, Ok(Ok(_)));
            let _ = owner.update_in(cx, |app, w, cx| {
                if app.generation != generation {
                    return;
                }
                app.agent_ops.environment_busy = false;
                app.agent_ops.environment_notice = if ok {
                    "Request accepted. Refreshing…"
                } else {
                    "Change not confirmed. Check the current environment state."
                }
                .into();
                app.load_agents_view_data(AgentsView::Environments, w, cx);
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn fleet_pick(&self, a: &Appearance, id: String, cx: &mut Context<Self>) -> Button {
        if self.agent_ops.choosing_target {
            return small(a, format!("auto-target-{id}"), "Use session", true).on_click(
                cx.listener(move |app, _, w, cx| {
                    app.agent_ops.session = Some(id.clone());
                    app.agent_ops.choosing_target = false;
                    app.select_agents_view(AgentsView::Automations, w, cx);
                }),
            );
        }
        let selected = self.agent_ops.selection.ids.contains(&id);
        small(
            a,
            format!("fleet-pick-{id}"),
            if selected { "Selected" } else { "Select" },
            selected,
        )
        .on_click(cx.listener(move |app, _, _, cx| {
            app.agent_ops.selection.toggle(&id);
            cx.notify();
        }))
    }
    pub(super) fn fleet_toolbar(
        &self,
        a: &Appearance,
        visible: Vec<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = &self.agent_ops;
        let mut block = div().flex().flex_col().gap(a.spatial().gap_sm());
        if state.choosing_target {
            return small(a, "cancel-selection", "Cancel session selection", false)
                .on_click(cx.listener(|app, _, w, cx| {
                    app.agent_ops.choosing_target = false;
                    app.select_agents_view(AgentsView::Automations, w, cx);
                }))
                .into_any_element();
        }
        if !state.notice.is_empty() {
            block = block.child(Text::new(a, state.notice.clone()));
        }
        let mut row = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(a.spatial().gap_sm());
        if let Some((op, ids)) = &state.selection.review {
            if state.busy {
                return block
                    .child(Text::new(
                        a,
                        "Checking current activity and applying changes…",
                    ))
                    .into_any_element();
            }
            row = row
                .child(Text::new(
                    a,
                    format!(
                        "{} {} selected · Ineligible sessions will be skipped",
                        op.label(),
                        ids.len()
                    ),
                ))
                .child(
                    small(
                        a,
                        "fleet-confirm",
                        format!("Confirm {}", op.label().to_lowercase()),
                        true,
                    )
                    .on_click(cx.listener(|app, _, w, cx| app.confirm_fleet(w, cx))),
                )
                .child(
                    small(a, "fleet-cancel", "Cancel", false).on_click(cx.listener(
                        |app, _, _, cx| {
                            app.agent_ops.selection.review = None;
                            cx.notify();
                        },
                    )),
                );
            block = block.child(row);
            for id in ids {
                let title = self
                    .sessions
                    .iter()
                    .find(|s| &s.id == id)
                    .map(|s| sanitize_text(&session_display_title(s)))
                    .unwrap_or_else(|| "Session".into());
                block =
                    block.child(Text::new(a, format!("{title} · {id}")).role(TextRole::Caption));
            }
            return Card::new(a).child(block).into_any_element();
        }
        row = row.child(
            small(
                a,
                "fleet-select",
                if state.selecting {
                    "Done"
                } else {
                    "Select sessions"
                },
                state.selecting,
            )
            .on_click(cx.listener(|app, _, _, cx| {
                app.agent_ops.selecting = !app.agent_ops.selecting;
                app.agent_ops.selection = Default::default();
                app.agent_ops.notice.clear();
                cx.notify();
            })),
        );
        if state.selecting {
            let count = visible
                .iter()
                .filter(|id| state.selection.ids.contains(*id))
                .count();
            let shown = visible.clone();
            row =
                row.child(small(a, "fleet-visible", "Select visible", false).on_click(
                    cx.listener(move |app, _, _, cx| {
                        app.agent_ops.selection.ids.extend(shown.iter().cloned());
                        cx.notify();
                    }),
                ))
                .child(
                    small(a, "fleet-clear", "Clear", false).on_click(cx.listener(
                        |app, _, _, cx| {
                            app.agent_ops.selection.ids.clear();
                            cx.notify();
                        },
                    )),
                )
                .child(
                    Text::new(
                        a,
                        format!("{count} visible · {} selected", state.selection.ids.len()),
                    )
                    .role(TextRole::Caption),
                );
            if count > 0 {
                let targets = visible
                    .iter()
                    .filter(|id| state.selection.ids.contains(*id))
                    .cloned()
                    .collect::<std::collections::BTreeSet<_>>();
                let unpin = targets.is_subset(&self.pinned_sessions);
                row = row.child(
                    small(a, "fleet-pin", if unpin { "Unpin" } else { "Pin" }, false).on_click(
                        cx.listener(move |app, _, _, cx| {
                            if targets.is_subset(&app.pinned_sessions) != unpin {
                                return;
                            }
                            app.pin_selected(&targets, cx);
                            cx.notify();
                        }),
                    ),
                );
                for op in [Bulk::Archive, Bulk::Interrupt] {
                    let ids = visible.clone();
                    row = row.child(
                        small(a, format!("fleet-{}", op.label()), op.label(), false).on_click(
                            cx.listener(move |app, _, _, cx| {
                                app.agent_ops.selection.prepare(op, &ids);
                                app.agent_ops.notice.clear();
                                cx.notify();
                            }),
                        ),
                    );
                }
            }
        }
        block.child(row).into_any_element()
    }
    fn confirm_fleet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.agent_ops.busy {
            return;
        }
        let Some((op, ids)) = self.agent_ops.selection.review.clone() else {
            return;
        };
        let client = self.client.clone();
        let generation = self.generation;
        self.agent_ops.busy = true;
        cx.notify();
        let task = self
            .runtime
            .spawn(async move { client.fleet_batch(op, &ids).await });
        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await.unwrap_or_default();
            let _ = owner.update_in(cx, |app, w, cx| {
                if app.generation != generation {
                    return;
                }
                app.agent_ops.busy = false;
                app.agent_ops.notice = app.agent_ops.selection.finish(&result);
                app.load_agents_view_data(AgentsView::Sessions, w, cx);
                cx.notify();
            });
        })
        .detach();
    }
    fn choose_trigger(&mut self, t: Trigger, w: &mut Window, cx: &mut Context<Self>) {
        if self.agent_ops.trigger == t {
            return;
        }
        self.agent_ops.trigger = t;
        self.agent_ops.schedule_notice.clear();
        let defaults = t.defaults();
        self.automation_schedule_input
            .update(cx, |v, cx| v.set_value(defaults[1], w, cx));
        for (i, value) in [defaults[3], defaults[4], ""].into_iter().enumerate() {
            self.schedule_extra[i].update(cx, |v, cx| v.set_value(value, w, cx));
        }
        cx.notify();
    }
    fn schedule_target(&self) -> Option<&String> {
        if self.page == crate::state::Page::Harnesses {
            self.agent_ops
                .session
                .as_ref()
                .or(self.selected_session_id.as_ref())
        } else {
            self.selected_session_id.as_ref()
        }
    }
    pub(crate) fn scheduler(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.agent_ops;
        let t = state.trigger;
        let labels = t.fields();
        let mut form = div()
            .flex()
            .flex_col()
            .gap(a.spatial().gap_sm())
            .child(Heading::new(a, "Create automation").level(4));
        let session = self.schedule_target();
        let mut targets = div().flex().flex_wrap().gap(a.spatial().gap_sm());
        if let Some(id) = session {
            let title = self
                .sessions
                .iter()
                .find(|s| s.id == *id)
                .map(|s| sanitize_text(&session_display_title(s)))
                .unwrap_or_else(|| id.clone());
            targets = targets.child(Text::new(a, format!("Session · {title}")));
        } else {
            targets = targets.child(Text::new(a, "Choose a session in the fleet."));
        }
        targets = targets.child(
            small(a, "schedule-target", "Select session", false).on_click(cx.listener(
                |app, _, w, cx| {
                    app.agent_ops.selection.review = None;
                    app.agent_ops.choosing_target = true;
                    app.select_agents_view(AgentsView::Sessions, w, cx);
                },
            )),
        );
        form = form.child(targets);
        let mut tabs = div().flex().flex_wrap().gap(a.spatial().gap_sm());
        for trigger in Trigger::ALL {
            tabs = tabs.child(
                small(
                    a,
                    format!("auto-type-{:?}", trigger),
                    trigger.label(),
                    trigger == t,
                )
                .on_click(cx.listener(move |app, _, w, cx| app.choose_trigger(trigger, w, cx))),
            );
        }
        form = form
            .child(tabs)
            .child(a.field("auto-name", &self.automation_name_input, labels[0]))
            .child(a.field("auto-schedule", &self.automation_schedule_input, labels[1]));
        if labels.len() > 3 {
            form = form.child(a.field("auto-extra", &self.schedule_extra[0], labels[3]));
        }
        if labels.len() > 4 {
            form = form.child(a.field("auto-days", &self.schedule_extra[1], labels[4]));
        }
        form = form.child(a.field("auto-prompt", &self.automation_prompt_input, labels[2]));
        if t != Trigger::Event {
            form = form.child(a.field(
                "auto-condition",
                &self.schedule_extra[2],
                "Only while this process runs (optional)",
            ));
        }
        if !state.schedule_notice.is_empty() {
            form = form.child(Text::new(a, state.schedule_notice.clone()));
        }
        form = form.child(
            small(a, "btn-create-auto", "Create automation", true)
                .disabled(session.is_none() || state.creating)
                .on_click(cx.listener(|app, _, w, cx| app.create_automation_from_inputs(w, cx))),
        );
        Card::new(a).child(form).into_any_element()
    }

    pub(crate) fn create_automation_from_inputs(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.agent_ops.creating {
            return;
        }
        let Some(id) = self.schedule_target().cloned().filter(|id| id_ok(id)) else {
            return;
        };
        let fields = [
            &self.automation_name_input,
            &self.automation_schedule_input,
            &self.automation_prompt_input,
            &self.schedule_extra[0],
            &self.schedule_extra[1],
            &self.schedule_extra[2],
        ]
        .map(|e| e.read(cx).value().to_string());
        let args = fields.each_ref().map(|s| s.as_str());
        let payload = match self.agent_ops.trigger.create(&args, args[5]) {
            Ok(body) => body,
            Err(message) => {
                self.agent_ops.schedule_notice = message.into();
                cx.notify();
                return;
            }
        };
        self.agent_ops.creating = true;
        self.agent_ops.schedule_notice.clear();
        cx.notify();
        let generation = self.generation;
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.create_automation(&id, payload).await });
        cx.spawn_in(w, async move |owner, cx| {
            let success = matches!(task.await, Ok(Ok(_)));
            let _ = owner.update_in(cx, |app, w, cx| {
                if app.generation != generation {
                    return;
                }
                app.agent_ops.creating = false;
                if success {
                    app.agent_ops.schedule_notice = "Automation created.".into();
                    app.load_agents_view_data(AgentsView::Automations, w, cx);
                } else {
                    app.agent_ops.schedule_notice =
                        "Creation not confirmed. Check the schedule and refresh before retrying."
                            .into();
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn automation_tools(
        &self,
        a: &Appearance,
        index: usize,
        session: String,
        id: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = &self.agent_ops;
        let current = state
            .history
            .as_ref()
            .filter(|(s, i, _)| s == &session && i == &id);
        let target = (session.clone(), id.clone());
        let mut block = div().flex().flex_col().gap(a.spatial().gap_sm()).child(
            div()
                .flex()
                .flex_wrap()
                .gap(a.spatial().gap_sm())
                .child(
                    small(a, format!("run-auto-{index}"), "Run once", false)
                        .disabled(state.running || state.reading)
                        .on_click(cx.listener(move |app, _, w, cx| {
                            app.read_runs(target.0.clone(), target.1.clone(), true, w, cx)
                        })),
                )
                .child(
                    small(
                        a,
                        format!("past-auto-{index}"),
                        "Run history",
                        current.is_some(),
                    )
                    .disabled(state.running || state.reading)
                    .on_click(cx.listener(move |app, _, w, cx| {
                        app.read_runs(session.clone(), id.clone(), false, w, cx)
                    })),
                ),
        );
        if let Some((_, _, runs)) = current {
            let rows = runs
                .iter()
                .map(|run| {
                    let val = |k: &str| sanitize_text(run[k].as_str().unwrap_or("—")).into();
                    vec![
                        SharedString::from(timestamp(&run["created"])),
                        val("trigger"),
                        val("status"),
                        val("delivery"),
                        val("error"),
                    ]
                })
                .collect::<Vec<_>>();
            if rows.is_empty() {
                block = block.child(Text::new(a, "No runs recorded for this automation."));
            } else {
                block = block.child(
                    Table::new(
                        a,
                        ["Created", "Trigger", "Status", "Delivery", "Error"],
                        rows,
                    )
                    .striped(true),
                );
            }
        }
        block.into_any_element()
    }

    fn read_runs(
        &mut self,
        session: String,
        id: String,
        run: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.agent_ops.running || self.agent_ops.reading {
            return;
        }
        self.agent_ops.running = run;
        self.agent_ops.reading = true;
        self.agent_ops.history = None;
        self.agent_ops.schedule_notice = if run {
            "Requesting a run…"
        } else {
            "Loading run history…"
        }
        .into();
        cx.notify();
        let generation = self.generation;
        let client = self.client.clone();
        let (sid, aid) = (session.clone(), id.clone());
        let task = self.runtime.spawn(async move {
            let accepted = !run || client.run_automation(&sid, &aid).await.is_ok();
            (accepted, client.automation_history(&sid, &aid).await.ok())
        });
        cx.spawn_in(w, async move |owner, cx| {
            let (accepted, history) = task.await.unwrap_or((false, None));
            let _ = owner.update_in(cx, |app, _, cx| {
                if app.generation != generation {
                    return;
                }
                app.agent_ops.running = false;
                app.agent_ops.reading = false;
                app.agent_ops.schedule_notice = match (run, accepted, history.is_some()) {
                    (true, false, _) => "Run not confirmed. Check history before retrying.",
                    (true, true, false) => "Run requested. History unavailable.",
                    (_, _, false) => "History unavailable. Refresh to retry.",
                    (true, true, true) => "Run requested.",
                    _ => "",
                }
                .into();
                app.agent_ops.history = history.map(|rows| (session, id, rows));
                cx.notify();
            });
        })
        .detach();
    }
}
