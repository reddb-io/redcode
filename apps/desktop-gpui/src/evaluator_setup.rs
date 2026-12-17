//! User-directed evaluator setup shared with the Rune composer settings contract.
use crate::{app::RedcodeDesktop, reasoning_setup};
use reddb_design_system_gpui::{
    Appearance, ControlSize,
    base::{Button, ButtonVariant, Text},
    gpui::*,
};
use serde_json::{Value, json};

#[derive(Default)]
pub(crate) struct State {
    pub modes: std::collections::BTreeSet<String>,
    pub page: usize,
    pub(super) busy: bool,
    pub(super) note: String,
    pub(super) status: Value,
    options: Vec<(String, Value)>,
    pub(super) selected: Option<Value>,
}

enum Action {
    Load,
    Discover(Value),
    Verify(Value, Option<Value>),
}
enum Response {
    Loaded(Value),
    Options(Vec<(String, Value)>),
    Saved(Value, Value),
}

impl RedcodeDesktop {
    pub(crate) fn load_evaluators(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.evaluator_action(Action::Load, window, cx)
    }
    fn evaluator_action(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let setup = &mut self.evaluator_setup;
        if setup.busy {
            return;
        }
        setup.busy = true;
        setup.note = match &action {
            Action::Load => "Loading settings…",
            Action::Discover(_) => "Loading models…",
            Action::Verify(..) => "Verifying the selected evaluator…",
        }
        .into();
        if !matches!(action, Action::Verify(..)) {
            setup.selected = None;
            setup.options.clear();
            setup.page = 0;
            self.evaluator_search
                .update(cx, |field, cx| field.set_value("", window, cx));
        }
        let generation = self.generation;
        let before = setup.status["settings"].clone();
        let client = self.client.clone();
        let task = self.runtime.spawn(async move {
            let load = || client.intelligence_status(None);
            let error = "Could not read settings. Refresh and try again.";
            match action {
                Action::Load => load().await.map(Response::Loaded).map_err(|_| error),
                Action::Discover(c) => {
                    let models = client
                        .discover_intelligence_models(json!({"evaluator":c}))
                        .await
                        .map_err(|_| "Discovery failed. Check this connection.")?;
                    Ok(Response::Options(reasoning_setup::options(&c, &models)))
                }
                Action::Verify(c, principal) => {
                    let failure = "Verification failed. Settings unchanged.";
                    let check = client
                        .probe_intelligence(json!({"evaluator":c}))
                        .await
                        .map_err(|_| failure)?;
                    let body =
                        reasoning_setup::verified_save(&before, &c, &check, principal.as_ref())
                            .ok_or(failure)?;
                    if load().await.map_err(|_| error)?["settings"] != before {
                        return Err("Settings changed. Refresh and choose again.");
                    }
                    client
                        .save_intelligence(body.clone())
                        .await
                        .map_err(|_| "Save not confirmed. Refresh before retrying.")?;
                    Ok(Response::Saved(
                        load()
                            .await
                            .map_err(|_| "Saved. Refresh to confirm the active evaluator.")?,
                        body["settings"].clone(),
                    ))
                }
            }
        });
        cx.spawn_in(window, async move |owner, cx| {
            let result = task
                .await
                .unwrap_or(Err("Request interrupted. Refresh to check."));
            let _ = owner.update_in(cx, |app, _, cx| {
                if app.generation != generation {
                    return;
                }
                let setup = &mut app.evaluator_setup;
                setup.busy = false;
                setup.note = match result {
                    Err(msg) => msg.into(),
                    Ok(Response::Loaded(status)) => {
                        setup.status = status;
                        String::new()
                    }
                    Ok(Response::Options(options)) => {
                        setup.options = options;
                        if setup.options.is_empty() {
                            "No models returned. Check the saved connection.".into()
                        } else {
                            "Select a model to review before saving.".into()
                        }
                    }
                    Ok(Response::Saved(status, expected)) => {
                        let matches = status["settings"] == expected;
                        setup.status = status;
                        setup.options.clear();
                        setup.selected = None;
                        app.intelligence_status = None;
                        if matches {
                            "System One verified and saved."
                        } else {
                            "Saved settings differ. Review the active evaluator."
                        }
                        .into()
                    }
                };
                cx.notify()
            });
        })
        .detach();
        cx.notify()
    }
    pub(crate) fn evaluator_panel(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.evaluator_setup;
        let busy = state.busy;
        let model = state
            .status
            .pointer("/settings/evaluator/model")
            .and_then(Value::as_str)
            .unwrap_or("No saved model");
        let mut panel = div()
            .flex()
            .flex_col()
            .gap(a.spatial().gap_sm())
            .child(Text::new(a, format!("System One · {model}")))
            .child(
                Button::new(a, "evaluator-refresh", "Refresh settings")
                    .variant(ButtonVariant::Secondary)
                    .disabled(busy)
                    .on_click(cx.listener(|app, _, window, cx| app.load_evaluators(window, cx))),
            );
        let accounts = reasoning_setup::connections(&state.status);
        if accounts.is_empty() && state.status.is_object() {
            panel = panel.child(Text::new(
                a,
                "Connect an evaluator in Settings → Providers.",
            ))
        }
        for (i, (name, c)) in accounts.into_iter().enumerate() {
            panel = panel.child(
                Button::new(
                    a,
                    SharedString::from(format!("eval-discover-{i}")),
                    format!("Discover models · {name}"),
                )
                .disabled(busy)
                .on_click(cx.listener(move |app, _, window, cx| {
                    app.evaluator_action(Action::Discover(c.clone()), window, cx)
                })),
            );
        }
        if !state.note.is_empty() {
            panel = panel.child(Text::new(a, state.note.clone()))
        }
        if let Some(selected) = &state.selected {
            let candidate = selected.clone();
            panel = panel
                .child(Text::new(
                    a,
                    format!(
                        "Verify {} using the saved connection before updating System One.",
                        candidate["model"].as_str().unwrap_or_default()
                    ),
                ))
                .child(
                    Button::new(a, "evaluator-save", "Verify and save")
                        .variant(ButtonVariant::Primary)
                        .disabled(busy)
                        .on_click(cx.listener(move |app, _, window, cx| {
                            app.evaluator_action(
                                Action::Verify(candidate.clone(), None),
                                window,
                                cx,
                            )
                        })),
                )
                .child(
                    Button::new(a, "evaluator-back", "Back to models")
                        .disabled(busy)
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.evaluator_setup.selected = None;
                            app.evaluator_setup.note.clear();
                            cx.notify()
                        })),
                );
            let model = self
                .selected_session_id
                .as_ref()
                .and_then(|sid| self.sessions.iter().find(|s| &s.id == sid))
                .and_then(|s| s.model.as_ref())
                .or_else(|| {
                    self.selected_session_id
                        .is_none()
                        .then_some(self.draft_model.as_ref())
                        .flatten()
                });
            if let Some(model) = model
                && let (Some(id), Some(provider)) = (&model.model_id, &model.provider_id)
            {
                let candidate = selected.clone();
                let principal = json!({"providerID":provider,"id":id});
                panel = panel
                    .child(Text::new(
                        a,
                        "Use this model as System Two for this server.",
                    ))
                    .child(
                        Button::new(
                            a,
                            "evaluator-enable",
                            format!("Verify and enable with {id} · {provider}"),
                        )
                        .disabled(busy)
                        .on_click(cx.listener(
                            move |app, _, window, cx| {
                                app.evaluator_action(
                                    Action::Verify(candidate.clone(), Some(principal.clone())),
                                    window,
                                    cx,
                                )
                            },
                        )),
                    );
            }
        } else if !state.options.is_empty() {
            let query = self.evaluator_search.read(cx).value().to_lowercase();
            let items = state
                .options
                .iter()
                .filter(|(n, _)| n.to_lowercase().contains(query.trim()))
                .collect::<Vec<_>>();
            const PAGE: usize = 20;
            let page = state.page.min(items.len().saturating_sub(1) / PAGE);
            panel = panel
                .child(a.field(
                    "evaluator-search",
                    &self.evaluator_search,
                    "Search evaluator models",
                ))
                .child(
                    div()
                        .flex()
                        .gap(a.spatial().gap_sm())
                        .child(
                            Button::new(a, "eval-prev", "Previous")
                                .disabled(page == 0 || busy)
                                .on_click(cx.listener(|app, _, _, cx| {
                                    app.evaluator_setup.page =
                                        app.evaluator_setup.page.saturating_sub(1);
                                    cx.notify()
                                })),
                        )
                        .child(Text::new(
                            a,
                            format!(
                                "{} models · Page {} of {}",
                                items.len(),
                                page + 1,
                                items.len().div_ceil(PAGE).max(1)
                            ),
                        ))
                        .child(
                            Button::new(a, "eval-next", "Next")
                                .disabled((page + 1) * PAGE >= items.len() || busy)
                                .on_click(cx.listener(|app, _, _, cx| {
                                    app.evaluator_setup.page += 1;
                                    cx.notify()
                                })),
                        ),
                );
            for (i, (name, c)) in items.into_iter().skip(page * PAGE).take(PAGE).enumerate() {
                let candidate = c.clone();
                panel = panel.child(
                    Button::new(
                        a,
                        SharedString::from(format!("eval-option-{i}")),
                        name.clone(),
                    )
                    .size(ControlSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .disabled(busy)
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.evaluator_setup.selected = Some(candidate.clone());
                        app.evaluator_setup.note.clear();
                        cx.notify()
                    })),
                );
            }
        }
        panel.into_any_element()
    }
}
