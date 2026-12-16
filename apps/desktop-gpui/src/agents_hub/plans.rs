//! Coordinator-owned execution. A closed panel stops polling, never the plan.
use super::*;
use redcode_client::{WorkerSnapshot, agent_plans as wire};
use reddb_design_system_gpui::gpui::component::input::InputState;

#[derive(Default)]
pub(crate) struct State {
    ticket: u64,
    list: Vec<Value>,
    plan: Option<Value>,
    pages: wire::Pages,
    fields: Option<Vec<Entity<InputState>>>,
    pending: Option<(&'static str, Value)>,
    saving: bool,
    notice: Option<String>,
}

enum Loaded {
    List(Vec<Value>),
    Plan(Value),
}

impl RedcodeDesktop {
    pub(crate) fn load_plans(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.plan_ui.fields.is_some() || self.plan_ui.pending.is_some() {
            return;
        }
        let id = self
            .plan_ui
            .plan
            .as_ref()
            .and_then(|p| p["id"].as_str())
            .map(str::to_owned);
        self.request_plan(id, None, w, cx)
    }

    fn request_plan(
        &mut self,
        id: Option<String>,
        body: Option<Value>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.plan_ui.saving {
            return;
        }
        let generation = self.generation;
        self.plan_ui.saving = body.is_some();
        self.plan_ui.pending = None;
        self.plan_ui.notice = None;
        self.plan_ui.ticket += 1;
        let ticket = self.plan_ui.ticket;
        let client = self.client.clone();
        let job = self.runtime.spawn(async move {
            if body.is_none() && id.is_none() {
                client.list_plans().await.map(Loaded::List)
            } else {
                client
                    .worker_plan(id.as_deref(), body)
                    .await
                    .map(Loaded::Plan)
            }
        });
        cx.notify();
        cx.spawn_in(w,async move|owner,cx|{
            let response=job.await;
            let _=owner.update_in(cx,|app,w,cx|{
                let ui=&mut app.plan_ui;
                if app.generation!=generation || ticket!=ui.ticket{return}
                ui.saving=false;
                match response{
                    Ok(Ok(Loaded::List(rows)))=>ui.list=rows,
                    Ok(Ok(Loaded::Plan(plan)))=>{
                        ui.fields=None;
                        let active=matches!(plan["state"].as_str(),Some("planning"|"running"|"verifying"));
                        if ui.plan.as_ref().is_none_or(|old| old["id"]!=plan["id"] || old["revision"]!=plan["revision"]){
                            ui.pages=wire::Pages::default();
                        }
                        ui.plan=Some(plan);
                        if active {
                            cx.spawn_in(w,async move|owner,cx|{
                                cx.background_executor().timer(std::time::Duration::from_secs(3)).await;
                                let _=owner.update_in(cx,|app,w,cx|{
                                    if generation==app.generation && ticket==app.plan_ui.ticket &&
                                        matches!(app.page,crate::state::Page::Harnesses|crate::state::Page::Workers)&&app.agents_view==AgentsView::Servers{
                                        app.load_plans(w,cx);
                                    }
                                });
                            }).detach();
                        }
                    }
                    _=>ui.notice=Some("Plan request failed. Refresh and check the selected revision, workers and checkout.".into())
                }
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn plan_panel(
        &self,
        a: &Appearance,
        snap: &WorkerSnapshot,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ui = &self.plan_ui;
        let mut content = div()
            .flex()
            .flex_col()
            .gap(a.spatial().gap_sm())
            .child(Heading::new(a, "Task Planner").level(4));
        if let Some(notice) = &ui.notice {
            content = content.child(Text::new(a, notice.clone()))
        }
        if ui.saving {
            return Card::new(a)
                .child(content.child(Text::new(a, "Updating plan…")))
                .into_any_element();
        }
        let ids = snap
            .workers
            .iter()
            .map(|w| w.worker.id().to_owned())
            .collect::<Vec<_>>();
        if let Some(fields) = &ui.fields {
            content = content.child(Text::new(a, wire::GUIDE));
            for (i, field) in fields.iter().enumerate() {
                content = content.child(Text::new(a, wire::FIELDS[i])).child(a.field(
                    SharedString::from(format!("plan-field-{i}")),
                    field,
                    wire::FIELDS[i],
                ));
            }
            content = content.child(Button::new(a, "preview-plan", "Preview plan").on_click(
                cx.listener(move |app, _, w, cx| {
                    let Some(fields) = &app.plan_ui.fields else {
                        return;
                    };
                    let args = fields
                        .iter()
                        .map(|v| v.read(cx).value().to_string())
                        .collect::<Vec<_>>();
                    let values = args.iter().map(String::as_str).collect::<Vec<_>>();
                    let available = ids.iter().map(String::as_str).collect::<Vec<_>>();
                    match wire::draft(&values, &available) {
                        Ok(body) => app.request_plan(None, Some(body), w, cx),
                        Err(reason) => {
                            app.plan_ui.notice = Some(reason.into());
                            cx.notify()
                        }
                    }
                }),
            ));
        } else if let Some(p) = &ui.plan {
            let id = p["id"].as_str().unwrap_or_default().to_owned();
            content = content
                .child(
                    Text::new(a, p["prompt"].as_str().unwrap_or_default().to_owned()).medium(true),
                )
                .child(Text::new(a, wire::caption(p)))
                .child(Text::new(
                    a,
                    format!(
                        "{} · {}",
                        p["state"].as_str().unwrap_or_default(),
                        p["summary"].as_str().unwrap_or_default()
                    ),
                ));
            for decision in wire::strategy(p) {
                content = content.child(Text::new(a, decision));
            }
            for (title, detail, state) in wire::steps(p) {
                content = content
                    .child(Text::new(a, format!("{title} · {state}")).medium(true))
                    .child(Text::new(a, detail));
            }
            for file in p["conflicts"].as_array().into_iter().flatten() {
                content = content.child(Text::new(
                    a,
                    format!("Conflict · {}", file.as_str().unwrap_or_default()),
                ));
            }
            if let Some(checks) = p["verification"].as_str() {
                content = content.child(Text::new(a, checks.to_owned()))
            }
            if let Some(diff) = p["changes"].as_str() {
                let (part, next) = ui.pages.view(diff);
                let mut header = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(a.spatial().gap_sm())
                    .child(
                        Heading::new(a, format!("Agent Review · {}", ui.pages.number())).level(4),
                    );
                for (key, name, offset) in
                    [("plan-prev", "Previous", None), ("plan-next", "Next", next)]
                {
                    if (key == "plan-prev" && ui.pages.number() == 1)
                        || (key == "plan-next" && next.is_none())
                    {
                        continue;
                    }
                    header =
                        header.child(Button::new(a, key, name).size(ControlSize::Sm).on_click(
                            cx.listener(move |app, _, _, cx| {
                                app.plan_ui.pages.turn(offset);
                                cx.notify();
                            }),
                        ));
                }
                content = content.child(header);
                if diff.is_empty() {
                    content = content.child(Text::new(a, "No file changes."));
                } else {
                    content = content
                        .child(CodeBlock::new(a, "plan-diff", part.to_owned()).language("diff"));
                }
            }
            if let Some((label, body)) = &ui.pending {
                let body = body.clone();
                content =
                    content
                        .child(Text::new(a, format!("{label} · {}", wire::confirmation(p))))
                        .child(Button::new(a, "commit-plan-action", "Confirm").on_click(
                            cx.listener(move |app, _, w, cx| {
                                app.request_plan(Some(id.clone()), Some(body.clone()), w, cx);
                            }),
                        ))
                        .child(Button::new(a, "cancel-plan-action", "Cancel").on_click(
                            cx.listener(|app, _, w, cx| {
                                app.plan_ui.pending = None;
                                app.load_plans(w, cx);
                            }),
                        ));
            } else {
                for (i, (label, body)) in wire::actions(p).into_iter().enumerate() {
                    content = content.child(
                        Button::new(a, SharedString::from(format!("plan-action-{i}")), label)
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.plan_ui.ticket += 1;
                                app.plan_ui.pending = Some((label, body.clone()));
                                cx.notify();
                            })),
                    );
                }
            }
        } else {
            content = content
                .child(Text::new(
                    a,
                    if ids.len() < 2 {
                        "Connect two workers to preview a plan."
                    } else {
                        wire::GUIDE
                    },
                ))
                .child(
                    Button::new(a, "new-plan", "New plan")
                        .disabled(ids.len() < 2)
                        .on_click(cx.listener(move |app, _, w, cx| {
                            let values = [
                                String::new(),
                                ids.iter().take(2).cloned().collect::<Vec<_>>().join(", "),
                                app.active_directory(cx),
                                "git".into(),
                                "default".into(),
                            ];
                            app.plan_ui.ticket += 1;
                            app.plan_ui.fields = Some(
                                values
                                    .into_iter()
                                    .map(|v| cx.new(|cx| InputState::new(w, cx).default_value(v)))
                                    .collect(),
                            );
                            app.plan_ui.notice = None;
                            cx.notify();
                        })),
                );
            for (i, p) in ui.list.iter().enumerate() {
                let Some(id) = p["id"].as_str().map(str::to_owned) else {
                    continue;
                };
                content = content
                    .child(
                        Text::new(
                            a,
                            format!(
                                "{} · {}",
                                p["state"].as_str().unwrap_or_default(),
                                p["prompt"].as_str().unwrap_or_default()
                            ),
                        )
                        .medium(true),
                    )
                    .child(Text::new(a, wire::caption(p)))
                    .child(
                        Button::new(a, SharedString::from(format!("open-plan-{i}")), "Open plan")
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, w, cx| {
                                app.request_plan(Some(id.clone()), None, w, cx)
                            })),
                    );
            }
        }
        if ui.plan.is_some() || ui.fields.is_some() {
            content = content.child(Button::new(a, "exit-plan", "All plans").on_click(
                cx.listener(|app, _, w, cx| {
                    app.plan_ui.plan = None;
                    app.plan_ui.fields = None;
                    app.plan_ui.pending = None;
                    app.load_plans(w, cx);
                }),
            ));
        }
        Card::new(a).child(content).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::wire;
    use crate::state::{AgentsView, Page};
    use reddb_design_system_gpui::gpui::test::TestWindowExt as _;
    use serde_json::json;

    #[test]
    fn renders_plans_and_confirms_the_reviewed_head() {
        let (mut app, handle, entity) = crate::tests_headless::open_headless_desktop();
        app.update_window(handle,|_,w,cx|{
            let mut plan=json!({
                "id":"plan-1","prompt":"Add search","workers":["one","two"],"state":"draft","revision":1,
                "base":"abcdef","directory":"/lab","branch":"main","check":"git",
                "tasks":[{"id":"step_1","wave":1,"worker":"one","instruction":"Implement search","state":"planned"}]
            });
            entity.update(cx,|d,cx|{
                d.page=Page::Harnesses;
                d.agents_view=AgentsView::Servers;
                d.workers=Some(serde_json::from_value(json!({"available":true,"workers":[],"batches":[]})).unwrap());
                d.plan_ui.list=vec![plan.clone()];
                cx.notify();
            });
            w.render_frame(cx);
            for state in ["planning","draft","running","conflict","review"]{
                plan["planner"]=json!("provider/model");
                plan["decisions"]=json!(["Strategy · Separate validation and implementation."]);
                plan["state"]=json!(state);
                if state=="conflict"{plan["changes"]=json!("++<<<<<<<");plan["conflicts"]=json!(["search.rs"]);}
                if state=="review"{
                    plan["head"]=json!("123456");
                    plan["revision"]=json!(8);
                    plan["changes"]=json!("+combined");
                    plan["verification"]=json!("Git checks passed");
                    plan["conflicts"]=json!([]);
                }
                entity.update(cx,|d,cx|{
                    d.plan_ui.plan=Some(plan.clone());
                    if state=="review"{
                        let pending=wire::actions(&plan).remove(0);
                        assert_eq!(pending.1,json!({"head":"123456","action":"apply","revision":8}));
                        d.plan_ui.pending=Some(pending);
                    }
                    cx.notify();
                });
                w.render_frame(cx);
            }
        }).unwrap();
    }
}
