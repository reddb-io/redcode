use reddb_design_system_gpui::{
    app::{Toolbar, ToolbarItem},
    base::{Appearance, ButtonStyle, Checkbox, CheckboxState, ControlGroup, Field, Scheme},
    data::{
        BarCategory, BarChart, ChartSize, DashboardFilters, DataColumn, DataTable, KpiCard,
        MetricStrip,
    },
    gpui::{
        AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
        Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window, WindowBounds,
        WindowOptions,
        component::input::{InputEvent, InputState},
        div, open_window, px, size,
    },
};
use serde::Deserialize;

#[derive(Clone, Default)]
struct Query {
    project: String,
    recent: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Inventory {
    week_start: String,
    as_of: String,
    records: Vec<Record>,
}
#[derive(Deserialize)]
struct Record {
    project: String,
    branch: String,
    revision: String,
    date: String,
    storage: Option<i64>,
}

fn reading(value: Option<i64>) -> String {
    value.map_or_else(|| "—".into(), |n| format!("{} MiB", n as f64 / 100.))
}

struct Results {
    rows: Vec<Vec<SharedString>>,
    projects: Vec<(String, Option<i64>)>,
    total: Option<i64>,
    pending: usize,
}

impl Inventory {
    fn results(&self, query: &Query) -> Results {
        let project = query.project.trim().to_lowercase();
        let mut result = Results {
            rows: vec![],
            projects: vec![],
            total: None,
            pending: 0,
        };
        for row in self.records.iter().filter(|r| {
            r.project.to_lowercase().contains(&project)
                && (!query.recent || (r.date >= self.week_start && r.date <= self.as_of))
        }) {
            let index = result
                .projects
                .iter()
                .position(|(name, _)| name == &row.project)
                .unwrap_or_else(|| {
                    result.projects.push((row.project.clone(), None));
                    result.projects.len() - 1
                });
            if let Some(value) = row.storage {
                *result.total.get_or_insert(0) += value;
                *result.projects[index].1.get_or_insert(0) += value;
            } else {
                result.pending += 1;
            }
            result.rows.push(
                [
                    row.project.clone(),
                    row.branch.clone(),
                    row.date.clone(),
                    reading(row.storage),
                    row.revision.clone(),
                ]
                .into_iter()
                .map(Into::into)
                .collect(),
            );
        }
        result
    }
}

struct Worktrees {
    appearance: Appearance,
    project: Entity<InputState>,
    actions: Toolbar,
    inventory: Inventory,
    filters: DashboardFilters<Query>,
    results: Results,
    table: DataTable,
}
impl Worktrees {
    fn new(appearance: Appearance, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let project = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe(
            &project,
            |view, input, event: &InputEvent, cx| match event {
                InputEvent::Change => {
                    let mut query = view.filters.draft().clone();
                    query.project = input.read(cx).value().to_string();
                    view.filters.edit(query);
                }
                InputEvent::PressEnter { .. } => view.apply(cx),
                _ => {}
            },
        )
        .detach();
        let inventory: Inventory =
            serde_json::from_str(include_str!("fixtures/worktrees.json")).unwrap();
        let filters = DashboardFilters::new(Query::default());
        let results = inventory.results(filters.applied());
        let columns = ["Project", "Branch", "Scan date", "Storage", "Revision"]
            .into_iter()
            .enumerate()
            .map(|(i, name)| DataColumn::new(name).sortable(i < 3))
            .collect();
        let table = DataTable::new("worktrees", "Worktrees", columns, results.rows.clone(), cx)
            .unwrap()
            .striped(true)
            .with_page_size(3);
        Self {
            appearance,
            project,
            actions: Toolbar::new("actions", "Filter actions"),
            inventory,
            filters,
            results,
            table,
        }
    }
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.results = self.inventory.results(self.filters.applied());
        self.table.set_page(1);
        self.table.replace_rows(self.results.rows.clone()).unwrap();
        cx.notify();
    }
    fn apply(&mut self, cx: &mut Context<Self>) {
        let mut query = self.filters.draft().clone();
        query.project = self.project.read(cx).value().to_string();
        self.filters.edit(query);
        self.filters.apply();
        self.refresh(cx);
    }
    fn inspect(&mut self, project: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let mut query = self.filters.applied().clone();
        query.project = project.into();
        self.project
            .update(cx, |input, cx| input.set_value(project, window, cx));
        self.filters.edit(query);
        self.apply(cx);
    }
}
impl Render for Worktrees {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let a = &self.appearance;
        let apply = a
            .button("apply", "Apply filters", ButtonStyle::Primary, None)
            .on_click(cx.listener(|v, _, _, cx| v.apply(cx)));
        let clear = a
            .button("clear", "Clear filters", ButtonStyle::Outline, None)
            .on_click(cx.listener(|v, _, w, cx| {
                v.project.update(cx, |input, cx| input.set_value("", w, cx));
                v.filters.clear();
                v.refresh(cx);
            }));
        let period = Checkbox::new(
            a,
            "recent",
            format!("Last 7 days (through {})", self.inventory.as_of),
            if self.filters.draft().recent {
                CheckboxState::Checked
            } else {
                CheckboxState::Unchecked
            },
        )
        .on_change(cx.listener(|v, state, _, cx| {
            let mut query = v.filters.draft().clone();
            query.recent = *state == CheckboxState::Checked;
            v.filters.edit(query);
            cx.notify();
        }));
        let controls = ControlGroup::new(a, "filters", "Worktree filters")
            .child(
                div()
                    .flex_basis(a.spacing().row() * 7.)
                    .max_w_full()
                    .child(Field::new(a, "project", "Project").text_input(&self.project, cx)),
            )
            .child(period)
            .child(self.actions.render(
                a,
                vec![ToolbarItem::new(0, apply), ToolbarItem::new(1, clear)],
                cx,
            ));
        let metrics = MetricStrip::new(a, "metrics", "Worktree storage")
            .child(
                KpiCard::new(
                    a,
                    "measured",
                    "Measured storage",
                    reading(self.results.total),
                )
                .action(
                    a.button("inspect-ui", "Inspect Red UI", ButtonStyle::Outline, None)
                        .on_click(cx.listener(|v, _, w, cx| v.inspect("Red UI", w, cx))),
                ),
            )
            .child(
                KpiCard::new(
                    a,
                    "pending",
                    "Awaiting measurement",
                    self.results.pending.to_string(),
                )
                .action(
                    a.button("inspect-dev", "Inspect Red Dev", ButtonStyle::Outline, None)
                        .on_click(cx.listener(|v, _, w, cx| v.inspect("Red Dev", w, cx))),
                ),
            );
        let owner = cx.weak_entity();
        let table = self
            .table
            .render(a, "No matching worktrees", window, move |event, _, cx| {
                let _ = owner.update(cx, |v, cx| {
                    v.table.handle_event(event, &v.appearance);
                    cx.notify();
                });
            });
        a.canvas()
            .id("worktree-dashboard")
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(a.spacing().layout_gap())
            .p(a.control_inset())
            .child(div().flex_none().child(controls))
            .child(div().flex_none().child(metrics))
            .children((!self.results.projects.is_empty()).then(|| {
                div().flex_none().child(
                    BarChart::new(
                        a,
                        "storage-chart",
                        "Storage by project (MiB)",
                        self.results.projects.iter().map(|(label, n)| {
                            BarCategory::new(label.clone(), n.map(|v| v as f64 / 100.))
                        }),
                    )
                    .size(ChartSize::Small),
                )
            }))
            .child(
                div()
                    .min_w_0()
                    .min_h(a.spacing().row() * 6.)
                    .flex_1()
                    .child(table),
            )
    }
}
fn main() {
    reddb_design_system_gpui::run(Scheme::Dark, |cx, a| {
        open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(880.), px(680.)), cx)),
                ..Default::default()
            },
            cx,
            |w, cx| cx.new(|cx| Worktrees::new(a, w, cx)),
        )
        .unwrap();
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    use reddb_design_system_gpui::{
        Density,
        gpui::{self, HeadlessAppContext, test::TestWindowExt as _},
    };
    use std::sync::Arc;

    #[test]
    fn staged_filters_update_the_whole_dashboard() {
        let mut app = HeadlessAppContext::with_asset_source(
            gpui::platform::current_platform(true).text_system(),
            Arc::new(reddb_design_system_gpui::Assets),
        );
        for width in [300., 880.] {
            let (handle, view) = app.update(|cx| {
                let a = Appearance::initialize(cx, Scheme::Dark);
                open_window(
                    WindowOptions {
                        show: false,
                        focus: false,
                        window_bounds: Some(WindowBounds::centered(
                            None,
                            size(px(width), px(900.)),
                            cx,
                        )),
                        ..Default::default()
                    },
                    cx,
                    |w, cx| cx.new(|cx| Worktrees::new(a, w, cx)),
                )
                .unwrap()
            });
            for density in Density::ALL {
                app.update_window(handle, |_, w, cx| {
                    view.update(cx, |v, cx| {
                        v.appearance = v.appearance.region(Some(density));
                        cx.notify();
                    });
                    w.render_frame(cx);
                    w.click("recent", cx);
                    w.render_frame(cx);
                    assert_eq!(
                        w.find("measured").label(),
                        Some("Measured storage, 12857.67 MiB")
                    );
                    w.click("apply", cx);
                    w.render_frame(cx);
                    assert_eq!(
                        w.find("measured").label(),
                        Some("Measured storage, 512 MiB")
                    );
                    assert_eq!(view.read(cx).table.visible_rows().len(), 3);
                    assert_eq!(
                        w.within("storage-chart").find(("category", 0usize)).label(),
                        Some("Design System, 512")
                    );
                    w.click("inspect-dev", cx);
                    w.render_frame(cx);
                    assert_eq!(w.find("measured").label(), Some("Measured storage, —"));
                    assert_eq!(w.find("pending").label(), Some("Awaiting measurement, 1"));
                    assert_eq!(view.read(cx).table.visible_rows().len(), 1);
                    view.read(cx)
                        .project
                        .clone()
                        .update(cx, |input, cx| input.set_value("absent", w, cx));
                    w.render_frame(cx);
                    w.click((gpui::ElementId::from("project"), "label"), cx);
                    w.press("enter", cx);
                })
                .unwrap();
                app.run_until_parked();
                app.update_window(handle, |_, w, cx| {
                    w.render_frame(cx);
                    assert!(view.read(cx).table.visible_rows().is_empty());
                    assert!(w.try_find("storage-chart").is_none());
                    w.click("clear", cx);
                    w.render_frame(cx);
                    assert_eq!(view.read(cx).results.rows.len(), 4);
                    assert_eq!(
                        w.find("measured").label(),
                        Some("Measured storage, 12857.67 MiB")
                    );
                    assert!(!view.read(cx).filters.draft().recent);
                    w.within("column-headings").click(("cell", 0usize), cx);
                    w.render_frame(cx);
                    assert_eq!(view.read(cx).results.total, Some(1285767));
                    w.within("column-headings").click(("cell", 0usize), cx);
                    w.render_frame(cx);
                    assert_eq!(view.read(cx).table.visible_rows()[0], 0);
                    w.within("column-headings").click(("cell", 0usize), cx);
                    w.render_frame(cx);
                })
                .unwrap();
            }
        }
    }
}
