pub use super::plot::ChartCurve;
use super::plot::{Marks, Range, Trace, axis, drawing, empty};
use crate::{Appearance, Density, SeriesRole, TextRole};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, RenderOnce, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled,
    TestSupportExt as _, Window, base::ObservedElement, div,
};

/// Plot height expressed in rows of the current Density.
#[derive(Clone, Copy, Default)]
pub enum ChartSize {
    /// Three control rows.
    Small,
    /// Six control rows.
    #[default]
    Medium,
    /// Ten control rows.
    Large,
}

impl ChartSize {
    fn height(self, appearance: &Appearance) -> Pixels {
        appearance.spacing().row()
            * match self {
                Self::Small => 3.,
                Self::Medium => 6.,
                Self::Large => 10.,
            }
    }
}

/// The trend marks used by a Sparkline.
#[derive(Clone, Copy, Default)]
pub enum SparklineVariant {
    #[default]
    Line,
    Area,
    Bar,
}

/// A fluid, axis-free trend for a card, table cell, or compact metric.
#[derive(IntoElement)]
pub struct Sparkline {
    appearance: Appearance,
    id: ElementId,
    label: SharedString,
    values: Vec<Option<f64>>,
    height: Option<Pixels>,
    series: SeriesRole,
    variant: SparklineVariant,
    curve: ChartCurve,
}

impl Sparkline {
    /// Creates a line trend. `None` or a non-finite reading leaves a gap.
    pub fn new<V: Into<Option<f64>>>(
        appearance: &Appearance,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        values: impl IntoIterator<Item = V>,
    ) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            label: label.into(),
            values: values
                .into_iter()
                .map(|value| finite(value.into()))
                .collect(),
            height: None,
            series: SeriesRole::One,
            variant: SparklineVariant::Line,
            curve: ChartCurve::default(),
        }
    }

    /// Overrides the nominal height of one control row at the current Density.
    pub fn height(mut self, height: Pixels) -> Self {
        self.height = positive_height(height);
        self
    }

    /// Applies a categorical series role.
    pub fn series(mut self, series: SeriesRole) -> Self {
        self.series = series;
        self
    }

    /// Chooses line, area, or bar marks.
    pub fn variant(mut self, variant: SparklineVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Selects smooth or straight interpolation for lines and areas. Bars are unchanged.
    pub fn curve(mut self, curve: ChartCurve) -> Self {
        self.curve = curve;
        self
    }
}

impl RenderOnce for Sparkline {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance.with_density_typography();
        let height = self.height.unwrap_or(a.spacing().row());
        let readings = Range::from_values(self.values.iter().copied().flatten());
        let trend = div()
            .id(self.id)
            .test_support()
            .role(Role::Image)
            .aria_label(self.label)
            .aria_description(readings.map_or_else(|| "No samples".to_owned(), Range::summary))
            .w_full()
            .min_w_0()
            .h(height)
            .overflow_hidden();
        let Some(readings) = readings else {
            return trend.child(empty(a).h(height));
        };
        let color = a.series_color(self.series).gpui();
        let range = match self.variant {
            SparklineVariant::Line => readings,
            SparklineVariant::Area | SparklineVariant::Bar => readings.include_zero(),
        };
        let marks = match self.variant {
            SparklineVariant::Bar => Marks::Bars {
                contiguous: false,
                values: self
                    .values
                    .into_iter()
                    .map(|value| value.map(|value| range.fraction(value)))
                    .collect(),
                baseline: range.fraction(0.),
                color,
            },
            SparklineVariant::Line | SparklineVariant::Area => {
                let last = self.values.len().saturating_sub(1);
                let points = self
                    .values
                    .into_iter()
                    .enumerate()
                    .map(|(index, value)| {
                        let x = if last == 0 {
                            0.5
                        } else {
                            index as f32 / last as f32
                        };
                        value.map(|value| (x, range.fraction(value)))
                    })
                    .collect();
                Marks::Traces {
                    traces: vec![Trace { color, points }],
                    curve: self.curve,
                    area_baseline: matches!(self.variant, SparklineVariant::Area)
                        .then(|| range.fraction(0.)),
                }
            }
        };
        trend.child(drawing(a, false, marks).h(height))
    }
}

/// An observation at a Unix timestamp in milliseconds.
#[derive(Clone, Copy, Debug)]
pub struct TimeSeriesPoint {
    timestamp: i64,
    value: Option<f64>,
}

impl TimeSeriesPoint {
    /// Creates an observation. `None` or a non-finite reading leaves a gap.
    pub fn new(timestamp: i64, value: impl Into<Option<f64>>) -> Self {
        Self {
            timestamp,
            value: finite(value.into()),
        }
    }
}

/// A named series whose samples share the plot axes with the other datasets.
pub struct TimeSeriesDataset {
    label: SharedString,
    points: Vec<TimeSeriesPoint>,
    series: Option<SeriesRole>,
}

impl TimeSeriesDataset {
    /// Creates a dataset and orders its samples chronologically.
    pub fn new(
        label: impl Into<SharedString>,
        points: impl IntoIterator<Item = TimeSeriesPoint>,
    ) -> Self {
        let mut points: Vec<_> = points.into_iter().collect();
        points.sort_by_key(|sample| sample.timestamp);
        Self {
            label: label.into(),
            points,
            series: None,
        }
    }

    /// Sets a stable color role when the caller reorders datasets.
    pub fn series(mut self, series: SeriesRole) -> Self {
        self.series = Some(series);
        self
    }
}

/// A native chart for one or more named numeric series over time.
#[derive(IntoElement)]
pub struct TimeSeries {
    appearance: Appearance,
    id: ElementId,
    label: SharedString,
    datasets: Vec<TimeSeriesDataset>,
    size: ChartSize,
    height: Option<Pixels>,
    fill_height: bool,
    area: bool,
    curve: ChartCurve,
    format_time: Box<dyn Fn(i64) -> SharedString>,
}

impl TimeSeries {
    /// Creates a medium line chart with a shared time and value axis.
    pub fn new(
        appearance: &Appearance,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        datasets: impl IntoIterator<Item = TimeSeriesDataset>,
    ) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            label: label.into(),
            datasets: datasets.into_iter().collect(),
            size: ChartSize::Medium,
            height: None,
            fill_height: false,
            area: false,
            curve: ChartCurve::default(),
            format_time: Box::new(|timestamp| {
                jiff::Timestamp::from_millisecond(timestamp)
                    .map(|time| time.strftime("%m-%d %H:%M").to_string())
                    .unwrap_or_else(|_| timestamp.to_string())
                    .into()
            }),
        }
    }

    /// Sets the plot height scale relative to the current Density.
    pub fn size(mut self, size: ChartSize) -> Self {
        self.size = size;
        self
    }

    /// Overrides the Density-based plot height, or its minimum when filling the parent.
    pub fn height(mut self, height: Pixels) -> Self {
        self.height = positive_height(height);
        self
    }

    /// Fills a bounded parent vertically, keeping the nominal plot height as a minimum.
    pub fn fill_height(mut self) -> Self {
        self.fill_height = true;
        self
    }

    /// Selects smooth or straight interpolation for lines and areas.
    pub fn curve(mut self, curve: ChartCurve) -> Self {
        self.curve = curve;
        self
    }

    /// Fills under each series down to zero.
    pub fn area(mut self, area: bool) -> Self {
        self.area = area;
        self
    }

    /// Formats the time endpoints. The default displays UTC month, day, and time.
    pub fn format_time(mut self, format: impl Fn(i64) -> SharedString + 'static) -> Self {
        self.format_time = Box::new(format);
        self
    }
}

impl RenderOnce for TimeSeries {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance.with_density_typography();
        let height = self.height.unwrap_or_else(|| self.size.height(a));
        let readings = Range::from_values(
            self.datasets
                .iter()
                .flat_map(|dataset| dataset.points.iter().filter_map(|point| point.value)),
        );
        let title = plot_title(a, self.label.clone());
        let chart = figure(a, self.id, self.label, readings, self.fill_height);
        let Some(readings) = readings else {
            return chart
                .child(title)
                .child(plot_height(empty(a), height, self.fill_height));
        };
        let range = if self.area {
            readings.include_zero()
        } else {
            readings
        };
        let start = self
            .datasets
            .iter()
            .filter_map(|data| data.points.first())
            .map(|point| point.timestamp)
            .min()
            .unwrap_or(0);
        let end = self
            .datasets
            .iter()
            .filter_map(|data| data.points.last())
            .map(|point| point.timestamp)
            .max()
            .unwrap_or(start);
        let color = |index, role: Option<SeriesRole>| {
            let roles = SeriesRole::CATEGORICAL;
            a.series_color(role.unwrap_or_else(|| roles[index % roles.len()]))
                .gpui()
        };
        let gap = a.small_gap();
        let legend = div().flex().flex_wrap().gap(a.spacing().gap()).children(
            self.datasets.iter().enumerate().map(|(index, dataset)| {
                div()
                    .flex()
                    .items_center()
                    .gap(gap)
                    .child(
                        div()
                            .size(a.spacing().gap())
                            .rounded(a.radius())
                            .bg(color(index, dataset.series)),
                    )
                    .child(a.text(TextRole::Caption).child(dataset.label.clone()))
            }),
        );
        let traces = self
            .datasets
            .into_iter()
            .enumerate()
            .map(|(index, dataset)| Trace {
                color: color(index, dataset.series),
                points: dataset
                    .points
                    .into_iter()
                    .map(|point| {
                        point.value.map(|value| {
                            (
                                time_fraction(point.timestamp, start, end),
                                range.fraction(value),
                            )
                        })
                    })
                    .collect(),
            })
            .collect();
        let marks = Marks::Traces {
            traces,
            curve: self.curve,
            area_baseline: self.area.then(|| range.fraction(0.)),
        };
        let time_label = |time| {
            a.text(TextRole::Caption)
                .min_w_0()
                .text_color(a.palette().muted.gpui())
                .truncate()
                .child((self.format_time)(time))
        };
        let times = div()
            .flex()
            .justify_between()
            .gap(gap)
            .child(time_label(start))
            .children((start != end).then(|| time_label(end).text_right()));
        let header = div().flex().gap(gap);
        let header = if a.density() == Density::Tiny {
            header.flex_wrap().items_baseline().justify_between()
        } else {
            header.flex_col()
        };
        chart
            .child(header.child(title).child(legend))
            .child(plot_with_axes(
                a,
                height,
                self.fill_height,
                range,
                marks,
                times,
            ))
    }
}

fn time_fraction(timestamp: i64, start: i64, end: i64) -> f32 {
    if start == end {
        return 0.5;
    }
    let offset = i128::from(timestamp) - i128::from(start);
    let span = i128::from(end) - i128::from(start);
    (offset as f64 / span as f64) as f32
}

/// A labeled comparison category in a BarChart.
pub struct BarCategory {
    label: SharedString,
    value: Option<f64>,
}

impl BarCategory {
    /// Creates a category. Missing readings reserve a slot with no bar.
    pub fn new(label: impl Into<SharedString>, value: impl Into<Option<f64>>) -> Self {
        Self {
            label: label.into(),
            value: finite(value.into()),
        }
    }
}

/// A single-series comparison chart with a zero baseline and signed values.
#[derive(IntoElement)]
pub struct BarChart {
    appearance: Appearance,
    id: ElementId,
    label: SharedString,
    categories: Vec<BarCategory>,
    contiguous: bool,
    size: ChartSize,
    height: Option<Pixels>,
    fill_height: bool,
    series: SeriesRole,
}

impl BarChart {
    /// Creates a vertical bar chart in the caller's category order.
    pub fn new(
        appearance: &Appearance,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        categories: impl IntoIterator<Item = BarCategory>,
    ) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            label: label.into(),
            categories: categories.into_iter().collect(),
            contiguous: false,
            size: ChartSize::Medium,
            height: None,
            fill_height: false,
            series: SeriesRole::One,
        }
    }

    /// Sets the plot height scale relative to the current Density.
    pub fn size(mut self, size: ChartSize) -> Self {
        self.size = size;
        self
    }

    /// Overrides the Density-based plot height, or its minimum when filling the parent.
    pub fn height(mut self, height: Pixels) -> Self {
        self.height = positive_height(height);
        self
    }

    /// Fills a bounded parent vertically, keeping the nominal plot height as a minimum.
    pub fn fill_height(mut self) -> Self {
        self.fill_height = true;
        self
    }

    /// Applies a categorical series role.
    pub fn series(mut self, role: SeriesRole) -> Self {
        self.series = role;
        self
    }
}

impl RenderOnce for BarChart {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance.with_density_typography();
        let height = self.height.unwrap_or_else(|| self.size.height(a));
        let readings =
            Range::from_values(self.categories.iter().filter_map(|category| category.value));
        let title = plot_title(a, self.label.clone());
        let chart = figure(a, self.id, self.label, readings, self.fill_height).child(title);
        let Some(readings) = readings else {
            return chart.child(plot_height(empty(a), height, self.fill_height));
        };
        let range = readings.include_zero();
        let marks = Marks::Bars {
            contiguous: self.contiguous,
            values: self
                .categories
                .iter()
                .map(|category| category.value.map(|value| range.fraction(value)))
                .collect(),
            baseline: range.fraction(0.),
            color: a.series_color(self.series).gpui(),
        };
        let labels = div()
            .flex()
            .children(
                self.categories
                    .into_iter()
                    .enumerate()
                    .map(|(index, category)| {
                        let value = category
                            .value
                            .map_or_else(|| "No sample".to_owned(), super::plot::number);
                        div()
                            .id(("category", index))
                            .test_support()
                            .role(Role::Group)
                            .aria_label(format!("{}, {value}", category.label))
                            .flex_1()
                            .min_w_0()
                            .child(
                                a.text(TextRole::Caption)
                                    .text_color(a.palette().muted.gpui())
                                    .text_center()
                                    .truncate()
                                    .child(category.label),
                            )
                    }),
            );
        chart.child(plot_with_axes(
            a,
            height,
            self.fill_height,
            range,
            marks,
            labels,
        ))
    }
}

fn plot_height<E: Styled>(plot: E, height: Pixels, fill: bool) -> E {
    if fill {
        plot.flex_1().min_h(height)
    } else {
        plot.h(height)
    }
}

fn plot_with_axes(
    a: &Appearance,
    height: Pixels,
    fill: bool,
    range: Range,
    marks: Marks,
    labels: Div,
) -> Div {
    let gap = a.small_gap();
    let caption_height = a.text_line_height(TextRole::Caption);
    div()
        .flex()
        .gap(gap)
        .when(fill, |plot| {
            plot.flex_1().min_h(height + caption_height + gap)
        })
        .child(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .gap(gap)
                .child(plot_height(axis(a, range), height, fill))
                .child(div().h(caption_height).flex_none()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(gap)
                .child(plot_height(drawing(a, true, marks), height, fill))
                .child(
                    labels
                        .h(caption_height)
                        .line_height(caption_height)
                        .flex_none(),
                ),
        )
}

fn figure(
    a: &Appearance,
    id: ElementId,
    label: SharedString,
    range: Option<Range>,
    fill: bool,
) -> ObservedElement<Stateful<Div>> {
    div()
        .id(id)
        .test_support()
        .role(Role::Group)
        .aria_label(label)
        .aria_description(range.map_or_else(|| "No samples".to_owned(), Range::summary))
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(a.small_gap())
        .when(fill, |chart| chart.h_full().flex_1())
}

fn plot_title(a: &Appearance, label: SharedString) -> Div {
    a.text(TextRole::Heading)
        .font_weight(FontWeight::MEDIUM)
        .child(label)
}

fn finite(value: Option<f64>) -> Option<f64> {
    value.filter(|value| value.is_finite())
}

fn positive_height(height: Pixels) -> Option<Pixels> {
    (height.as_f32().is_finite() && height.as_f32() > 0.).then_some(height)
}

/// Distribution of finite readings across equal-width intervals. The maximum belongs to the last bin.
#[derive(IntoElement)]
pub struct Histogram {
    a: Appearance,
    id: ElementId,
    label: SharedString,
    values: Vec<f64>,
    bins: u16,
    size: ChartSize,
    series: SeriesRole,
}
impl Histogram {
    pub fn new(
        a: &Appearance,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        values: impl IntoIterator<Item = f64>,
    ) -> Self {
        Self {
            a: a.clone(),
            id: id.into(),
            label: label.into(),
            values: values.into_iter().filter(|v| v.is_finite()).collect(),
            bins: 10,
            size: ChartSize::Medium,
            series: SeriesRole::One,
        }
    }
    pub fn bins(mut self, bins: u16) -> Self {
        self.bins = bins.max(1);
        self
    }
    pub fn size(mut self, size: ChartSize) -> Self {
        self.size = size;
        self
    }
    pub fn series(mut self, series: SeriesRole) -> Self {
        self.series = series;
        self
    }
}
fn histogram_categories(values: &[f64], bins: u16) -> Vec<BarCategory> {
    let Some((&first, rest)) = values.split_first() else {
        return Vec::new();
    };
    let (lo, hi) = rest
        .iter()
        .fold((first, first), |(lo, hi), &x| (lo.min(x), hi.max(x)));
    if hi == lo {
        return vec![BarCategory::new(lo.to_string(), values.len() as f64)];
    }
    let n = usize::from(bins.max(1));
    let mut counts = vec![0usize; n];
    let span = hi - lo;
    for &x in values {
        let t = if span.is_finite() {
            (x - lo) / span
        } else {
            (x * 0.5 - lo * 0.5) / (hi * 0.5 - lo * 0.5)
        };
        counts[((t * n as f64) as usize).min(n - 1)] += 1;
    }
    let edge = |i: usize| {
        let t = i as f64 / n as f64;
        if i == n {
            hi
        } else if span.is_finite() {
            lo + span * t
        } else {
            lo * (1. - t) + hi * t
        }
    };
    counts
        .into_iter()
        .enumerate()
        .map(|(i, count)| {
            let (start, end) = (edge(i), edge(i + 1));
            let precision = (1. - (end - start).abs().log10().floor()).clamp(0., 15.) as usize;
            let display = |x: f64| {
                if x != 0. && x.abs() < 1e-14 {
                    format!("{x:e}")
                } else {
                    format!("{x:.precision$}")
                }
            };
            BarCategory::new(format!("{}–{}", display(start), display(end)), count as f64)
        })
        .collect()
}
impl RenderOnce for Histogram {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut chart = BarChart::new(
            &self.a,
            self.id,
            self.label,
            histogram_categories(&self.values, self.bins),
        )
        .size(self.size)
        .series(self.series);
        chart.contiguous = true;
        chart
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_keep_order_and_missing_samples() {
        let data = TimeSeriesDataset::new(
            "Requests",
            [
                TimeSeriesPoint::new(i64::MAX, 3.),
                TimeSeriesPoint::new(i64::MAX - 1, f64::NAN),
                TimeSeriesPoint::new(i64::MAX - 2, 1.),
            ],
        );
        assert!(data.points[1].value.is_none());
        assert_eq!(
            time_fraction(
                data.points[1].timestamp,
                data.points[0].timestamp,
                data.points[2].timestamp
            ),
            0.5
        );
        assert_eq!(time_fraction(0, i64::MIN, i64::MAX), 0.5);
    }
}

#[cfg(test)]
mod histogram_tests {
    use super::*;
    #[test]
    fn bins_keep_the_upper_edge_single_values_and_extreme_ranges() {
        let counts = |v: &[f64], n| {
            histogram_categories(v, n)
                .into_iter()
                .map(|c| c.value.unwrap() as usize)
                .collect::<Vec<_>>()
        };
        assert!(counts(&[], 10).is_empty());
        assert_eq!(counts(&[3., 3.], 10), vec![2]);
        assert_eq!(counts(&[0., 1., 2., 3., 4.], 2), vec![2, 3]);
        assert_eq!(counts(&[-f64::MAX, 0., f64::MAX], 2), vec![1, 2]);
    }
}
