//! Render service observations with the design system's native time-series controls.
use super::*;
use redcode_client::agents_history::Overlay;
use redcode_client::agents_history::{PERIODS, daily, dollars, number, tokens};
use reddb_design_system_gpui::base::Table;
use reddb_design_system_gpui::data::{CountPlacement, MonitorOptions, MonitorView};

impl RedcodeDesktop {
    pub(super) fn history_controls(
        &self,
        a: &Appearance,
        periods: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut row = div().w_full().flex().flex_wrap().gap(a.spatial().gap_sm());
        if periods {
            for (label, days) in PERIODS {
                row = row.child(
                    Button::new(a, SharedString::from(format!("usage-period-{days}")), label)
                        .variant(if days == self.usage_days {
                            ButtonVariant::Primary
                        } else {
                            ButtonVariant::Ghost
                        })
                        .size(ControlSize::Sm)
                        .on_click(cx.listener(move |app, _, window, cx| {
                            if app.usage_days != days {
                                app.usage_history = None;
                                app.usage_page = 0;
                                app.usage_days = days;
                                app.load_agents_view_data(AgentsView::Usage, window, cx);
                                cx.notify();
                            }
                        })),
                );
            }
        }
        let days = self
            .usage_history
            .as_ref()
            .filter(|_| periods)
            .map(daily)
            .unwrap_or_default();
        let mixed = periods
            && !self.agent_ops.split_usage
            && Overlay::new(&days, self.agent_ops.spend_line).is_some();
        for (label, cost) in [("Sessions + tokens", false), ("Sessions + spend", true)] {
            if Overlay::new(&days, cost).is_none() {
                continue;
            }
            row = row.child(
                Button::new(a, SharedString::from(format!("compare-{cost}")), label)
                    .variant(if mixed && self.agent_ops.spend_line == cost {
                        ButtonVariant::Secondary
                    } else {
                        ButtonVariant::Ghost
                    })
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.agent_ops.spend_line = cost;
                        app.agent_ops.split_usage = false;
                        cx.notify();
                    })),
            );
        }
        for (label, squares) in [("Lines", false), ("Squares", true)] {
            row = row.child(
                Button::new(a, SharedString::from(format!("history-{label}")), label)
                    .variant(if !mixed && self.history_squares == squares {
                        ButtonVariant::Secondary
                    } else {
                        ButtonVariant::Ghost
                    })
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.history_squares = squares;
                        if periods {
                            app.agent_ops.split_usage = true;
                        }
                        cx.notify();
                    })),
            );
        }
        row.into_any_element()
    }
    pub(super) fn history_options(&self, unit: &'static str, window: usize) -> MonitorOptions {
        MonitorOptions {
            unit: unit.into(),
            window: Some(window),
            show_time: true,
            view: if self.history_squares {
                MonitorView::Activity
            } else {
                MonitorView::Sparkline
            },
            value_domain: if unit == "%" { Some((0., 100.)) } else { None },
            ..Default::default()
        }
    }
    pub(super) fn usage_details(
        &self,
        a: &Appearance,
        stats: &Value,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        const PAGE: usize = 20;
        let mut rows = stats["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| {
                let model = sanitize_text(m["model"]["id"].as_str()?);
                let provider = m["model"]["providerID"].as_str().map(sanitize_text);
                let name = provider.map_or_else(|| model.clone(), |p| format!("{p} / {model}"));
                Some(vec![
                    SharedString::from(name),
                    "—".into(),
                    number(m["steps"].as_f64()).into(),
                    number(tokens(&m["tokens"])).into(),
                    dollars(m["cost"].as_f64()).into(),
                ])
            })
            .collect::<Vec<_>>();
        rows.extend(daily(stats).into_iter().rev().map(|d| {
            vec![
                d.date.into(),
                number(d.sessions).into(),
                number(d.steps).into(),
                number(d.tokens).into(),
                dollars(d.cost).into(),
            ]
        }));
        let mut list = div().flex().flex_col().gap(a.spatial().gap_sm());
        if rows.is_empty() {
            return list.into_any_element();
        }
        let last = (rows.len() - 1) / PAGE;
        let page = self.usage_page.min(last);
        let mut header = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(a.spatial().gap_sm())
            .child(Eyebrow::new(
                a,
                format!(
                    "Usage details · {}–{} of {}",
                    page * PAGE + 1,
                    ((page + 1) * PAGE).min(rows.len()),
                    rows.len()
                ),
            ));
        for (label, target) in [
            ("Previous", page.checked_sub(1)),
            ("Next", (page < last).then_some(page + 1)),
        ] {
            if let Some(target) = target {
                header = header.child(
                    Button::new(a, SharedString::from(format!("usage-{label}")), label)
                        .size(ControlSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.usage_page = target;
                            cx.notify();
                        })),
                );
            }
        }
        list = list.child(header).child(
            Table::new(
                a,
                ["Model / UTC date", "Sessions", "Steps", "Tokens", "Spend"],
                rows.into_iter().skip(page * PAGE).take(PAGE).collect(),
            )
            .striped(true),
        );
        list.into_any_element()
    }

    pub(super) fn usage_plots(&self, a: &Appearance, stats: &Value) -> AnyElement {
        let days = daily(stats);
        if days.is_empty() {
            return EmptyState::new(
                a,
                "usage-no-history",
                if stats.is_null() {
                    "Waiting for usage data"
                } else {
                    "No daily activity for this period"
                },
            )
            .into_any_element();
        }
        let visible = &days[days.len().saturating_sub(90)..];
        let spend = self.agent_ops.spend_line;
        if !self.agent_ops.split_usage
            && let Some(frame) = Overlay::new(visible, spend)
        {
            let mut counts = std::collections::BTreeMap::new();
            let mut points = vec![];
            for day in visible {
                let Ok(date) = format!("{}T00:00:00Z", day.date).parse::<jiff::Timestamp>() else {
                    continue;
                };
                let stamp = date.as_millisecond();
                if let Some(n) = day.sessions {
                    counts.insert(stamp, n as usize);
                }
                points.push(TimeSeriesPoint::new(
                    stamp,
                    if spend { day.cost } else { day.tokens },
                ));
            }
            let (title, unit, role) = if spend {
                ("Spend", "USD", SeriesRole::Three)
            } else {
                ("Tokens", "tokens", SeriesRole::Two)
            };
            let plot = TimeSeries::new(
                a,
                "usage-comparison",
                "Daily sessions and usage",
                [TimeSeriesDataset::new(title, points).series(role)],
            )
            .size(ChartSize::Medium)
            .interactive(true)
            .format_time(|stamp| {
                jiff::Timestamp::from_millisecond(stamp)
                    .map(|d| d.strftime("%Y-%m-%d").to_string())
                    .unwrap_or_default()
                    .into()
            })
            .monitor(MonitorOptions {
                counts,
                count_label: "Sessions".into(),
                placement: CountPlacement::Overlay,
                view: MonitorView::Inspector,
                show_time: false,
                ..self.history_options(unit, visible.len())
            });
            return div()
                .flex()
                .flex_col()
                .gap(a.spatial().gap_sm())
                .child(
                    Text::new(
                        a,
                        format!("{}    ·    {}", frame.back_label, frame.line_label),
                    )
                    .role(TextRole::Caption),
                )
                .child(plot)
                .child(
                    Text::new(a, frame.range)
                        .role(TextRole::Caption)
                        .muted(true),
                )
                .into_any_element();
        }
        let mut plots = div().w_full().flex().flex_wrap().gap(a.spatial().gap_sm());
        for (i, (id, name, unit, role)) in [
            ("usage-spend", "Spend", "USD", SeriesRole::One),
            ("usage-tokens", "Tokens", "tokens", SeriesRole::Two),
            ("usage-steps", "Steps", "steps", SeriesRole::Three),
        ]
        .into_iter()
        .enumerate()
        {
            let values = visible
                .iter()
                .map(|d| [d.cost, d.tokens, d.steps][i])
                .collect::<Vec<_>>();
            let mut plot = div().flex_1().min_w(px(190.));
            if values.iter().any(Option::is_some) {
                let points = visible
                    .iter()
                    .zip(&values)
                    .filter_map(|(day, value)| {
                        let time = format!("{}T00:00:00Z", day.date)
                            .parse::<jiff::Timestamp>()
                            .ok()?;
                        Some(TimeSeriesPoint::new(time.as_millisecond(), *value))
                    })
                    .collect::<Vec<_>>();
                let chart = TimeSeries::new(
                    a,
                    id,
                    name,
                    [TimeSeriesDataset::new(name, points).series(role)],
                )
                .size(ChartSize::Small)
                .interactive(true)
                .format_time(move |stamp| {
                    jiff::Timestamp::from_millisecond(stamp)
                        .map(|time| time.strftime("%Y-%m-%d").to_string())
                        .unwrap_or_default()
                        .into()
                });
                plot = plot.child(if self.history_squares {
                    chart.monitor(MonitorOptions {
                        show_time: false,
                        ..self.history_options(unit, visible.len())
                    })
                } else {
                    chart
                });
            } else {
                plot = plot.child(
                    Text::new(a, format!("{name} · No measurements")).role(TextRole::Caption),
                );
            }
            plots = plots.child(plot);
        }
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(a.spatial().gap_sm())
            .child(plots)
            .child(
                Text::new(
                    a,
                    format!(
                        "{} – {} · {} daily records",
                        visible[0].date,
                        visible[visible.len() - 1].date,
                        visible.len()
                    ),
                )
                .role(TextRole::Caption)
                .muted(true),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use reddb_design_system_gpui::gpui::test::TestWindowExt as _;
    #[test]
    fn renders_usage_and_host_charts_with_gaps_in_both_modes() {
        use crate::{
            app::ResourceSample,
            state::{AgentsView, Page},
        };
        use serde_json::json;
        let (mut app, handle, entity) = crate::tests_headless::open_headless_desktop();
        for (split, squares) in [(false, false), (false, true), (true, false), (true, true)] {
            for view in [AgentsView::Usage, AgentsView::Hosts] {
                app.update_window(handle, |_,window,cx|{
                entity.update(cx,|desktop,cx|{
                    let counts=json!({"input":2,"output":5,"reasoning":1,"cache":{"read":3,"write":0}});
                    desktop.page=Page::Harnesses;
                    desktop.agents_view=view;
                    desktop.usage_history=Some(json!({"data":{
                        "activity":[{"date":"2026-12-02","steps":3}],
                        "series":[{"date":"2026-12-01","sessions":1,"steps":1,"tokens":counts,"cost":0.2},{"date":"2026-12-03","sessions":2,"steps":2,"tokens":counts,"cost":0}],
                        "models":[{"model":{"providerID":"test","id":"Small"},"cost":0.2,"tokens":counts,"steps":3}],
                        "steps":6,"cost":0.2,"tokens":counts,"sessions":1,"prompts":2
                    }}));
                    desktop.host_resources=Some(json!({"memory":{"totalBytes":2048,"usedBytes":512},"cpu":{"utilization":0.2}}));
                    desktop.resource_history=(0..4).map(|i| ResourceSample{
                        ts_ms:1000*i,host_mem_gib:Some(1.),server_mem_gib:Some(0.5),
                        cpu_pct:(i!=1).then_some(20.),desktop_mem_mib:50.,
                    }).collect();
                    desktop.history_squares=squares;
                    desktop.agent_ops.split_usage=split;
                    desktop.agent_ops.spend_line=squares;
                    cx.notify();
                });
                window.render_frame(cx);
            }).expect("render historical charts");
            }
        }
    }
}
