//! The identity of a limit survives a new snapshot and never depends on row order.
use super::*;
use redcode_client::{HarnessDriver, HarnessLimit, HarnessProvider, HarnessSnapshot};

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct LimitTarget {
    driver: HarnessDriver,
    provider: String,
    window: String,
    model: Option<String>,
}

impl LimitTarget {
    fn new(provider: &HarnessProvider, limit: &HarnessLimit) -> Self {
        Self {
            driver: provider.driver,
            provider: provider
                .id
                .as_deref()
                .unwrap_or(provider.driver.as_str())
                .to_owned(),
            window: limit.window.clone(),
            model: limit.model.clone(),
        }
    }
}

struct Reading<'a> {
    provider: &'a HarnessProvider,
    limit: &'a HarnessLimit,
    selected: bool,
}

fn readings<'a>(
    snapshot: Option<&'a HarnessSnapshot>,
    target: Option<&LimitTarget>,
) -> Vec<Reading<'a>> {
    let mut rows = Vec::new();
    for provider in snapshot.into_iter().flat_map(|s| &s.providers) {
        for limit in &provider.limits {
            rows.push(Reading {
                provider,
                limit,
                selected: target.is_some_and(|t| *t == LimitTarget::new(provider, limit)),
            });
        }
    }
    rows.sort_by_key(|row| !row.selected);
    rows
}

fn name(limit: &HarnessLimit) -> String {
    match limit.window.as_str() {
        "five_hour" => "5-hour limit".into(),
        "seven_day" => "Weekly limit".into(),
        "seven_day_opus" => "Weekly Opus limit".into(),
        "seven_day_sonnet" => "Weekly Sonnet limit".into(),
        _ => limit
            .model
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|model| format!("{} limit", sanitize_text(model)))
            .unwrap_or_else(|| "Model limit".into()),
    }
}

fn reset(limit: &HarnessLimit) -> String {
    match limit.resets_at.parse::<jiff::Timestamp>() {
        Ok(time) => format!("Resets {} UTC", time.strftime("%Y-%m-%d %H:%M")),
        Err(_) => "Reset time unavailable".into(),
    }
}

fn meter(a: &Appearance, id: String, limit: &HarnessLimit) -> Meter {
    let tone = if limit.used >= 90.0 {
        Tone::Danger
    } else if limit.used >= 70.0 {
        Tone::Warning
    } else {
        Tone::Info
    };
    Meter::new(
        a,
        SharedString::from(id),
        name(limit),
        limit.used.clamp(0.0, 100.0),
    )
    .tone(tone)
    .format_value(|used| format!("{}% used", used.round()).into())
}

impl RedcodeDesktop {
    fn open_usage_panel(
        &mut self,
        limits: bool,
        target: Option<LimitTarget>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.harness_control.usage_limits = limits;
        self.harness_control.limit_target = target;
        self.select_agents_view(AgentsView::Usage, window, cx);
    }

    pub(super) fn render_limit_link(
        &self,
        a: &Appearance,
        provider: &HarnessProvider,
        limit: &HarnessLimit,
        (index, offset): (usize, usize),
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let target = LimitTarget::new(provider, limit);
        let label = format!(
            "{} · {}% used · {}",
            name(limit),
            limit.used.clamp(0.0, 100.0).round(),
            reset(limit)
        );
        KitButton::new(SharedString::from(format!("open-limit-{index}-{offset}")))
            .ghost()
            .w_full()
            .h_auto()
            .py(a.spatial().gap_sm())
            .accessibility_label(label)
            .on_click(cx.listener(move |app, _, window, cx| {
                app.open_usage_panel(true, Some(target.clone()), window, cx);
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(a.spatial().gap_sm())
                    .child(meter(a, format!("hrn-lim-{index}-{offset}"), limit))
                    .child(
                        Text::new(a, reset(limit))
                            .role(TextRole::Caption)
                            .muted(true),
                    ),
            )
    }

    pub(super) fn render_usage_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut tabs = div().flex().items_center().gap(px(4.));
        for (id, label, limits) in [
            ("usage-overview", "Overview", false),
            ("usage-limits", "Limits", true),
        ] {
            let selected = self.harness_control.usage_limits == limits;
            tabs = tabs.child(
                KitButton::new(id)
                    .ghost()
                    .selected(selected)
                    .toggled(selected)
                    .compact()
                    .on_click(cx.listener(move |app, _, window, cx| {
                        if !selected {
                            app.open_usage_panel(limits, None, window, cx);
                        }
                    }))
                    .child(label),
            );
        }
        tabs
    }

    pub(super) fn render_provider_limits(
        &self,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = a.spatial();
        let control = &self.harness_control;
        let target = control.limit_target.as_ref();
        let rows = readings(self.harnesses.as_ref(), target);
        let mut content = div()
            .max_w(px(960.))
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(self.render_usage_tabs(cx))
            .child(
                PageHeading::new(a, "Provider limits").action(
                    Button::new(
                        a,
                        "refresh-usage-limits",
                        if control.checking_limits {
                            "Refreshing…"
                        } else {
                            "Refresh limits"
                        },
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Sm)
                    .disabled(control.checking_limits)
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.load_agents_view_data(AgentsView::Usage, window, cx);
                        cx.notify();
                    })),
                ),
            );
        let notice = if control.stale {
            if rows.is_empty() {
                "Could not refresh limits."
            } else {
                "Could not refresh limits. Showing the last reported values."
            }
        } else if control.checking_limits {
            ""
        } else if rows.is_empty() {
            "No usage limits reported by this server."
        } else if target.is_some() && !rows.iter().any(|row| row.selected) {
            "The selected limit is no longer reported."
        } else {
            ""
        };
        if !notice.is_empty() {
            content = content.child(Text::new(a, notice).muted(true));
        }
        for (index, row) in rows.iter().enumerate() {
            let provider = row.provider;
            let account = provider
                .label
                .as_deref()
                .or(provider.id.as_deref())
                .unwrap_or(provider.driver.as_str());
            let title = format!(
                "{} · {}",
                harness_driver_label(provider.driver),
                sanitize_text(account)
            );
            content = content.child(
                Card::new(a).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(s.gap_sm())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(s.gap_sm())
                                .child(Text::new(a, title).role(TextRole::Caption).muted(true))
                                .when(row.selected, |header| {
                                    header.child(
                                        Text::new(a, "Selected")
                                            .role(TextRole::Caption)
                                            .medium(true),
                                    )
                                }),
                        )
                        .child(meter(a, format!("usage-limit-{index}"), row.limit))
                        .child(
                            Text::new(a, reset(row.limit))
                                .role(TextRole::Caption)
                                .muted(true),
                        ),
                ),
            );
        }
        content.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{AgentsView, HarnessSnapshot, LimitTarget, name, readings, reset};
    use crate::state::Page;
    use redcode_client::{Endpoint, RedcodeClient};
    use reddb_design_system_gpui::gpui::test::TestWindowExt as _;
    use serde_json::json;
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        time::{Duration, Instant},
    };

    fn sample() -> HarnessSnapshot {
        let providers: Vec<_> = [("home", 40), ("team", 94)].into_iter().map(|(id, used)| {
            json!({
                "id": id, "driver":"claude","label":id,"executable":"claude","installed":true,
                "limits":[
                    {"window":"seven_day", "used":55, "resetsAt":"2030-04-03T15:00:00Z"},
                    {"window":"model","model":"Sonnet","used":used,"resetsAt":"2030-04-01T10:30:00-03:00"},
                    {"window":"model","model":"Opus","used":70,"resetsAt":"bad"}
                ]
            })
        }).collect();
        serde_json::from_value(json!({"providers":providers,"runs":[]})).unwrap()
    }

    #[test]
    fn limit_selection_tracks_provider_and_model_through_refresh() {
        let mut snap = sample();
        let team = &snap.providers[1];
        let target = LimitTarget::new(team, &team.limits[1]);
        snap.providers.reverse();
        snap.providers[0].limits.rotate_right(1);
        let rows = readings(Some(&snap), Some(&target));
        assert_eq!(rows.iter().filter(|r| r.selected).count(), 1);
        assert!(rows[0].selected);
        assert_eq!(rows[0].limit.used, 94.0);
        assert_eq!(name(rows[0].limit), "Sonnet limit");
        assert_eq!(reset(rows[0].limit), "Resets 2030-04-01 13:30 UTC");
        assert_eq!(
            reset(&snap.providers[0].limits[0]),
            "Reset time unavailable"
        );
        snap.providers.remove(0);
        assert!(
            readings(Some(&snap), Some(&target))
                .iter()
                .all(|r| !r.selected)
        );
        assert!(readings(None, Some(&target)).is_empty());
    }

    #[test]
    fn opening_a_limit_preserves_the_period_and_clears_the_target_on_server_change() {
        let (mut app, handle, entity) = crate::tests_headless::open_headless_desktop();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = Endpoint::new(format!("http://{}", listener.local_addr().unwrap()), None);
        let http = std::thread::spawn(move || {
            for status in ["200 OK", "503 Unavailable"] {
                let (mut conn, _) = listener.accept().unwrap();
                conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut lines = BufReader::new(&conn).lines();
                assert!(
                    lines
                        .next()
                        .unwrap()
                        .unwrap()
                        .starts_with("GET /api/harness ")
                );
                for line in lines {
                    if line.unwrap().is_empty() {
                        break;
                    }
                }
                let body = serde_json::to_string(&sample()).unwrap();
                write!(conn, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
            }
        });
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |desktop, cx| {
                desktop.client = RedcodeClient::new(endpoint);
                desktop.page = Page::Harnesses;
                desktop.home_period = "last_30d";
                let snapshot = sample();
                let team = &snapshot.providers[1];
                let target = LimitTarget::new(team, &team.limits[1]);
                desktop.harnesses = Some(snapshot);
                desktop.agents_view = AgentsView::Harness;
                desktop.open_usage_panel(true, Some(target), window, cx);
            });
        })
        .unwrap();
        for pass in 0..2 {
            let deadline = Instant::now() + Duration::from_secs(15);
            loop {
                app.run_until_parked();
                if app.update(|cx| !entity.read(cx).harness_control.checking_limits) {
                    break;
                }
                assert!(Instant::now() < deadline, "usage refresh did not finish");
                std::thread::sleep(Duration::from_millis(3));
            }
            app.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                entity.update(cx, |desktop, cx| {
                    assert_eq!(desktop.agents_view, AgentsView::Usage);
                    assert!(desktop.harness_control.usage_limits);
                    assert_eq!(desktop.home_period, "last_30d");
                    assert_eq!(desktop.harness_control.stale, pass == 1);
                    let rows = readings(
                        desktop.harnesses.as_ref(),
                        desktop.harness_control.limit_target.as_ref(),
                    );
                    assert!(rows[0].selected);
                    assert_eq!(rows[0].limit.used, 94.0);
                    if pass == 0 {
                        desktop.load_agents_view_data(AgentsView::Usage, window, cx);
                    } else {
                        desktop.switch_endpoint(
                            Endpoint::new("http://127.0.0.1:1", None),
                            window,
                            cx,
                        );
                        assert!(desktop.harness_control.limit_target.is_none());
                        assert!(!desktop.harness_control.usage_limits);
                        assert!(desktop.harnesses.is_none());
                    }
                });
            })
            .unwrap();
        }
        http.join().unwrap();
    }
}
