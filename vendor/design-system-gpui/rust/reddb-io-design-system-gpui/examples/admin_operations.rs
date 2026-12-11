use reddb_design_system_gpui::{
    Appearance, Density, Scheme, SeriesRole, TextRole,
    base::{ControlGroup, Field, SearchSelect, SelectOption},
    data::{
        ChartSize, DashboardFilters, DashboardPeriod, DashboardPeriodFilter, DataColumn, DataTable,
        KpiCard, MetricStrip, PERIOD_PRESETS, TimeSeries, TimeSeriesDataset, TimeSeriesPoint,
    },
    gpui::{
        AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
        Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window, WindowBounds,
        WindowOptions, div, open_window, px, size,
    },
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    as_of: String,
    parks: Vec<String>,
    days: Vec<Day>,
    databases: Vec<Database>,
}
#[derive(Deserialize)]
struct Database {
    name: String,
    park: String,
    status: String,
}
#[derive(Deserialize)]
struct Day {
    date: String,
    parks: Vec<ParkActivity>,
}
#[derive(Deserialize)]
struct ParkActivity {
    park: String,
    created: u32,
    retired: u32,
}

#[derive(Clone, Default)]
struct Query {
    period: Option<DashboardPeriod>,
    parks: Vec<SharedString>,
}

impl Report {
    fn databases<'a>(&'a self, parks: &'a [SharedString]) -> impl Iterator<Item = &'a Database> {
        self.databases
            .iter()
            .filter(move |db| parks.is_empty() || parks.iter().any(|name| name.as_str() == db.park))
    }
    fn rows(&self, parks: &[SharedString]) -> Vec<Vec<SharedString>> {
        self.databases(parks)
            .map(|db| {
                vec![
                    db.name.clone().into(),
                    db.park.clone().into(),
                    db.status.clone().into(),
                ]
            })
            .collect()
    }
    fn clock(&self) -> jiff::Timestamp {
        self.as_of
            .parse::<jiff::civil::Date>()
            .unwrap()
            .tomorrow()
            .unwrap()
            .in_tz("UTC")
            .unwrap()
            .timestamp()
    }
    fn days(&self, query: &Query) -> &[Day] {
        let Some(period) = query.period else {
            return &self.days;
        };
        let (from, to) = period.resolve(self.clock(), "UTC").unwrap();
        let offset = |bound| {
            self.days.partition_point(|day| {
                day.date
                    .parse::<jiff::civil::Date>()
                    .unwrap()
                    .in_tz("UTC")
                    .unwrap()
                    .timestamp()
                    < bound
            })
        };
        &self.days[offset(from)..offset(to)]
    }
}
impl Day {
    fn counts(&self, parks: &[SharedString]) -> (u32, u32) {
        self.parks
            .iter()
            .filter(|p| parks.is_empty() || parks.iter().any(|name| name.as_str() == p.park))
            .fold((0, 0), |(created, retired), sample| {
                (created + sample.created, retired + sample.retired)
            })
    }
}

struct Dashboard {
    appearance: Appearance,
    filters: DashboardFilters<Query>,
    report: Report,
    table: DataTable,
    period: Entity<DashboardPeriodFilter>,
    park: SearchSelect,
    _subscriptions: [gpui_kit::Subscription; 2],
}

impl Dashboard {
    fn new(appearance: Appearance, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let report: Report =
            serde_json::from_str(include_str!("fixtures/admin-operations.json")).unwrap();
        let columns = ["Database", "Park", "Status"]
            .into_iter()
            .map(|label| DataColumn::new(label).sortable(true))
            .collect();
        let table = DataTable::new(
            "inventory",
            "Database inventory",
            columns,
            report.rows(&[]),
            cx,
        )
        .unwrap()
        .striped(true);
        let period = cx.new(|cx| {
            DashboardPeriodFilter::new(
                &appearance,
                "period",
                "Period",
                PERIOD_PRESETS
                    .iter()
                    .map(|(preset, _, label)| (*preset, (*label).into()))
                    .collect(),
                Some(report.as_of.parse().unwrap()),
                window,
                cx,
            )
            .report_clock(Some(report.clock()), "UTC")
        });
        let park = SearchSelect::new(
            &appearance,
            report
                .parks
                .iter()
                .map(|name| SelectOption::new(name.clone(), name.clone())),
            window,
            cx,
        );
        let subscriptions = [
            cx.subscribe_in(&period, window, |view, _, _, window, cx| {
                view.selection_changed(window, cx)
            }),
            park.on_change(window, cx, |view, _, window, cx| {
                view.selection_changed(window, cx)
            }),
        ];
        Self {
            appearance,
            filters: DashboardFilters::new(Query::default()),
            report,
            table,
            period,
            park,
            _subscriptions: subscriptions,
        }
    }
    fn selection_changed(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let query = Query {
            period: self.period.read(cx).value(),
            parks: self.park.values(cx),
        };
        if query.parks != self.filters.applied().parks {
            self.table.set_page(1);
            self.table
                .replace_rows(self.report.rows(&query.parks))
                .unwrap();
        }
        self.filters.edit(query);
        self.filters.apply();
        cx.notify();
    }
}
impl Render for Dashboard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let a = &self.appearance;
        let controls =
            ControlGroup::new(a, "filters", "Dashboard filters")
                .child(
                    div()
                        .flex_basis(a.spacing().row() * 6.)
                        .max_w_full()
                        .child(self.period.clone()),
                )
                .child(
                    div().flex_basis(a.spacing().row() * 6.).max_w_full().child(
                        self.park
                            .in_field(Field::new(a, "park", "Parks"), "All parks", window, cx),
                    ),
                );
        let query = self.filters.applied();
        let park = match query.parks.as_slice() {
            [] => "All parks".to_owned(),
            [name] => format!("{name} park"),
            names => names
                .iter()
                .map(SharedString::as_str)
                .collect::<Vec<_>>()
                .join(", "),
        };
        let days = self.report.days(query);
        let history_scope = match (days.first(), days.last()) {
            (Some(first), Some(last)) => format!("{park} · {} – {} UTC", first.date, last.date),
            _ => format!("{park} · No recorded days in this period"),
        };
        let snapshot_scope = format!("{park} · snapshot on {}", self.report.as_of);
        let mut created = Vec::new();
        let mut retired = Vec::new();
        let mut total = 0;
        for day in days {
            let timestamp = format!("{}T00:00:00Z", day.date)
                .parse::<jiff::Timestamp>()
                .unwrap()
                .as_millisecond();
            let (c, r) = day.counts(&query.parks);
            total += c;
            created.push(TimeSeriesPoint::new(timestamp, f64::from(c)));
            retired.push(TimeSeriesPoint::new(timestamp, f64::from(r)));
        }
        let metrics = MetricStrip::new(a, "metrics", "Operational indicators")
            .child(
                KpiCard::new(
                    a,
                    "created",
                    "Databases created",
                    if days.is_empty() {
                        "—".to_owned()
                    } else {
                        total.to_string()
                    },
                )
                .description(history_scope.clone()),
            )
            .child(
                KpiCard::new(
                    a,
                    "current",
                    "Current databases",
                    self.report.databases(&query.parks).count().to_string(),
                )
                .description(snapshot_scope.clone()),
            )
            .child(
                KpiCard::new(
                    a,
                    "parks",
                    "Registered parks",
                    self.report.parks.len().to_string(),
                )
                .description("Fleet-wide · independent of filters"),
            );
        let chart = TimeSeries::new(
            a,
            "activity",
            "Daily creations and retirements",
            [
                TimeSeriesDataset::new("Created", created).series(SeriesRole::One),
                TimeSeriesDataset::new("Retired", retired).series(SeriesRole::Two),
            ],
        )
        .size(ChartSize::Small)
        .format_time(|ms| {
            jiff::Timestamp::from_millisecond(ms)
                .unwrap()
                .strftime("%b %d")
                .to_string()
                .into()
        });
        let owner = cx.weak_entity();
        let table = self.table.render(
            a,
            "No databases in this park",
            window,
            move |event, _, cx| {
                let _ = owner.update(cx, |v, cx| {
                    v.table.handle_event(event, &v.appearance);
                    cx.notify();
                });
            },
        );
        a.canvas()
            .id("admin-dashboard")
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p(a.spacing().layout_gap())
            .gap(a.spacing().layout_gap())
            .child(a.text(TextRole::Title).child("Database operations"))
            .child(a.text(TextRole::Caption).child(format!(
                "Admin dashboard · Sample data through {} UTC",
                self.report.as_of
            )))
            .child(div().flex_none().child(controls))
            .child(div().flex_none().child(metrics))
            .child(a.text(TextRole::Heading).child("Database activity"))
            .child(a.text(TextRole::Caption).child(history_scope))
            .children((!days.is_empty()).then(|| div().flex_none().child(chart)))
            .child(a.text(TextRole::Heading).child("Current inventory"))
            .child(a.text(TextRole::Caption).child(snapshot_scope))
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .h(a.spacing().row() * 7.)
                    .child(table),
            )
    }
}
fn main() {
    reddb_design_system_gpui::run(Scheme::Dark, |cx, appearance| {
        open_window(
            WindowOptions {
                titlebar: Some(gpui_kit::TitlebarOptions {
                    title: Some("Design System · Admin operations".into()),
                    ..Default::default()
                }),
                window_bounds: Some(WindowBounds::centered(None, size(px(920.), px(800.)), cx)),
                ..Default::default()
            },
            cx,
            |window, cx| {
                cx.new(|cx| {
                    Dashboard::new(
                        appearance
                            .region(Some(Density::Tiny))
                            .with_density_typography(),
                        window,
                        cx,
                    )
                })
            },
        )
        .unwrap();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::test::TestQueryExt as _;
    use reddb_design_system_gpui::gpui::{self, HeadlessAppContext, test::TestWindowExt as _};
    use std::sync::Arc;

    #[test]
    fn minute_precision_edits_the_applied_interval() {
        let mut app = HeadlessAppContext::with_asset_source(
            gpui::platform::current_platform(true).text_system(),
            Arc::new(reddb_design_system_gpui::Assets),
        );
        let (handle, field) = app.update(|cx| {
            let a = Appearance::initialize(cx, Scheme::Dark).region(Some(Density::Tiny));
            open_window(WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| {
                    DashboardPeriodFilter::new(
                        &a,
                        "period",
                        "Period",
                        vec![],
                        Some("2026-11-01".parse().unwrap()),
                        window,
                        cx,
                    )
                    .with_time(true)
                })
            })
            .unwrap()
        });
        app.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.within("period").click("input", cx);
            let grid = gpui::ElementId::from((gpui::ElementId::from("period"), "calendar"));
            window.click((grid.clone(), "2026-11-28"), cx);
            window.click((grid, "2026-11-28"), cx);
            for (bound, time) in [("From", "Start time"), ("To", "End time")] {
                let date = window
                    .find((gpui::ElementId::from("period"), bound))
                    .bounds();
                let clock = window.find(time).bounds();
                assert!(date.right() <= clock.left());
                assert!(date.top() < clock.bottom() && clock.top() < date.bottom());
            }
            assert!(window.try_find("selection-mode").is_none());
            assert!(window.try_find("24h").is_some());
            window.within("Start time").click("hour", cx);
            for key in ["0", "9", "2", "7"] {
                window.press(key, cx);
            }
            window.within("End time").click("hour", cx);
            for key in ["1", "8", "3", "0"] {
                window.press(key, cx);
            }
        })
        .unwrap();
        app.run_until_parked();
        let before = Some(DashboardPeriod::Minutes {
            start: "2026-11-28T09:27".parse().unwrap(),
            end: "2026-11-28T18:30".parse().unwrap(),
        });
        app.update_window(handle, |_, window, cx| {
            assert_eq!(field.read(cx).value(), before);
            window.click("12h", cx);
            assert_eq!(field.read(cx).value(), before);
            window.within("End time").click("period", cx);
            window.press("a", cx);
        })
        .unwrap();
        app.run_until_parked();
        app.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("time-error").is_some());
            assert_eq!(field.read(cx).value(), before);
            window.press("p", cx);
        })
        .unwrap();
        app.run_until_parked();
        app.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("time-error").is_none());
            window.within("Start time").click("minute", cx);
            window.press("up", cx);
            window.click("24h", cx);
        })
        .unwrap();
        app.run_until_parked();
        app.update(|cx| {
            assert_eq!(
                field.read(cx).value(),
                Some(DashboardPeriod::Minutes {
                    start: "2026-11-28T09:28".parse().unwrap(),
                    end: "2026-11-28T18:30".parse().unwrap()
                })
            )
        });
    }

    #[test]
    fn narrow_period_picker_expands_below_and_reopens_collapsed() {
        use reddb_design_system_gpui::data::PeriodPreset;
        let mut app = HeadlessAppContext::with_asset_source(
            gpui::platform::current_platform(true).text_system(),
            Arc::new(reddb_design_system_gpui::Assets),
        );
        let (handle, field) = app.update(|cx| {
            let a = Appearance::initialize(cx, Scheme::Dark).region(Some(Density::Tiny));
            open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::centered(None, size(px(320.), px(720.)), cx)),
                    ..Default::default()
                },
                cx,
                |window, cx| {
                    cx.new(|cx| {
                        DashboardPeriodFilter::new(
                            &a,
                            "period",
                            "Period",
                            vec![(PeriodPreset::PreviousWeek, "Previous week".into())],
                            None,
                            window,
                            cx,
                        )
                    })
                },
            )
            .unwrap()
        });
        app.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.within("period").click("input", cx);
            window.click("more-periods", cx);
            let extras = window.find("extra-periods").bounds();
            assert!(extras.top() >= window.find("shortcuts").bounds().bottom());
            assert!(extras.right() <= window.viewport_size().width);
            window.click("last_week", cx);
            assert_eq!(
                field.read(cx).value(),
                Some(DashboardPeriod::Preset(PeriodPreset::PreviousWeek))
            );
            window.within("period").click("input", cx);
            assert!(window.try_find("more-periods").is_some());
            assert!(window.try_find("extra-periods").is_none());
        })
        .unwrap();
    }

    #[test]
    fn choosing_and_clearing_update_only_the_supported_reports() {
        let mut app = HeadlessAppContext::with_asset_source(
            gpui::platform::current_platform(true).text_system(),
            Arc::new(reddb_design_system_gpui::Assets),
        );
        let (handle, view) = app.update(|cx| {
            let a = Appearance::initialize(cx, Scheme::Dark)
                .region(Some(Density::Tiny))
                .with_density_typography();
            open_window(
                WindowOptions {
                    show: false,
                    focus: false,
                    window_bounds: Some(WindowBounds::centered(None, size(px(920.), px(850.)), cx)),
                    ..Default::default()
                },
                cx,
                |window, cx| cx.new(|cx| Dashboard::new(a, window, cx)),
            )
            .unwrap()
        });
        for (action, total, rows, days, first) in [
            (None, 48, 5, 6, (8, 1)),
            (Some(("period", "last_3d")), 23, 5, 3, (6, 1)),
            (Some(("park", "East")), 12, 3, 3, (2, 1)),
            (Some(("period", "clean")), 27, 3, 6, (6, 1)),
            (Some(("park", "West")), 48, 5, 6, (8, 1)),
            (Some(("park", "remove East")), 21, 2, 6, (2, 0)),
            (Some(("park", "remove West")), 48, 5, 6, (8, 1)),
        ] {
            app.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                if let Some((field, target)) = action {
                    match target {
                        remove if remove.starts_with("remove ") => {
                            window
                                .within(field)
                                .within("choices")
                                .click(remove.trim_start_matches("remove ").to_owned(), cx);
                        }
                        "East" | "West" => {
                            window.within(field).click("open", cx);
                            window.render_frame(cx);
                            window.press("ctrl-a", cx);
                            window.input(target, cx);
                        }
                        "clean" => window.within(field).click("clean", cx),
                        "last_3d" => {
                            window.within(field).click("input", cx);
                            window.render_frame(cx);
                            window.click((gpui::ElementId::from("last_3d"), "trigger"), cx);
                        }
                        _ => panic!("unexpected test action: {target}"),
                    }
                }
            })
            .unwrap();
            app.run_until_parked();
            if matches!(action, Some(("park", "East" | "West"))) {
                app.advance_clock(std::time::Duration::from_secs(1));
                app.update_window(handle, |_, window, cx| {
                    window.render_frame(cx);
                    window.press("down", cx);
                    window.press("enter", cx);
                })
                .unwrap();
                app.run_until_parked();
                app.update_window(handle, |_, window, cx| window.press("escape", cx))
                    .unwrap();
                app.run_until_parked();
            }
            app.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                assert_eq!(
                    window.find("created").label(),
                    Some(format!("Databases created, {total}").as_str())
                );
                assert_eq!(
                    window.find("current").label(),
                    Some(format!("Current databases, {rows}").as_str())
                );
                assert_eq!(window.find("parks").label(), Some("Registered parks, 2"));
                let v = view.read(cx);
                assert_eq!(v.table.visible_rows().len(), rows);
                assert_eq!(window.try_find_by_label("billing").is_some(), rows != 2);
                assert_eq!(window.try_find_by_label("events").is_some(), rows != 3);
                let applied = v.filters.applied();
                for name in ["East", "West"] {
                    assert_eq!(
                        window
                            .within("park")
                            .within("choices")
                            .try_find(name)
                            .is_some(),
                        applied.parks.iter().any(|park| park.as_str() == name)
                    );
                }
                let activity = v.report.days(applied);
                assert_eq!(activity.len(), days);
                assert_eq!(activity[0].counts(&applied.parks), first);
                assert!(window.try_find("activity").is_some());
            })
            .unwrap();
        }
        app.update_window(handle, |_, window, cx| {
            window.within("period").click("input", cx);
            window.render_frame(cx);
        })
        .unwrap();
        app.run_until_parked();
        for (day, total) in [("2026-11-28", 48), ("2026-11-29", 14)] {
            app.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                let grid: gpui::ElementId = (gpui::ElementId::from("period"), "calendar").into();
                window.click((grid, day), cx);
            })
            .unwrap();
            app.run_until_parked();
            app.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                assert_eq!(
                    window.find("created").label(),
                    Some(format!("Databases created, {total}").as_str())
                );
                assert_eq!(window.find("current").label(), Some("Current databases, 5"));
            })
            .unwrap();
        }
        for (mode, day, start, end) in [
            ("Week", "2026-12-01", "2026-11-30", "2026-12-06"),
            ("Day", "2026-11-28", "2026-11-28", "2026-11-28"),
        ] {
            app.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                window.within("period").click("input", cx);
                window.render_frame(cx);
                assert!(window.try_find("selection-mode").is_none());
                window.render_frame(cx);
                let grid: gpui::ElementId = (gpui::ElementId::from("period"), "calendar").into();
                if mode == "Week" {
                    window.click((grid.clone(), "next"), cx);
                    window.render_frame(cx);
                }
                window.click((grid, day), cx);
                window.render_frame(cx);
                let action = if mode == "Week" {
                    "whole-week"
                } else {
                    "only-day"
                };
                window.click((gpui::ElementId::from(action), "trigger"), cx);
            })
            .unwrap();
            app.run_until_parked();
            app.update(|cx| {
                assert_eq!(
                    view.read(cx).filters.applied().period,
                    Some(DashboardPeriod::Custom {
                        start: start.parse().unwrap(),
                        end: end.parse().unwrap(),
                    })
                );
            });
        }
        app.update_window(handle, |_, window, cx| {
            let field = gpui::ElementId::from("period");
            let grid = gpui::ElementId::from((field.clone(), "calendar"));
            let bounds = gpui::ElementId::from((field.clone(), "bounds"));
            let panel = gpui::ElementId::from((gpui::ElementId::from((field, "popup")), "panel"));
            window.within("period").click("input", cx);
            window.render_frame(cx);
            let size = window.find(panel.clone()).bounds().size;
            let calendar_width = window.find(grid.clone()).bounds().size.width;
            let a = &view.read(cx).appearance;
            let inset = a.spacing().gap() + a.small_gap();
            // Both sides should contain only the panel inset and its border.
            assert!((size.width - calendar_width - inset * 2.).abs() <= px(2.));
            let first = window.find((grid.clone(), "grid")).bounds();
            let second = window.find((grid.clone(), "next-grid")).bounds();
            assert_eq!(first.origin.y, second.origin.y);
            assert!(first.right() <= second.origin.x);
            assert!(first.size.width < px(384.));
            assert!(window.find("shortcuts").bounds().origin.y >= second.bottom());
            let label = window
                .find((gpui::ElementId::from("Last"), "label"))
                .bounds();
            for id in ["last_15min", "last_30d"] {
                let button = window.find((gpui::ElementId::from(id), "trigger")).bounds();
                assert_eq!(label.origin.y, button.origin.y);
                assert_eq!(label.size.height, button.size.height);
            }
            let last_quick = window
                .find((gpui::ElementId::from("last_12m"), "trigger"))
                .bounds();
            let more = window.find_by_label("More periods").bounds();
            assert_eq!(last_quick.origin.y, more.origin.y);
            assert!(more.origin.x >= last_quick.right());
            window.click((grid.clone(), "2026-11-28"), cx);
            window.click((grid.clone(), "next"), cx);
            window.render_frame(cx);
            assert_eq!(window.find(bounds.clone()).label(), Some("2026-11-28 → …"));
            assert_eq!(window.find(panel.clone()).bounds().size, size);
            window.click((grid.clone(), "2027-01-15"), cx);
            window.render_frame(cx);
            window.within("period").click("input", cx);
            window.click((grid.clone(), "next"), cx);
            window.render_frame(cx);
            assert_eq!(
                window.find(bounds.clone()).label(),
                Some("2026-11-28 → 2027-01-15")
            );
            assert_eq!(window.find(panel.clone()).bounds().size, size);
            window.click("more-periods", cx);
            window.render_frame(cx);
            let calendar = window.find(grid.clone()).bounds();
            let extras = window.find("extra-periods").bounds();
            assert!(extras.left() >= calendar.right());
            assert_eq!(calendar.size.width, calendar_width);
            let expanded = window.find(panel.clone()).bounds().size;
            assert!(expanded.width > size.width);
            assert_eq!(expanded.height, size.height);
            let last_day = window.find((grid.clone(), "2027-01-31")).bounds();
            let remaining = window.find("shortcuts").bounds().top() - last_day.bottom();
            assert!(
                remaining >= px(0.)
                    && remaining <= view.read(cx).appearance.spacing().gap() + px(1.)
            );
            assert_eq!(
                window.find((grid.clone(), "month")).label(),
                Some("December 2026")
            );
            assert_eq!(window.find(bounds).label(), Some("2026-11-28 → 2027-01-15"));
            window.click("more-periods", cx);
            assert!(window.try_find("extra-periods").is_none());
            assert_eq!(window.find(panel).bounds().size, size);
            window.click("more-periods", cx);
            let previous = window.find_by_label("Previous quarter");
            let item = previous.path().last().unwrap().clone();
            window.click(item, cx);
        })
        .unwrap();
        app.run_until_parked();
        app.update(|cx| {
            assert_eq!(
                view.read(cx).filters.applied().period,
                Some(DashboardPeriod::Preset(
                    reddb_design_system_gpui::data::PeriodPreset::PreviousQuarter
                ))
            );
        });
    }
}
