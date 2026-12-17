//! Requests for Usage reporting are owned by the current server and page.
use crate::{
    app::RedcodeDesktop,
    usage_reporting::{self, Snapshot},
};
use reddb_design_system_gpui::gpui::{Context, Window};
use serde_json::Value;

pub(crate) enum Request {
    Load,
    Save(Value),
    Flush,
    Retry(String, bool),
}

impl RedcodeDesktop {
    pub(crate) fn reset_reporting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reporting_request = self.reporting_request.wrapping_add(1);
        self.reporting_busy = false;
        self.reporting_message = None;
        self.usage_reporter = None;
        self.usage_enabled_draft = false;
        self.usage_transport = "webhook";
        self.usage_url_input
            .update(cx, |f, cx| f.set_value("", window, cx));
        self.usage_queue_input.update(cx, |f, cx| {
            f.set_value(usage_reporting::DEFAULT_QUEUE, window, cx)
        });
        self.usage_secret_input
            .update(cx, |f, cx| f.set_value("", window, cx));
    }

    pub(crate) fn report_action(
        &mut self,
        request: Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.reporting_busy {
            return;
        }
        let snapshot = self.usage_reporter.as_ref();
        match &request {
            Request::Load => {}
            Request::Save(_) if snapshot.is_some() => {}
            Request::Flush if snapshot.is_some_and(|s| s.enabled) => {}
            Request::Retry(id, current)
                if snapshot.is_some_and(|s| {
                    (!current || s.enabled)
                        && s.deliveries.iter().any(|d| d.id == *id && d.retryable())
                }) => {}
            _ => return,
        }
        self.reporting_request = self.reporting_request.wrapping_add(1);
        let seq = self.reporting_request;
        self.reporting_busy = true;
        self.reporting_message = None;
        let generation = self.generation;
        let client = self.client.clone();
        let hydrate = matches!(request, Request::Load | Request::Save(_));
        let loading = matches!(request, Request::Load);
        let task = self.runtime.spawn(async move {
            let result = match request {
                Request::Load => client.usage_reporter_snapshot().await,
                Request::Save(body) => client.configure_usage_reporter(body).await,
                Request::Flush => client.flush_usage_reporter_snapshot().await,
                Request::Retry(id, current) => client.retry_usage_delivery(&id, current).await,
            };
            result.ok().as_ref().and_then(Snapshot::read)
        });
        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await.ok().flatten();
            let _ = owner.update_in(cx, |app, w, cx| {
                if app.generation != generation || seq != app.reporting_request {
                    return;
                }
                app.reporting_busy = false;
                if let Some(snapshot) = result {
                    if hydrate {
                        app.usage_enabled_draft = snapshot.enabled;
                        app.usage_transport = snapshot.transport;
                        app.usage_url_input
                            .update(cx, |f, cx| f.set_value(snapshot.url.clone(), w, cx));
                        app.usage_queue_input
                            .update(cx, |f, cx| f.set_value(snapshot.queue.clone(), w, cx));
                        app.usage_secret_input
                            .update(cx, |f, cx| f.set_value("", w, cx));
                    }
                    app.usage_reporter = Some(snapshot);
                    app.reporting_message = (!loading).then_some("Reporting updated.");
                } else {
                    app.reporting_message = Some(if loading {
                        "Usage reporting is unavailable on this server. Try refreshing."
                    } else {
                        "The server did not confirm this change. Check the settings and try again."
                    });
                }
                cx.notify()
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn save_usage_reporter_config(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let payload = usage_reporting::configuration(
            self.usage_enabled_draft,
            self.usage_transport,
            &self.usage_url_input.read(cx).value(),
            &self.usage_queue_input.read(cx).value(),
            &self.usage_secret_input.read(cx).value(),
        );
        match payload {
            Ok(body) => self.report_action(Request::Save(body), window, cx),
            Err(message) => {
                self.reporting_message = Some(message);
                cx.notify();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{state::SettingsSection, tests_headless::open_headless_desktop_at};
    use redcode_client::{Endpoint, RedcodeClient};
    use reddb_design_system_gpui::gpui::test::TestWindowExt as _;
    use std::time::{Duration, Instant};

    #[test]
    #[ignore = "requires the isolated reporting-smoke.ts relay"]
    fn settings_server_round_trip() {
        let url = std::env::var("REDCODE_TEST_REPORTING_URL").unwrap();
        assert!(
            url.strip_prefix("http://127.0.0.1:")
                .is_some_and(|p| p.parse::<u16>().is_ok())
        );
        let client = RedcodeClient::new(Endpoint::new(
            url,
            Some(std::env::var("REDCODE_SERVER_PASSWORD").unwrap()),
        ));
        let (mut app, handle, entity) = open_headless_desktop_at(1067., 735.);
        macro_rules! settle {
            () => {{
                let until = Instant::now() + Duration::from_secs(20);
                loop {
                    app.run_until_parked();
                    if app.update(|cx| {
                        !entity.read(cx).reporting_busy && !entity.read(cx).host_tools.busy
                    }) {
                        break;
                    }
                    assert!(Instant::now() < until);
                    std::thread::sleep(Duration::from_millis(20));
                }
            }};
        }
        app.update_window(handle, |_, w, cx| {
            entity.update(cx, |d, cx| {
                d.client = client;
                d.detached = true;
                d.goal_dialog_open = false;
                d.settings_modal_open = true;
                d.select_settings_section(SettingsSection::Reporting, w, cx);
            });
        })
        .unwrap();
        settle!();
        app.update_window(handle, |_, w, cx| {
            entity.update(cx, |d, cx| {
                assert_eq!(
                    d.usage_queue_input.read(cx).value().as_str(),
                    "usage_events"
                );
                assert_eq!(d.usage_reporter.as_ref().unwrap().dead, 1);
                d.usage_url_input.update(cx, |input, cx| {
                    input.set_value("https://metrics.example.test/events", w, cx)
                });
                d.usage_secret_input
                    .update(cx, |input, cx| input.set_value("fixture-signature", w, cx));
            });
            w.render_frame(cx);
            w.click("set-rep-en-draft", cx);
            w.render_frame(cx);
            assert!(entity.read(cx).usage_enabled_draft);
            w.click("set-rep-save", cx);
        })
        .unwrap();
        settle!();
        app.update_window(handle, |_, w, cx| {
            assert!(
                !entity
                    .read(cx)
                    .usage_secret_input
                    .read(cx)
                    .value()
                    .is_empty()
            );
            assert!(
                entity
                    .read(cx)
                    .reporting_message
                    .unwrap()
                    .contains("did not confirm")
            );
            w.render_frame(cx);
            w.click("set-rep-save", cx);
        })
        .unwrap();
        settle!();
        app.update_window(handle, |_, w, cx| {
            entity.update(cx, |d, cx| {
                assert!(d.usage_secret_input.read(cx).value().is_empty());
                assert!(d.usage_reporter.as_ref().unwrap().configured);
                d.select_settings_section(SettingsSection::General, w, cx);
                assert!(d.usage_url_input.read(cx).value().is_empty());
                d.select_settings_section(SettingsSection::Reporting, w, cx);
            });
        })
        .unwrap();
        settle!();
        for key in [
            "set-rep-save",
            "set-rep-flush",
            "rep-retry-false-1",
            "rep-retry-true-1",
        ] {
            app.update_window(handle, |_, w, cx| {
                let d = entity.read(cx);
                assert_eq!(
                    d.usage_url_input.read(cx).value().as_str(),
                    "https://metrics.example.test/events"
                );
                assert!(d.usage_secret_input.read(cx).value().is_empty());
                assert!(d.usage_enabled_draft);
                w.render_frame(cx);
                assert!(w.try_find("rep-retry-false-0").is_none());
                assert!(w.try_find("rep-retry-true-2").is_none());
                if key.starts_with("rep-retry-") && !w.find(key).visible() {
                    use reddb_design_system_gpui::gpui::{ScrollDelta, point, px};
                    w.scroll(
                        "set-rep-flush",
                        ScrollDelta::Pixels(point(px(0.), px(-640.))),
                        cx,
                    );
                    w.render_frame(cx);
                }
                w.click(key, cx);
            })
            .unwrap();
            settle!();
        }
        app.update_window(handle, |_, w, cx| {
            entity.update(cx, |d, cx| {
                d.select_settings_section(SettingsSection::AgentTools, w, cx)
            });
        })
        .unwrap();
        settle!();
        for key in [
            "host-rift-toggle",
            "host-rift-probe",
            "host-rift-toggle",
            "host-tools-refresh",
        ] {
            app.update_window(handle, |_, w, cx| {
                w.render_frame(cx);
                assert!(w.try_find("host-terminal-control-install").is_none());
                assert_eq!(entity.read(cx).host_tools.host, "Fixture host");
                w.click(key, cx);
            })
            .unwrap();
            settle!();
        }
        app.update(|cx| assert!(!entity.read(cx).host_tools.items[0].enabled));
    }
}
