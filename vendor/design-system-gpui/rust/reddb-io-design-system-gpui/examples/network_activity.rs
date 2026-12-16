//! Controlled, shared navigation and filters with a native table and inspector.
use reddb_design_system_gpui::{
    Appearance, Density, Scheme, TextRole,
    app::{CategoryFilter, FilterPanel, FilterPlacement, InspectorPanel, SidebarNavigation},
    base::Button,
    data::{
        ChartCurve, CountPlacement, DataColumn, DataTable, MonitorOptions, MonitorView, TimeSeries,
        TimeSeriesDataset, TimeSeriesPoint,
    },
    gpui::{
        AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _, Window,
        WindowBounds, WindowOptions, div, open_window, px, size,
    },
};

struct Network {
    a: Appearance,
    table: DataTable,
    open: bool,
    expanded: bool,
    selected: usize,
    filters: Vec<String>,
    placement: CountPlacement,
    revision: i64,
}

const DEVICES: [(&str, &str); 2] = [("Studio AP", "WiFi"), ("Edge switch", "Wired")];

impl Network {
    fn new(a: Appearance, cx: &mut Context<Self>) -> Self {
        let table = DataTable::new(
            "devices",
            "Devices",
            vec![DataColumn::new("Device"), DataColumn::new("Connection")],
            DEVICES
                .iter()
                .map(|(name, link)| vec![(*name).into(), (*link).into()])
                .collect(),
            cx,
        )
        .unwrap();
        Self {
            a,
            table,
            open: false,
            expanded: true,
            selected: 0,
            filters: vec![],
            placement: CountPlacement::Overlay,
            revision: 0,
        }
    }

    fn filter(&mut self, index: Option<usize>) {
        if let Some(index) = index {
            let key = DEVICES[index].1;
            if self.filters.iter().any(|k| k == key) {
                self.filters.retain(|k| k != key);
            } else {
                self.filters.push(key.into());
            }
            self.table.set_facet_filter(1, self.filters.clone());
            if !self.table.visible_rows().contains(&self.selected) {
                self.selected = self.table.visible_rows()[0];
            }
        } else {
            self.expanded = !self.expanded;
        }
    }
}

impl Render for Network {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let a = &self.a;
        let owner = cx.weak_entity();
        let panel = FilterPanel::with_controls(a, "menu", "Network", |controls| {
            let mut group = CategoryFilter::new(controls, "Connection")
                .grouped(true)
                .interactive("links", self.expanded, move |idx, _, cx| {
                    let _ = owner.update(cx, |v, cx| {
                        v.filter(idx);
                        cx.notify();
                    });
                });
            for (_, link) in DEVICES {
                group = group.category(link, 1, self.filters.iter().any(|k| k == link));
            }
            (div(), group)
        });
        let nav = SidebarNavigation::new(a, "destinations")
            .section("Monitoring", a.text(TextRole::Body).child("Devices"));
        let owner = cx.weak_entity();
        let panel = panel.results(a, format!("{} devices", self.table.visible_rows().len()),
            "Clear filters", !self.filters.is_empty(), move |_, cx| {
            let _ = owner.update(cx, |v, cx| {
                v.filters.clear();
                v.table.clear_facets();
                cx.notify();
            });
        });
        let owner = cx.weak_entity();
        let remove = owner.clone();
        let sidebar = panel
            .active_filters(a, self.filters.iter().map(|key| (key.clone().into(), key.clone().into())),
                "Remove", move |key, _, cx| {
                    let _ = remove.update(cx, |v, cx| {
                        if let Some(index) = DEVICES.iter().position(|(_, link)| *link == key.as_ref()) {
                            v.filter(Some(index));
                            cx.notify();
                        }
                    });
                })
            .navigation(
                a,
                nav,
                self.open,
                FilterPlacement::Below,
                self.filters.len(),
                move |open, _, cx| {
                    let _ = owner.update(cx, |v, cx| {
                        v.open = open;
                        cx.notify();
                    });
                },
            )
            .render(a);
        self.table.set_selected_row(Some(self.selected));
        let owner = cx.weak_entity();
        let table = self
            .table
            .render(a, "No devices", window, move |event, _, cx| {
                let _ = owner.update(cx, |v, cx| {
                    let activated = v.table.handle_event_with_activation(event, &v.a);
                    if let Some(index) = activated.or_else(|| v.table.active_cell().map(|c| c.0)) {
                        v.selected = index;
                    }
                    cx.notify();
                });
            });
        let series = ["Download", "Upload", "VPN", "Sync"]
            .into_iter()
            .enumerate()
            .map(|(i, label)| {
                TimeSeriesDataset::new(
                    label,
                    (0..31).map(|n| {
                        TimeSeriesPoint::new(
                            (n + self.revision) * 2000,
                            22. + (i as f64 * 10.)
                                + ((n as f64 / 3.) + i as f64 + self.selected as f64).sin() * 7.,
                        )
                    }),
                )
                .shape(
                    [
                        ChartCurve::Step,
                        ChartCurve::Step,
                        ChartCurve::Smooth,
                        ChartCurve::Linear,
                    ][i],
                )
                .icon(
                    [
                        reddb_design_system_gpui::IconName::ChevronDown,
                        reddb_design_system_gpui::IconName::ChevronUp,
                        reddb_design_system_gpui::IconName::Plug,
                        reddb_design_system_gpui::IconName::Code,
                    ][i],
                )
                .dashed(i == 2)
            });
        let chart = TimeSeries::new(a, ("traffic", self.selected), "Traffic", series)
            .format_time(|t| format!("T+{}s", t / 1000).into())
            .monitor(MonitorOptions {
                unit: "Kbps".into(),
                view: MonitorView::Sparkline,
                placement: self.placement,
                show_time: true,
                count_icon: Some(reddb_design_system_gpui::IconName::Database),
                legend_overflow: if self.selected == 0 {
                    Default::default()
                } else {
                    reddb_design_system_gpui::data::LegendOverflow::Truncate
                },
                show_pause: true,
                show_age: true,
                now: Some((30 + self.revision) * 2000),
                count_label: "devices".into(),
                counts: (0..31)
                    .map(|n| ((n + self.revision) * 2000, 4 + n as usize % 3))
                    .collect(),
                ..Default::default()
            });
        let owner = cx.weak_entity();
        let advance = Button::new(a, "advance", "Next sample").on_click(move |_, _, cx| {
            let _ = owner.update(cx, |v, cx| {
                v.revision += 1;
                cx.notify();
            });
        });
        let inspector = InspectorPanel::new(
            "inspector",
            "Details",
            a.text(TextRole::Body).child(DEVICES[self.selected].0),
            chart,
        )
        .actions(advance)
        .render(a);
        a.canvas()
            .size_full()
            .flex()
            .flex_row()
            .gap(a.spatial().gap_md())
            .child(div().w(px(240.)).h_full().child(sidebar))
            .child(div().flex_1().min_w_0().h_full().child(table))
            .child(div().w(px(380.)).h_full().child(inspector))
    }
}

fn main() {
    reddb_design_system_gpui::run(Scheme::Light, |cx, a| {
        open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(1200.), px(620.)), cx)),
                ..Default::default()
            },
            cx,
            |_, cx| cx.new(|cx| Network::new(a.region(Some(Density::Compact)), cx)),
        )
        .unwrap();
    })
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use reddb_design_system_gpui::gpui::{self, HeadlessAppContext, test::TestWindowExt};
    use std::sync::Arc;

    #[test]
    fn controls_filter_and_freeze_real_native_readings() {
        let mut app = HeadlessAppContext::with_asset_source(
            gpui::platform::current_platform(true).text_system(),
            Arc::new(reddb_design_system_gpui::Assets),
        );
        let (handle, view) = app.update(|cx| {
            let a = Appearance::initialize(cx, Scheme::Dark).region(Some(Density::Tiny));
            open_window(
                WindowOptions {
                    show: false,
                    focus: false,
                    window_bounds: Some(WindowBounds::centered(
                        None,
                        size(px(1280.), px(720.)),
                        cx,
                    )),
                    ..Default::default()
                },
                cx,
                |_, cx| cx.new(|cx| Network::new(a, cx)),
            )
            .unwrap()
        });
        app.update_window(handle, |_, w, cx| {
            let read = |w: &mut Window| w.find("time-samples").value().unwrap().to_owned();
            let trigger = (gpui::ElementId::from("menu"), "filters");
            w.render_frame(cx);
            assert!(read(w).starts_with("T+60s"));
            w.click(trigger, cx);
            w.render_frame(cx);
            assert!(view.read(cx).open);
            let header_height = w.find("monitor-header").bounds().size.height;
            let plot_top = w.find("time-samples").bounds().top();
            assert!(
                w.find("monitor-title").bounds().right()
                    <= w.find("monitor-legend").bounds().left()
            );
            w.click((gpui::ElementId::from("links"), "1".to_owned()), cx);
            w.render_frame(cx);
            assert_eq!(view.read(cx).table.visible_rows(), &[1]);
            assert_eq!(view.read(cx).selected, 1);
            assert_eq!(w.find("monitor-header").bounds().size.height, header_height);
            assert_eq!(w.find("time-samples").bounds().top(), plot_top);
            assert!(read(w).contains("Download"));
            assert!(read(w).contains("Sync"));
            w.click((gpui::ElementId::from("menu"), "tag-Wired".to_owned()), cx);
            w.render_frame(cx);
            assert_eq!(view.read(cx).table.visible_rows().len(), 2);
            w.click((gpui::ElementId::from("links"), "1".to_owned()), cx);
            w.render_frame(cx);
            w.click((gpui::ElementId::from("menu"), "reset"), cx);
            w.render_frame(cx);
            assert_eq!(view.read(cx).table.visible_rows().len(), 2);
            w.hover("time-samples", cx);
            w.render_frame(cx);
            assert!(read(w).starts_with("T+30s"), "{}", read(w));
            w.click("time-samples", cx);
            w.press("home", cx);
            w.render_frame(cx);
            assert!(read(w).starts_with("T+0s"));
            w.press("escape", cx);
            w.render_frame(cx);
            let pause = (gpui::ElementId::from(("traffic", 1usize)), "pause");
            w.click(pause.clone(), cx);
            w.render_frame(cx);
            w.click("advance", cx);
            w.render_frame(cx);
            assert!(read(w).starts_with("T+60s"));
            w.click(pause, cx);
            w.render_frame(cx);
            assert!(read(w).starts_with("T+62s"));
            for p in [
                CountPlacement::Separate,
                CountPlacement::Only,
                CountPlacement::Off,
            ] {
                view.update(cx, |v, cx| {
                    v.placement = p;
                    cx.notify();
                });
                w.render_frame(cx);
                assert_eq!(read(w).contains("Download"), p != CountPlacement::Only);
                assert_eq!(read(w).contains("devices"), p != CountPlacement::Off);
            }
        })
        .unwrap();
    }
}
