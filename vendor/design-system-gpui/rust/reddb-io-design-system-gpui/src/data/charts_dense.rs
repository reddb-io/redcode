//! High-density and observability charts for native GPUI (ADR 0065).
//!
//! 1:1 3-way parity with Svelte 5 and React 19:
//! - `SmallMultiples`
//! - `PercentileFan`
//! - `StateTimeline`
//! - `HorizonChart`
//! - `BulletChart`
//! - `DumbbellChart`
//! - `FunnelChart`
//! - `FlameGraph`

use crate::viz_core::{CompactUnit, format_compact_number};
use crate::{Appearance, SeriesRole, TextRole};
use gpui_kit::{
    App, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement, RenderOnce,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    div, px, relative,
};

fn series_role(index: usize) -> SeriesRole {
    match index % 6 {
        0 => SeriesRole::One,
        1 => SeriesRole::Two,
        2 => SeriesRole::Three,
        3 => SeriesRole::Four,
        4 => SeriesRole::Five,
        _ => SeriesRole::Six,
    }
}

/* ── 1. SmallMultiples ─────────────────────────────────────────────────── */

#[derive(Clone, Debug)]
pub struct SmallMultipleSeries {
    pub id: SharedString,
    pub label: SharedString,
    pub values: Vec<f64>,
}

#[derive(IntoElement)]
pub struct SmallMultiples {
    appearance: Appearance,
    id: ElementId,
    label: SharedString,
    series: Vec<SmallMultipleSeries>,
    unit: CompactUnit,
}

impl SmallMultiples {
    pub fn new(appearance: &Appearance, id: impl Into<ElementId>, series: Vec<SmallMultipleSeries>) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            label: SharedString::from("Small multiples"),
            series,
            unit: CompactUnit::Number,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    pub fn unit(mut self, unit: CompactUnit) -> Self {
        self.unit = unit;
        self
    }
}

impl RenderOnce for SmallMultiples {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let s = a.spatial();
        let p = a.palette();
        let global_max = self
            .series
            .iter()
            .flat_map(|item| item.values.iter().copied())
            .filter(|v| v.is_finite())
            .fold(1.0_f64, f64::max);

        let mut grid = div()
            .id(self.id)
            .test_support()
            .role(Role::Region)
            .aria_label(self.label)
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(s.gap_sm())
            .w_full();

        for (idx, item) in self.series.into_iter().enumerate() {
            let color = a.series_color(series_role(idx)).gpui();
            let latest = item.values.last().copied().unwrap_or(0.0);
            let mut bars = div().flex().flex_row().items_end().gap(px(2.0)).h(px(36.0)).w_full();
            for v in &item.values {
                let frac = ((*v).max(0.0) / global_max).clamp(0.08, 1.0) as f32;
                bars = bars.child(div().flex_1().h(relative(frac)).rounded(px(1.5)).bg(color));
            }
            grid = grid.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(s.gap_sm())
                    .min_w(px(148.0))
                    .flex_1()
                    .p(s.inset_sm())
                    .rounded(px(6.0))
                    .bg(p.sunken.gpui())
                    .border_1()
                    .border_color(p.border.gpui())
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_baseline()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(
                                a.text(TextRole::Caption)
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.ink.gpui())
                                    .child(item.label),
                            )
                            .child(
                                a.text(TextRole::Caption)
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.ink.gpui())
                                    .child(format_compact_number(latest, self.unit)),
                            ),
                    )
                    .child(bars),
            );
        }
        grid
    }
}

/* ── 2. PercentileFan ──────────────────────────────────────────────────── */

#[derive(Clone, Copy, Debug)]
pub struct PercentilePoint {
    pub x: f64,
    pub p50: f64,
    pub p90: f64,
    pub p95: f64,
    pub p99: f64,
}

#[derive(IntoElement)]
pub struct PercentileFan {
    appearance: Appearance,
    id: ElementId,
    label: SharedString,
    data: Vec<PercentilePoint>,
    unit: CompactUnit,
}

impl PercentileFan {
    pub fn new(appearance: &Appearance, id: impl Into<ElementId>, data: Vec<PercentilePoint>) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            label: SharedString::from("Latency percentiles"),
            data,
            unit: CompactUnit::DurationMs,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    pub fn unit(mut self, unit: CompactUnit) -> Self {
        self.unit = unit;
        self
    }
}

impl RenderOnce for PercentileFan {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let s = a.spatial();
        let p = a.palette();
        let max_val = self
            .data
            .iter()
            .map(|pt| pt.p99)
            .filter(|v| v.is_finite())
            .fold(1.0_f64, f64::max);
        let base_color = a.series_color(SeriesRole::One).gpui();
        let mut cols = div().flex().flex_row().items_end().gap(px(2.0)).h(px(140.0)).w_full();
        for pt in &self.data {
            let h99 = ((pt.p99 / max_val).clamp(0.05, 1.0)) as f32;
            let h50 = ((pt.p50 / max_val).clamp(0.05, h99 as f64)) as f32;
            cols = cols.child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .flex_col()
                    .justify_end()
                    .child(
                        div()
                            .w_full()
                            .h(relative(h99))
                            .rounded_t(px(2.0))
                            .bg(base_color.opacity(0.24))
                            .flex()
                            .flex_col()
                            .justify_end()
                            .child(div().w_full().h(relative(h50 / h99.max(0.01))).bg(base_color)),
                    ),
            );
        }
        let latest = self.data.last().copied();
        let summary = latest
            .map(|pt| {
                format!(
                    "p50 {} · p90 {} · p95 {} · p99 {}",
                    format_compact_number(pt.p50, self.unit),
                    format_compact_number(pt.p90, self.unit),
                    format_compact_number(pt.p95, self.unit),
                    format_compact_number(pt.p99, self.unit),
                )
            })
            .unwrap_or_default();

        div()
            .id(self.id)
            .test_support()
            .role(Role::Region)
            .aria_label(self.label)
            .flex()
            .flex_col()
            .gap(s.gap_sm())
            .w_full()
            .child(cols)
            .child(a.text(TextRole::Caption).text_color(p.muted.gpui()).child(summary))
    }
}

/* ── 3. StateTimeline ──────────────────────────────────────────────────── */

#[derive(Clone, Debug)]
pub struct StateTimelineSegment {
    pub start: f64,
    pub end: f64,
    pub state: SharedString,
}

#[derive(Clone, Debug)]
pub struct StateTimelineRow {
    pub id: SharedString,
    pub label: SharedString,
    pub segments: Vec<StateTimelineSegment>,
}

#[derive(IntoElement)]
pub struct StateTimeline {
    appearance: Appearance,
    id: ElementId,
    label: SharedString,
    rows: Vec<StateTimelineRow>,
}

impl StateTimeline {
    pub fn new(appearance: &Appearance, id: impl Into<ElementId>, rows: Vec<StateTimelineRow>) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            label: SharedString::from("State timeline"),
            rows,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }
}

impl RenderOnce for StateTimeline {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let s = a.spatial();
        let p = a.palette();
        let mut root = div()
            .id(self.id)
            .test_support()
            .role(Role::Region)
            .aria_label(self.label)
            .flex()
            .flex_col()
            .gap(s.gap_sm())
            .w_full();

        for row in self.rows {
            let total: f64 = row
                .segments
                .iter()
                .map(|seg| (seg.end - seg.start).max(0.0))
                .sum::<f64>()
                .max(1e-6);
            let mut track = div()
                .flex()
                .flex_row()
                .flex_1()
                .h(px(22.0))
                .gap(px(2.0))
                .p(px(2.0))
                .rounded(px(4.0))
                .bg(p.sunken.gpui());
            for seg in row.segments {
                let frac = ((seg.end - seg.start).max(0.0) / total).clamp(0.04, 1.0) as f32;
                let lower = seg.state.to_lowercase();
                let color = if lower.contains("healthy") || lower.contains("leader") || lower.contains("ok") {
                    p.success.gpui()
                } else if lower.contains("degraded") || lower.contains("warn") {
                    a.series_color(SeriesRole::Three).gpui()
                } else if lower.contains("offline") || lower.contains("error") || lower.contains("down") {
                    p.danger.gpui()
                } else {
                    a.series_color(SeriesRole::One).gpui()
                };
                track = track.child(div().w(relative(frac)).h_full().rounded(px(3.0)).bg(color));
            }
            root = root.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(s.gap_sm())
                    .w_full()
                    .child(
                        a.text(TextRole::Caption)
                            .w(px(110.0))
                            .text_color(p.muted.gpui())
                            .child(row.label),
                    )
                    .child(track),
            );
        }
        root
    }
}

/* ── 4. HorizonChart ───────────────────────────────────────────────────── */

#[derive(Clone, Debug)]
pub struct HorizonSeries {
    pub id: SharedString,
    pub label: SharedString,
    pub values: Vec<f64>,
}

#[derive(IntoElement)]
pub struct HorizonChart {
    appearance: Appearance,
    id: ElementId,
    label: SharedString,
    series: Vec<HorizonSeries>,
    bands: usize,
    unit: CompactUnit,
}

impl HorizonChart {
    pub fn new(appearance: &Appearance, id: impl Into<ElementId>, series: Vec<HorizonSeries>) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            label: SharedString::from("Horizon telemetry"),
            series,
            bands: 3,
            unit: CompactUnit::Number,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    pub fn bands(mut self, bands: usize) -> Self {
        self.bands = bands.max(1);
        self
    }

    pub fn unit(mut self, unit: CompactUnit) -> Self {
        self.unit = unit;
        self
    }
}

impl RenderOnce for HorizonChart {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let s = a.spatial();
        let p = a.palette();
        let max_val = self
            .series
            .iter()
            .flat_map(|item| item.values.iter().copied())
            .filter(|v| v.is_finite())
            .fold(1.0_f64, f64::max);

        let mut root = div()
            .id(self.id)
            .test_support()
            .role(Role::Region)
            .aria_label(self.label)
            .flex()
            .flex_col()
            .gap(px(4.0))
            .w_full();

        for (idx, row) in self.series.into_iter().enumerate() {
            let paint = a.series_color(series_role(idx)).gpui();
            let latest = row.values.last().copied().unwrap_or(0.0);
            let mut strip = div()
                .flex()
                .flex_row()
                .items_end()
                .flex_1()
                .h(px(28.0))
                .gap(px(1.0))
                .rounded(px(3.0))
                .bg(p.sunken.gpui());
            for v in &row.values {
                let norm = ((*v).max(0.0) / max_val).clamp(0.0, 1.0);
                let band_depth = (norm * self.bands as f64).ceil().clamp(1.0, self.bands as f64);
                let opacity = (0.25 + (band_depth / self.bands as f64) * 0.7) as f32;
                let h = ((norm * self.bands as f64) % 1.0).max(0.15) as f32;
                strip = strip.child(div().flex_1().h(relative(h)).bg(paint.opacity(opacity)));
            }
            root = root.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(s.gap_sm())
                    .w_full()
                    .child(
                        a.text(TextRole::Caption)
                            .w(px(116.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.ink.gpui())
                            .child(row.label),
                    )
                    .child(strip)
                    .child(
                        a.text(TextRole::Caption)
                            .w(px(56.0))
                            .text_color(p.ink.gpui())
                            .child(format_compact_number(latest, self.unit)),
                    ),
            );
        }
        root
    }
}

/* ── 5. BulletChart ────────────────────────────────────────────────────── */

#[derive(Clone, Debug)]
pub struct BulletItem {
    pub id: SharedString,
    pub label: SharedString,
    pub value: f64,
    pub target: f64,
    pub max: f64,
    pub unit: CompactUnit,
}

#[derive(IntoElement)]
pub struct BulletChart {
    appearance: Appearance,
    id: ElementId,
    label: SharedString,
    items: Vec<BulletItem>,
}

impl BulletChart {
    pub fn new(appearance: &Appearance, id: impl Into<ElementId>, items: Vec<BulletItem>) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            label: SharedString::from("Bullet metrics"),
            items,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }
}

impl RenderOnce for BulletChart {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let s = a.spatial();
        let p = a.palette();
        let mut root = div()
            .id(self.id)
            .test_support()
            .role(Role::Region)
            .aria_label(self.label)
            .flex()
            .flex_col()
            .gap(s.gap_sm())
            .w_full();

        for (idx, item) in self.items.into_iter().enumerate() {
            let max_v = item.max.max(item.value).max(item.target).max(1.0);
            let frac = (item.value / max_v).clamp(0.0, 1.0) as f32;
            let paint = a.series_color(series_role(idx)).gpui();
            root = root.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(s.gap_sm())
                    .w_full()
                    .child(
                        a.text(TextRole::Caption)
                            .w(px(120.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.ink.gpui())
                            .child(item.label),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h(px(20.0))
                            .p(px(4.0))
                            .rounded(px(4.0))
                            .bg(p.sunken.gpui())
                            .child(div().h_full().w(relative(frac)).rounded(px(2.0)).bg(paint)),
                    )
                    .child(
                        a.text(TextRole::Caption)
                            .w(px(64.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.ink.gpui())
                            .child(format_compact_number(item.value, item.unit)),
                    ),
            );
        }
        root
    }
}

/* ── 6. DumbbellChart ──────────────────────────────────────────────────── */

#[derive(Clone, Debug)]
pub struct DumbbellItem {
    pub id: SharedString,
    pub label: SharedString,
    pub before: f64,
    pub after: f64,
}

#[derive(IntoElement)]
pub struct DumbbellChart {
    appearance: Appearance,
    id: ElementId,
    label: SharedString,
    items: Vec<DumbbellItem>,
    lower_is_better: bool,
    unit: CompactUnit,
}

impl DumbbellChart {
    pub fn new(appearance: &Appearance, id: impl Into<ElementId>, items: Vec<DumbbellItem>) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            label: SharedString::from("Before vs after comparison"),
            items,
            lower_is_better: false,
            unit: CompactUnit::Number,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    pub fn lower_is_better(mut self, lower: bool) -> Self {
        self.lower_is_better = lower;
        self
    }

    pub fn unit(mut self, unit: CompactUnit) -> Self {
        self.unit = unit;
        self
    }
}

impl RenderOnce for DumbbellChart {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let s = a.spatial();
        let p = a.palette();
        let mut root = div()
            .id(self.id)
            .test_support()
            .role(Role::Region)
            .aria_label(self.label)
            .flex()
            .flex_col()
            .gap(s.gap_sm())
            .w_full();

        for item in self.items {
            let improved = if self.lower_is_better {
                item.after <= item.before
            } else {
                item.after >= item.before
            };
            let color = if improved { p.success.gpui() } else { p.danger.gpui() };
            let delta = item.after - item.before;
            let sign = if delta >= 0.0 { "+" } else { "" };
            root = root.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(s.gap_sm())
                    .py(px(3.0))
                    .child(
                        a.text(TextRole::Caption)
                            .w(px(120.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.ink.gpui())
                            .child(item.label),
                    )
                    .child(div().flex_1().h(px(4.0)).rounded(px(999.0)).bg(color.opacity(0.6)))
                    .child(
                        a.text(TextRole::Caption)
                            .font_weight(FontWeight::BOLD)
                            .text_color(color)
                            .child(format!("{sign}{}", format_compact_number(delta, self.unit))),
                    ),
            );
        }
        root
    }
}

/* ── 7. FunnelChart ────────────────────────────────────────────────────── */

#[derive(Clone, Debug)]
pub struct FunnelStage {
    pub id: SharedString,
    pub label: SharedString,
    pub value: f64,
}

#[derive(IntoElement)]
pub struct FunnelChart {
    appearance: Appearance,
    id: ElementId,
    label: SharedString,
    stages: Vec<FunnelStage>,
    unit: CompactUnit,
}

impl FunnelChart {
    pub fn new(appearance: &Appearance, id: impl Into<ElementId>, stages: Vec<FunnelStage>) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            label: SharedString::from("Conversion funnel"),
            stages,
            unit: CompactUnit::Number,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    pub fn unit(mut self, unit: CompactUnit) -> Self {
        self.unit = unit;
        self
    }
}

impl RenderOnce for FunnelChart {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let s = a.spatial();
        let p = a.palette();
        let top = self.stages.first().map(|st| st.value).unwrap_or(1.0).max(1e-6);
        let mut root = div()
            .id(self.id)
            .test_support()
            .role(Role::Region)
            .aria_label(self.label)
            .flex()
            .flex_col()
            .gap(px(1.5))
            .w_full();

        for (idx, stage) in self.stages.into_iter().enumerate() {
            let ratio = (stage.value / top).clamp(0.06, 1.0) as f32;
            let paint = a.series_color(series_role(idx)).gpui();
            let value_text = format_compact_number(stage.value, self.unit);
            let fits_inside = ratio >= 0.30;
            let bar = if fits_inside {
                div()
                    .h_full()
                    .w(relative(ratio))
                    .rounded(px(2.0))
                    .bg(paint)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        a.text(TextRole::Caption)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.canvas.gpui())
                            .child(value_text),
                    )
            } else {
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .h_full()
                    .child(div().h_full().w(relative(ratio)).min_w(px(10.0)).rounded(px(2.0)).bg(paint))
                    .child(
                        a.text(TextRole::Caption)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.ink.gpui())
                            .child(value_text),
                    )
            };
            root = root.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(s.gap_sm())
                    .w_full()
                    .child(
                        a.text(TextRole::Caption)
                            .w(px(116.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.ink.gpui())
                            .child(stage.label),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h(px(28.0))
                            .rounded(px(2.0))
                            .bg(p.sunken.gpui())
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(bar),
                    )
                    .child(
                        a.text(TextRole::Caption)
                            .w(px(52.0))
                            .text_color(p.muted.gpui())
                            .child(format!("{:.1}%", ratio * 100.0)),
                    ),
            );
        }
        root
    }
}

/* ── 8. FlameGraph ─────────────────────────────────────────────────────── */

#[derive(Clone, Debug)]
pub struct FlameNode {
    pub id: SharedString,
    pub name: SharedString,
    pub value: f64,
    pub children: Vec<FlameNode>,
}

#[derive(IntoElement)]
pub struct FlameGraph {
    appearance: Appearance,
    id: ElementId,
    label: SharedString,
    root: FlameNode,
    unit: CompactUnit,
}

impl FlameGraph {
    pub fn new(appearance: &Appearance, id: impl Into<ElementId>, root: FlameNode) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            label: SharedString::from("Execution flame graph"),
            root,
            unit: CompactUnit::DurationMs,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    pub fn unit(mut self, unit: CompactUnit) -> Self {
        self.unit = unit;
        self
    }
}

fn collect_flame_levels<'a>(
    node: &'a FlameNode,
    depth: usize,
    levels: &mut Vec<Vec<&'a FlameNode>>,
) {
    if levels.len() <= depth {
        levels.push(Vec::new());
    }
    levels[depth].push(node);
    for child in &node.children {
        collect_flame_levels(child, depth + 1, levels);
    }
}

impl RenderOnce for FlameGraph {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let p = a.palette();
        let total = self.root.value.max(1e-6);
        let mut levels: Vec<Vec<&FlameNode>> = Vec::new();
        collect_flame_levels(&self.root, 0, &mut levels);

        let mut container = div()
            .id(self.id)
            .test_support()
            .role(Role::Region)
            .aria_label(self.label)
            .flex()
            .flex_col()
            .gap(px(1.0))
            .p(px(4.0))
            .rounded(px(6.0))
            .bg(p.sunken.gpui())
            .w_full();

        for (depth, row) in levels.into_iter().enumerate() {
            let mut row_el = div().flex().flex_row().gap(px(1.0)).h(px(16.0)).w_full();
            for (idx, frame) in row.into_iter().enumerate() {
                let frac = (frame.value / total).clamp(0.015, 1.0) as f32;
                let paint = a.series_color(series_role(depth + idx)).gpui();
                let mut cell = div()
                    .w(relative(frac))
                    .h_full()
                    .px(px(4.0))
                    .bg(paint)
                    .flex()
                    .items_center()
                    .overflow_hidden();
                if frac >= 0.08 {
                    cell = cell.child(
                        a.text(TextRole::Caption)
                            .text_color(p.canvas.gpui())
                            .child(frame.name.clone()),
                    );
                }
                row_el = row_el.child(cell);
            }
            container = container.child(row_el);
        }
        container
    }
}
