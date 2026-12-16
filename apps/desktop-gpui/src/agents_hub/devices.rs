//! GPUI adapter to the same service contracts used in the Rune command center.
use super::*;
use redcode_client::{
    RedcodeClient,
    computer_use::{self, Binding, Device, Filter, Operation},
};
use reddb_design_system_gpui::{
    app::ApprovalPrompt,
    base::{Alert, ExpandableToolbar, ToolbarAction, ToolbarDirection, ToolbarMode},
    data::DashboardFilters,
};

#[derive(Clone, PartialEq)]
enum Command {
    Refresh,
    Change(Device, Operation),
    Revoke(Binding),
}
enum ResultView {
    Host(Device),
    Run(String),
}
#[derive(Default)]
pub(crate) struct Panel {
    generation: u64,
    revision: u64,
    opened: bool,
    busy: bool,
    host: Option<Device>,
    message: Option<String>,
    confirm: Option<Command>,
    timeline: Option<(String, DashboardFilters<Filter>)>,
    live: Option<Value>,
    offline: bool,
    serial: u64,
    watching: bool,
    pending: Option<tokio::task::AbortHandle>,
}

impl Panel {
    fn stop(&mut self) {
        self.serial += 1;
        self.watching = false;
        self.offline = false;
        self.live = None;
        if let Some(task) = self.pending.take() {
            task.abort();
        }
    }
}
async fn execute(client: RedcodeClient, command: Command) -> Result<ResultView, &'static str> {
    match command {
        Command::Refresh => {}
        Command::Change(host, op) => {
            let response = client.computer_use_action(&host, &op).await?;
            if matches!(op, Operation::Launch(_, _)) {
                let grant = Binding::read(&response)
                    .filter(|v| v.host == host.host)
                    .ok_or("Run binding unconfirmed. Check all runs.")?;
                return Ok(ResultView::Run(grant.run));
            }
        }
        Command::Revoke(grant) => {
            client.revoke_computer_use(&grant).await?;
            return Ok(ResultView::Run(grant.run));
        }
    }
    let snapshot = client
        .list_agent_tools()
        .await
        .map_err(|_| "Device discovery unavailable. Check server access.")?;
    Device::read(&snapshot)
        .map(ResultView::Host)
        .ok_or("Computer Use is unavailable on this service.")
}

impl RedcodeDesktop {
    fn toggle_activity(&mut self, id: String, cx: &mut Context<Self>) {
        let panel = &mut self.harness_control.devices;
        panel.stop();
        let closing = panel
            .timeline
            .as_ref()
            .is_some_and(|(current, _)| *current == id);
        panel.generation = self.generation;
        panel.timeline = (!closing).then(|| (id, DashboardFilters::new(Filter::All)));
        cx.notify();
    }

    /// One cancellable long poll per visible timeline. Switching tabs invalidates late replies.
    pub(crate) fn sync_tool_watch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::state::Page;
        let panel = &mut self.harness_control.devices;
        let Some((scope, _)) = &panel.timeline else {
            return;
        };
        if !matches!(self.page, Page::Harnesses | Page::Workers)
            || self.agents_view != AgentsView::Harness
            || self.browser_tabs.current().is_some()
            || (!scope.is_empty()
                && !self
                    .harness_inspected_run
                    .as_ref()
                    .is_some_and(|(id, _)| id == scope))
        {
            if panel.watching {
                panel.stop();
            }
            return;
        }
        if panel.watching {
            return;
        }
        let run = (!scope.is_empty()).then(|| scope.clone());
        panel.watching = true;
        let serial = panel.serial;
        let generation = self.generation;
        cx.spawn_in(window, async move |owner, cx| {
            let mut cursor = String::new();
            loop {
                let Some(path) = computer_use::watch_path(run.as_deref(), &cursor) else {
                    break;
                };
                let Ok(Some(task)) = owner.update_in(cx, |app, _, _| {
                    let panel = &mut app.harness_control.devices;
                    if app.generation != generation || panel.serial != serial || !panel.watching {
                        return None;
                    }
                    let client = app.client.clone();
                    let task = app
                        .runtime
                        .spawn(async move { client.tool_activity(&path).await });
                    panel.pending = Some(task.abort_handle());
                    Some(task)
                }) else {
                    break;
                };
                let result = task.await.ok().and_then(Result::ok);
                let revision = result
                    .as_ref()
                    .and_then(|v| computer_use::revision(v, run.as_deref()))
                    .map(str::to_owned);
                let offline = revision.is_none();
                if offline || revision.as_deref() != Some(cursor.as_str()) {
                    cursor = revision.unwrap_or_default();
                    if owner
                        .update_in(cx, |app, _, cx| {
                            let panel = &mut app.harness_control.devices;
                            if app.generation != generation
                                || panel.serial != serial
                                || !panel.watching
                            {
                                return false;
                            }
                            panel.offline = offline;
                            panel.live = if offline { None } else { result };
                            cx.notify();
                            true
                        })
                        .ok()
                        != Some(true)
                    {
                        break;
                    }
                }
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(if offline {
                        4000
                    } else {
                        120
                    }))
                    .await;
            }
        })
        .detach();
    }

    fn device_command(
        &mut self,
        cmd: Command,
        confirmed: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let generation = self.generation;
        let directory = self.active_directory(cx);
        let panel = &mut self.harness_control.devices;
        if panel.generation != generation {
            *panel = Panel {
                generation,
                ..Default::default()
            };
            if !matches!(cmd, Command::Refresh | Command::Revoke(_) if !confirmed) {
                cx.notify();
                return;
            }
        }
        if panel.busy {
            return;
        }
        if let Command::Change(_, Operation::Launch(_, dir)) = &cmd
            && dir != &directory
        {
            panel.message = Some("Project changed. Refresh and review again.".into());
            panel.confirm = None;
            cx.notify();
            return;
        }
        if let Command::Revoke(grant) = &cmd
            && self
                .harness_inspected_run
                .as_ref()
                .and_then(|(_, v)| Binding::read(&v["run"]))
                .as_ref()
                != Some(grant)
        {
            panel.message = Some("Run changed. Refresh and review again.".into());
            panel.confirm = None;
            cx.notify();
            return;
        }
        panel.opened = true;
        panel.message = None;
        panel.confirm = None;
        if !confirmed
            && !matches!(
                &cmd,
                Command::Refresh | Command::Change(_, Operation::Diagnose)
            )
        {
            panel.confirm = Some(cmd);
            cx.notify();
            return;
        }
        panel.busy = true;
        panel.revision += 1;
        let revision = panel.revision;
        let task = self.runtime.spawn(execute(self.client.clone(), cmd));
        cx.spawn_in(w, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                let state = &mut app.harness_control.devices;
                if app.generation != generation || state.revision != revision {
                    return;
                }
                state.busy = false;
                match result {
                    Ok(Ok(ResultView::Host(host))) => state.host = Some(host),
                    Ok(Ok(ResultView::Run(id))) => {
                        app.inspect_harness_run_action(id, w, cx);
                        app.load_agents_view_data(AgentsView::Harness, w, cx);
                    }
                    other => {
                        state.host = None;
                        state.message = Some(
                            match other {
                                Ok(Err(msg)) => msg,
                                _ => "The host connection ended.",
                            }
                            .to_string(),
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn render_device_center(
        &self,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = &self.harness_control.devices;
        let open = state.opened && state.generation == self.generation;
        let gap = a.spatial().gap_sm();
        let actions = vec![
            ToolbarAction::new(
                "device-refresh",
                "Refresh devices",
                RcIcon::Refresh.render(px(15.)),
                cx.listener(|app, _, w, cx| app.device_command(Command::Refresh, false, w, cx)),
            ),
            ToolbarAction::new(
                "device-browser",
                "New browser tab",
                RcIcon::Globe.render(px(15.)),
                cx.listener(|app, _, _, cx| {
                    app.new_browser_tab(None, cx);
                }),
            ),
        ];
        let mut panel = div().w_full().flex().flex_col().gap(gap).child(
            div()
                .flex()
                .items_center()
                .gap(gap)
                .child(
                    Button::new(
                        a,
                        "device-toggle",
                        if open {
                            "Hide Computer Use"
                        } else {
                            "Computer Use"
                        },
                    )
                    .size(ControlSize::Sm)
                    .variant(ButtonVariant::Secondary)
                    .on_click(cx.listener(move |app, _, w, cx| {
                        if open {
                            let state = &mut app.harness_control.devices;
                            state.opened = false;
                            state.confirm = None;
                            cx.notify();
                        } else {
                            app.device_command(Command::Refresh, false, w, cx);
                        }
                    })),
                )
                .child(
                    ExpandableToolbar::new(a, "device-tools", "Host actions", actions)
                        .trigger_icon(RcIcon::MoreHorizontal.render(px(15.)))
                        .mode(ToolbarMode::Push)
                        .direction(ToolbarDirection::Right),
                ),
        );
        if open && let Some(command) = state.confirm.clone() {
            let (title, message) = match &command {
                Command::Change(host, op) => (op.approval_title(), host.confirm(op)),
                Command::Revoke(grant) => (computer_use::REVOKE_TITLE, grant.confirm()),
                Command::Refresh => unreachable!("Refresh does not require confirmation"),
            };
            return panel
                .child(
                    ApprovalPrompt::new(a, "device-approval", title, message)
                        .on_deny(cx.listener(|app, _, _, cx| {
                            app.harness_control.devices.confirm = None;
                            cx.notify();
                        }))
                        .on_approve(cx.listener(move |app, _, w, cx| {
                            if app.harness_control.devices.confirm.as_ref() == Some(&command) {
                                app.device_command(command.clone(), true, w, cx);
                            }
                        })),
                )
                .into_any_element();
        }
        if open && let Some(msg) = &state.message {
            panel = panel.child(
                Alert::new(a, "device-error", msg.clone())
                    .title("Computer Use")
                    .tone(Tone::Danger),
            );
        }
        panel = panel.child(self.render_tool_events("", &Value::Null, a, cx));
        if !open {
            return panel.into_any_element();
        }
        if state.busy {
            return panel
                .child(Text::new(a, "Contacting host…"))
                .into_any_element();
        }
        if let Some(device) = &state.host {
            let mut controls = div().flex().flex_wrap().gap(gap);
            for (i, op) in device
                .operations(&self.active_directory(cx))
                .into_iter()
                .enumerate()
            {
                let cmd = Command::Change(device.clone(), op.clone());
                controls = controls.child(
                    Button::new(a, ("computer-use", i), op.title())
                        .variant(ButtonVariant::Secondary)
                        .size(ControlSize::Sm)
                        .on_click(cx.listener(move |app, _, w, cx| {
                            app.device_command(cmd.clone(), false, w, cx)
                        })),
                );
            }
            let card = Card::new(a)
                .child(Text::new(a, device.summary()))
                .when(!device.diagnosis.is_empty(), |c| {
                    c.child(Text::new(a, device.diagnosis.clone()).role(TextRole::Caption))
                })
                .child(Text::new(a, "Host settings apply to this service. Grant access separately for each new run.").role(TextRole::Caption))
                .child(controls);
            panel = panel.child(card);
        }
        panel.into_any_element()
    }

    pub(super) fn render_tool_events(
        &self,
        run: &str,
        data: &Value,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let gap = a.spatial().gap_sm();
        let state = &self.harness_control.devices;
        let selected = state
            .timeline
            .as_ref()
            .filter(|(id, _)| id == run)
            .map(|(_, f)| *f.applied());
        let id = run.to_owned();
        let mut bar = div().flex().flex_wrap().gap(gap).child(
            Button::new(
                a,
                if id.is_empty() {
                    "all-tool-timeline"
                } else {
                    "tool-timeline"
                },
                if id.is_empty() {
                    if selected.is_some() {
                        "Hide live activity"
                    } else {
                        "Live activity"
                    }
                } else if selected.is_some() {
                    "Hide tool activity"
                } else {
                    "Tool activity"
                },
            )
            .size(ControlSize::Sm)
            .on_click(cx.listener(move |app, _, _, cx| {
                app.toggle_activity(id.clone(), cx);
            })),
        );
        if let Some(binding) = Binding::read(&data["run"]) {
            bar = bar
                .child(Text::new(a, format!("Computer Use · {}", binding.host)))
                .child(
                    Button::new(a, "grant-revoke", "Revoke Computer Use")
                        .size(ControlSize::Sm)
                        .on_click(cx.listener(move |app, _, w, cx| {
                            app.device_command(Command::Revoke(binding.clone()), false, w, cx)
                        })),
                );
        }
        let Some(filter) = selected else {
            return bar.into_any_element();
        };
        for (i, (f, name)) in Filter::ITEMS.into_iter().enumerate() {
            bar = bar.child(
                Button::new(a, ("tool-filter", i), name)
                    .size(ControlSize::Sm)
                    .variant(if f == filter {
                        ButtonVariant::Secondary
                    } else {
                        ButtonVariant::Ghost
                    })
                    .on_click(cx.listener(move |app, _, _, cx| {
                        if let Some((_, filters)) = &mut app.harness_control.devices.timeline {
                            filters.edit(f);
                            filters.apply();
                        }
                        cx.notify();
                    })),
            );
        }
        let Some(live) = state.live.as_ref() else {
            if state.offline {
                return div()
                    .flex()
                    .flex_col()
                    .gap(gap)
                    .child(bar)
                    .child(
                        Alert::new(a, "activity-offline", computer_use::OFFLINE_HINT)
                            .title("Activity offline")
                            .tone(Tone::Warning),
                    )
                    .child(
                        Button::new(a, "activity-retry", "Retry now")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, _, cx| {
                                let panel = &mut app.harness_control.devices;
                                if panel.offline {
                                    panel.stop();
                                    cx.notify();
                                }
                            })),
                    )
                    .into_any_element();
            }
            return bar
                .child(Text::new(a, "Connecting to tool activity…").role(TextRole::Caption))
                .into_any_element();
        };
        let rows = computer_use::timeline(live, filter);
        let running = rows
            .iter()
            .filter(|event| event.status == "Running")
            .count();
        bar = bar.child(
            Text::new(
                a,
                format!("Live · {} shown · {running} running", rows.len()),
            )
            .role(TextRole::Caption),
        );
        let col = div().flex().flex_col().gap(gap).child(bar);
        if rows.is_empty() {
            return col
                .child(Text::new(a, "No matching tool calls."))
                .into_any_element();
        }
        let events = rows.into_iter().map(|e| {
            let tone = match e.status {
                "Running" => Tone::Info,
                "Completed" => Tone::Success,
                "Failed" => Tone::Danger,
                _ => Tone::Warning,
            };
            let meta = e.metadata(run.is_empty());
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(gap)
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(gap)
                        .child(Text::new(a, e.title).role(TextRole::Body).medium(true))
                        .child(StatusIndicator::new(a, e.status).tone(tone)),
                )
                .child(Text::new(a, meta).role(TextRole::Caption).muted(true))
        });
        col.child(
            Card::new(a).child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(a.spatial().gap_md())
                    .children(events),
            ),
        )
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AgentsView, Binding, Command, DashboardFilters, Device, Filter, Panel, computer_use,
    };

    #[test]
    fn live_activity_replaces_running_state_and_stops_when_leaving_the_center() {
        use crate::state::Page;
        use reddb_design_system_gpui::gpui::test::TestWindowExt as _;
        use serde_json::json;
        use std::io::{BufRead, BufReader, Write};
        use std::time::{Duration, Instant};

        let (mut app, window, entity) = crate::tests_headless::open_headless_desktop();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = redcode_client::Endpoint::new(
            format!("http://{}", listener.local_addr().unwrap()),
            None,
        );
        let server = std::thread::spawn(move || {
            for (revision, status) in [("a", "running"), ("b", "succeeded")] {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut input = BufReader::new(&socket);
                let mut line = String::new();
                input.read_line(&mut line).unwrap();
                let cursor = if revision == "a" {
                    String::new()
                } else {
                    "a".repeat(64)
                };
                assert!(
                    line.starts_with(&format!("GET /api/harness/tool-activity?cursor={cursor} "))
                );
                loop {
                    line.clear();
                    assert!(input.read_line(&mut line).unwrap() > 0);
                    if line.trim().is_empty() {
                        break;
                    }
                }
                let body = json!({"cursor":revision.repeat(64),"events":[{
                    "runID":"worker","driver":"codex","cursor":13,
                    "tool":{"id":"call","name":"computer_use_observe","status":status}
                }]})
                .to_string();
                write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
            }
        });
        app.update_window(window, |_, w, cx| {
            entity.update(cx, |desktop, cx| {
                desktop.client = redcode_client::RedcodeClient::new(endpoint);
                desktop.page = Page::Harnesses;
                desktop.agents_view = AgentsView::Harness;
                desktop.toggle_activity(String::new(), cx);
                desktop.sync_tool_watch(w, cx);
            });
            w.render_frame(cx);
        })
        .unwrap();
        for status in ["running", "succeeded"] {
            let deadline = Instant::now() + Duration::from_secs(12);
            loop {
                app.run_until_parked();
                if app.update(|cx| {
                    entity
                        .read(cx)
                        .harness_control
                        .devices
                        .live
                        .as_ref()
                        .is_some_and(|live| live["events"][0]["tool"]["status"] == status)
                }) {
                    break;
                }
                assert!(Instant::now() < deadline, "Timed out waiting for {status}");
                std::thread::sleep(Duration::from_millis(5));
            }
            app.update_window(window, |_, w, cx| w.render_frame(cx))
                .unwrap();
            if status == "running" {
                app.advance_clock(Duration::from_millis(180));
            }
        }
        server.join().unwrap();
        app.update_window(window, |_, w, cx| {
            entity.update(cx, |desktop, cx| {
                desktop.page = Page::Home;
                desktop.sync_tool_watch(w, cx);
                assert!(!desktop.harness_control.devices.watching);
                assert!(desktop.harness_control.devices.live.is_none());
            });
        })
        .unwrap();
    }

    #[test]
    fn computer_use_consent_and_monitor_frames_do_not_start_a_run() {
        use crate::app::ResourceSample;
        use crate::state::Page;
        use reddb_design_system_gpui::gpui::test::TestWindowExt as _;
        use serde_json::json;
        let (mut app, window, entity) = crate::tests_headless::open_headless_desktop();
        let host = Device::read(&json!({
            "host": {"name": "fixture", "platform": "win32"},
            "tools": [{
                "id": "computer-use", "installed": true, "supported": true,
                "command": ["fixture"], "settings": {"enabled": true}
            }]
        }))
        .unwrap();
        let run = json!({
            "id": "worker", "driver": "codex", "directory": "D:/example", "state": "ready",
            "computerUse": {"hostID": "fixture", "capabilityID": computer_use::CAPABILITY}
        });
        let binding = Binding::read(&run).unwrap();
        let snapshot = json!({"providers": [], "runs": [run], "activity": []});
        let detail = json!({
            "run": run, "requests": [], "tasks": [],
            "events": [{
                "cursor": 1,
                "tool": {"id": "test", "name": "computer_use_observe", "status": "running"}
            }]
        });
        app.update_window(window, |_, w, cx| {
            entity.update(cx, |desktop, cx| {
                desktop.page = Page::Harnesses;
                desktop.agents_view = AgentsView::Harness;
                desktop.harnesses = Some(serde_json::from_value(snapshot).unwrap());
                desktop.harness_inspected_run = Some((binding.run.clone(), detail));
                desktop.harness_control.devices = Panel {
                    generation: desktop.generation,
                    opened: true,
                    host: Some(host),
                    offline: true,
                    timeline: Some((binding.run.clone(), DashboardFilters::new(Filter::Active))),
                    ..Default::default()
                };
                cx.notify();
            });
            w.render_frame(cx);
            entity.update(cx, |desktop, cx| {
                desktop.device_command(Command::Revoke(binding.clone()), false, w, cx);
                let panel = &desktop.harness_control.devices;
                let Some(Command::Revoke(value)) = &panel.confirm else {
                    panic!("Expected a revocation prompt");
                };
                assert!(value == &binding);
                assert!(!panel.busy);
            });
            w.render_frame(cx);
            entity.update(cx, |desktop, cx| {
                desktop.harness_inspected_run = None;
                desktop.device_command(Command::Revoke(binding), true, w, cx);
                let panel = &desktop.harness_control.devices;
                assert!(panel.confirm.is_none() && !panel.busy);
                let expected = "Run changed. Refresh and review again.";
                assert_eq!(panel.message.as_deref(), Some(expected));
                desktop.page = Page::Home;
                desktop.resource_history = (0..4)
                    .map(|i| ResourceSample {
                        ts_ms: 1_800_000_000_000 + i * 5000,
                        host_mem_gib: Some(6.),
                        server_mem_gib: Some(0.5),
                        cpu_pct: (i != 2).then_some(27.),
                        desktop_mem_mib: 128.,
                    })
                    .collect();
                cx.notify();
            });
            for squares in [false, true] {
                entity.update(cx, |desktop, cx| {
                    desktop.harness_control.monitor_squares = squares;
                    cx.notify();
                });
                w.render_frame(cx);
            }
        })
        .unwrap();
    }
}
