//! Configure an agent on the selected server. Provider API keys never enter this flow.
use crate::{
    app::{AbortOnDrop, RedcodeDesktop},
    settings_deep::redact_diagnostic_text as safe,
    state::{AgentsView, Page},
};
use redcode_client::{HarnessProvider, agents_protocol as protocol};
use reddb_design_system_gpui::{
    Appearance, ControlSize, TextRole,
    base::{Button, ButtonVariant, Card, Heading, Text},
    gpui::{component::input::InputState, *},
};
use serde_json::{Value, json};
use std::time::Duration;

pub(crate) struct CliSetup {
    driver: &'static str,
    original: Option<String>,
    fields: Vec<Entity<InputState>>,
}

enum Action {
    Save(Value),
    Check,
    Install,
    Login,
    Cancel,
}

fn title(driver: &str) -> &'static str {
    match driver {
        "codex" => "Codex CLI",
        "claude" => "Claude Code",
        "antigravity" => "Antigravity ACP",
        _ => "Custom ACP",
    }
}

impl RedcodeDesktop {
    fn edit_cli(
        &mut self,
        driver: &'static str,
        current: Option<&HarnessProvider>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let original = current.and_then(|p| p.id.clone());
        let values = [
            original
                .clone()
                .unwrap_or_else(|| format!("{driver}-default")),
            current
                .and_then(|p| p.label.clone())
                .unwrap_or_else(|| "Default".into()),
            current.map(|p| p.executable.clone()).unwrap_or_else(|| {
                match driver {
                    "acp" => "",
                    "antigravity" => "agy",
                    _ => driver,
                }
                .into()
            }),
            current.and_then(|p| p.home.clone()).unwrap_or_default(),
            current
                .map(|p| json!(p.arguments).to_string())
                .unwrap_or_else(|| "[]".into()),
        ];
        let fields = values
            .into_iter()
            .zip(protocol::CLI_FIELDS)
            .map(|(value, label)| {
                cx.new(|cx| {
                    let mut input = InputState::new(window, cx).placeholder(label);
                    input.set_value(value, window, cx);
                    input
                })
            })
            .collect();
        self.cli_setup = Some(CliSetup {
            driver,
            original,
            fields,
        });
        cx.notify();
    }

    fn save_cli(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = &self.cli_setup else { return };
        let values = edit
            .fields
            .iter()
            .map(|f| f.read(cx).value().to_string())
            .collect::<Vec<_>>();
        let args = values.iter().map(String::as_str).collect::<Vec<_>>();
        let payload = match protocol::cli_config(edit.driver, &args) {
            Ok(body) => body,
            Err(message) => {
                self.status_banner = Some(message.into());
                cx.notify();
                return;
            }
        };
        let id = values[0].trim();
        if edit.original.as_deref() != Some(id)
            && self
                .harnesses
                .iter()
                .flat_map(|s| &s.providers)
                .any(|p| p.id.as_deref() == Some(id))
        {
            self.status_banner = Some(
                "This ID already exists. Choose Configure on that instance to edit it.".into(),
            );
            cx.notify();
            return;
        }
        self.cli_action(id.into(), Action::Save(payload), window, cx);
    }

    pub(crate) fn render_cli_agents(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let gap = a.spatial().gap_sm();
        let row = || div().w_full().flex().flex_wrap().items_center().gap(gap);
        let mut card = Card::new(a).child(Heading::new(a,"CLI agents").level(4))
            .child(Text::new(a, "Runs on the connected server. Start opens an agent session in the current workspace.").role(TextRole::Caption).muted(true));
        let mut add = row();
        for driver in ["codex", "antigravity", "claude", "acp"] {
            add = add.child(
                Button::new(
                    a,
                    SharedString::from(format!("add-cli-{driver}")),
                    format!("+ {}", title(driver)),
                )
                .size(ControlSize::Sm)
                .variant(ButtonVariant::Secondary)
                .on_click(cx.listener(move |app, _, w, cx| app.edit_cli(driver, None, w, cx))),
            );
        }
        card = card.child(add);
        if self.harness_control.stale {
            card = card.child(Text::new(
                a,
                "Unable to refresh CLI agents. Check the server connection.",
            ));
        }
        if let Some(edit) = &self.cli_setup {
            card = card.child(Heading::new(a,format!("Configure {}", title(edit.driver))).level(5))
                .child(Text::new(a,protocol::official_provider_hint(edit.driver).unwrap_or("Enter an ACP executable. Sign in through that agent's own CLI.")).role(TextRole::Caption))
                .child(Text::new(a,"Changing the instance ID creates a separate configuration. Enter each argument separately in the array. Keep credentials out of these fields.").role(TextRole::Caption).muted(true));
            let mut fields = row();
            for (i, field) in edit.fields.iter().enumerate() {
                fields = fields.child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(230.))
                        .gap(gap)
                        .child(Text::new(a, protocol::CLI_FIELDS[i]).role(TextRole::Caption))
                        .child(a.field(
                            SharedString::from(format!("cli-field-{i}")),
                            field,
                            protocol::CLI_FIELDS[i],
                        )),
                );
            }
            card = card.child(fields);
            card = card.child(
                row()
                    .child(
                        Button::new(a, "cli-save", "Save and check")
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, w, cx| app.save_cli(w, cx))),
                    )
                    .child(
                        Button::new(a, "cli-dismiss", "Cancel")
                            .size(ControlSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.cli_setup = None;
                                cx.notify();
                            })),
                    ),
            );
        }
        if let Some((id, login)) = &self.cli_login {
            let target = id.clone();
            let mut actions = row()
                .child(Text::new(a, format!("{id} · Waiting for sign-in")).role(TextRole::Caption));
            if let Some(code) = login["code"].as_str() {
                actions = actions.child(Text::new(a, format!("Device code: {code}")).medium(true));
            }
            if let Some(url) = login["url"].as_str().filter(|v| v.starts_with("https://")) {
                let url = url.to_owned();
                actions = actions.child(
                    Button::new(a, "cli-browser", "Open sign-in")
                        .size(ControlSize::Sm)
                        .on_click(move |_, _, cx| cx.open_url(&url)),
                );
            }
            card = card.child(
                actions.child(
                    Button::new(a, "cli-cancel", "Cancel sign-in")
                        .variant(ButtonVariant::Ghost)
                        .size(ControlSize::Sm)
                        .on_click(cx.listener(move |app, _, w, cx| {
                            app.cli_action(target.clone(), Action::Cancel, w, cx)
                        })),
                ),
            );
        }
        for (idx, p) in self.harnesses.iter().flat_map(|s| &s.providers).enumerate() {
            let driver = p.driver.as_str();
            let id = p.id.clone().unwrap_or_else(|| format!("{driver}-default"));
            let managed = id.starts_with("codex-chatgpt-");
            let label = p.label.as_deref().unwrap_or(&id);
            let mut controls = row()
                .child(Text::new(a, format!("{} · {}", title(driver), safe(label))).medium(true))
                .child(
                    Text::new(
                        a,
                        protocol::cli_status(
                            &json!({"installed":p.installed,"authenticated":p.authenticated}),
                        ),
                    )
                    .role(TextRole::Caption)
                    .muted(true),
                );
            let button = |name: &'static str| {
                Button::new(a, SharedString::from(format!("cli-{idx}-{name}")), name)
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
            };
            let check = id.clone();
            controls =
                controls.child(button("Check").on_click(cx.listener(move |app, _, w, cx| {
                    app.cli_action(check.clone(), Action::Check, w, cx)
                })));
            if !managed {
                let current = p.clone();
                controls = controls.child(button("Configure").on_click(
                    cx.listener(move |app, _, w, cx| app.edit_cli(driver, Some(&current), w, cx)),
                ));
                if !p.installed && driver != "acp" && id == format!("{driver}-default") {
                    controls = controls.child(button("Install").on_click(cx.listener(
                        move |app, _, w, cx| app.cli_action(driver.into(), Action::Install, w, cx),
                    )));
                }
                if matches!(driver, "antigravity" | "codex") && p.installed {
                    let login = id.clone();
                    controls = controls.child(
                        button("Sign in")
                            .disabled(self.cli_login.is_some())
                            .on_click(cx.listener(move |app, _, w, cx| {
                                app.cli_action(login.clone(), Action::Login, w, cx)
                            })),
                    );
                }
            }
            card = card.child(controls.child(button("Start").on_click(
                cx.listener(move |app, _, w, cx| app.start_cli_run(driver, &id, false, w, cx)),
            )));
        }
        card.into_any_element()
    }

    fn cli_action(
        &mut self,
        id: String,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let generation = self.generation;
        let client = self.client.clone();
        let login = matches!(action, Action::Login);
        let save = matches!(action, Action::Save(_));
        let cancel = matches!(action, Action::Cancel);
        if login {
            if self.cli_login.is_some() {
                return;
            }
            self.cli_login = Some((id.clone(), json!({})));
        }
        if cancel {
            self.cli_poll = None;
            self.cli_login = None;
        }
        self.status_banner = Some(format!("{id} · Contacting server…"));
        cx.notify();
        let target = id.clone();
        let task = self.runtime.spawn(async move {
            match action {
                Action::Check => client.probe_harness(&target).await,
                Action::Save(body) => client.configure_harness(body).await,
                Action::Install => client.install_harness(&target).await,
                Action::Login => client.login_harness(&target).await,
                Action::Cancel => client
                    .cancel_harness_login(&target)
                    .await
                    .map(|()| Value::Null),
            }
        });
        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                if generation != app.generation || (login && !app.cli_pending(&id)) {
                    return;
                }
                match result {
                    Ok(Ok(v)) if login => {
                        if app.login_result(&id, v, w, cx) {
                            app.watch_cli_login(id, w, cx);
                        }
                        return;
                    }
                    Ok(Ok(v)) => {
                        if save {
                            app.cli_setup = None;
                        }
                        app.status_banner = Some(if cancel {
                            "Sign-in cancelled.".into()
                        } else {
                            let status = protocol::cli_status(&v);
                            let detail = safe(v["detail"].as_str().unwrap_or(""));
                            format!("{id} · {status} {detail}")
                        });
                        app.load_agents_view_data(AgentsView::Harness, w, cx);
                    }
                    error => {
                        if login {
                            app.cli_login = None;
                        }
                        app.status_banner = Some(match error {
                            Ok(Err(e)) => safe(&format!("Agent action failed: {e}")),
                            _ => "Agent action stopped.".into(),
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn cli_pending(&self, id: &str) -> bool {
        self.cli_login.as_ref().is_some_and(|(key, _)| key == id)
    }

    fn login_result(&mut self, id: &str, v: Value, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let pending = v["state"] == "pending";
        if pending {
            self.cli_login = Some((id.to_owned(), v));
            self.status_banner = Some(format!("{id} · Complete sign-in with the provider."));
        } else {
            self.cli_poll = None;
            self.cli_login = None;
            if v["state"] == "complete" {
                self.cli_action(id.into(), Action::Check, w, cx);
            } else {
                self.status_banner = Some(safe(&format!(
                    "{id} · Sign-in failed: {}",
                    v["detail"].as_str().unwrap_or("Unknown result")
                )));
            }
        }
        cx.notify();
        pending
    }

    fn watch_cli_login(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let generation = self.generation;
        let client = self.client.clone();
        let target = id.clone();
        let (tx, mut rx) = tokio::sync::mpsc::channel(1);
        let task = self.runtime.spawn(async move {
            for _ in 0..300 {
                tokio::time::sleep(Duration::from_secs(2)).await;
                let result = client.harness_login_status(&target).await;
                let pending = result.as_ref().is_ok_and(|v| v["state"] == "pending");
                if tx.send(result).await.is_err() || !pending {
                    return;
                }
            }
        });
        self.cli_poll = Some(AbortOnDrop(task.abort_handle()));
        cx.spawn_in(window, async move |owner, cx| {
            loop {
                let result = rx.recv().await;
                if !owner
                    .update_in(cx, |app, w, cx| {
                        if generation != app.generation || !app.cli_pending(&id) {
                            return false;
                        }
                        if let Some(Ok(v)) = result {
                            return app.login_result(&id, v, w, cx);
                        }
                        app.cli_poll = None;
                        app.cli_login = None;
                        app.status_banner = Some(
                            "Sign-in status unavailable. Check the agent to verify access.".into(),
                        );
                        cx.notify();
                        false
                    })
                    .unwrap_or(false)
                {
                    break;
                }
            }
        })
        .detach();
    }

    pub(crate) fn start_cli_run(
        &mut self,
        driver: &'static str,
        id: &str,
        advanced: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = self.active_directory(cx);
        let model = self.harness_model_input.read(cx).value();
        let mut body =
            protocol::cli_run(driver, id, &dir, if advanced { model.as_ref() } else { "" });
        let mcp = advanced
            && matches!(driver, "acp" | "antigravity")
            && self.harness_control.workspace == dir;
        if advanced {
            body["permissionMode"] = json!(self.harness_perm_mode);
        }
        if mcp {
            body["mcpServers"] = json!(&self.harness_control.selected);
        }
        let client = self.client.clone();
        let generation = self.generation;
        let task = self
            .runtime
            .spawn(async move { client.open_harness_run(body).await });
        self.status_banner = Some(format!("Starting {id}…"));
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                if generation != app.generation || dir != app.active_directory(cx) {
                    return;
                }
                match result {
                    Ok(Ok(run)) => {
                        if let Some(id) = run["id"].as_str() {
                            if mcp {
                                app.harness_control.selected.clear();
                            }
                            app.settings_modal_open = false;
                            app.browser_tabs.leave();
                            app.page = Page::Harnesses;
                            app.agents_view = AgentsView::Harness;
                            app.status_banner = None;
                            app.inspect_harness_run_action(id.into(), w, cx);
                        } else {
                            app.status_banner = Some("Missing agent session ID.".into());
                        }
                    }
                    Ok(Err(e)) => {
                        app.status_banner = Some(safe(&format!("Cannot start agent: {e}")))
                    }
                    Err(_) => app.status_banner = Some("Agent request stopped.".into()),
                }
                app.load_agents_view_data(AgentsView::Harness, w, cx);
                cx.notify();
            });
        })
        .detach();
    }
}
