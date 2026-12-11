use super::viewport::Viewport;
use serde::{Deserialize, Serialize};

/// Renderer-agnostic motion level mirror (ADR 0064 & ADR 0065).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VizMotionLevel {
    Calm,
    #[default]
    Tactile,
    Expressive,
    Playful,
}

/// Data-visualization motion policy derived from global `MotionLevel` (ADR 0065).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct VizMotionPolicy {
    /// Whether high-frequency streaming points interpolate or snap immediately.
    pub streaming_interpolation: bool,
    /// Duration (ms) for morphing graph/chart layouts on filter or layout change (`0` on Calm).
    pub layout_morph_ms: u32,
    /// Opacity applied to non-focused nodes/series during 1-hop focus dimming.
    pub focus_dim_opacity: f32,
    /// Whether pan/zoom camera applies gentle deceleration inertia.
    pub pan_inertia: bool,
}

impl VizMotionPolicy {
    pub const fn for_level(level: VizMotionLevel) -> Self {
        match level {
            VizMotionLevel::Calm => Self {
                streaming_interpolation: false,
                layout_morph_ms: 0,
                focus_dim_opacity: 0.35,
                pan_inertia: false,
            },
            VizMotionLevel::Tactile => Self {
                streaming_interpolation: false,
                layout_morph_ms: 180,
                focus_dim_opacity: 0.25,
                pan_inertia: true,
            },
            VizMotionLevel::Expressive => Self {
                streaming_interpolation: true,
                layout_morph_ms: 260,
                focus_dim_opacity: 0.20,
                pan_inertia: true,
            },
            VizMotionLevel::Playful => Self {
                streaming_interpolation: true,
                layout_morph_ms: 320,
                focus_dim_opacity: 0.18,
                pan_inertia: true,
            },
        }
    }
}

/// Canonical lifecycle state rendered by `VizFrame` across Svelte, React, and GPUI.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VizState {
    #[default]
    Ready,
    Loading,
    Empty,
    Error,
    Truncated,
}

/// Unified interaction protocol shared by charts, timelines, heatmaps, and graphs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VizInteraction {
    pub hovered_id: Option<String>,
    pub selected_ids: Vec<String>,
    pub brush_range: Option<(f64, f64)>,
    pub viewport: Viewport,
}

/// Analytical Y-axis scale mode toggled in `VizFrame` and charts.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VizScaleMode {
    #[default]
    Linear,
    Log,
    Normalized,
}

/// Density-adaptive visualization chrome profile driven by global `Density`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VizDensityTier {
    Tiny,
    Compact,
    #[default]
    Comfortable,
    Spacious,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VizLegendPlacement {
    Hidden,
    InlineHeader,
    Bottom,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct VizDensityProfile {
    pub show_axes: bool,
    pub show_grid: bool,
    pub show_stats_footer: bool,
    pub legend: VizLegendPlacement,
    pub max_ticks: usize,
}

impl VizDensityProfile {
    pub const fn for_tier(tier: VizDensityTier) -> Self {
        match tier {
            VizDensityTier::Tiny => Self {
                show_axes: false,
                show_grid: false,
                show_stats_footer: false,
                legend: VizLegendPlacement::Hidden,
                max_ticks: 2,
            },
            VizDensityTier::Compact => Self {
                show_axes: true,
                show_grid: true,
                show_stats_footer: false,
                legend: VizLegendPlacement::InlineHeader,
                max_ticks: 4,
            },
            VizDensityTier::Comfortable => Self {
                show_axes: true,
                show_grid: true,
                show_stats_footer: true,
                legend: VizLegendPlacement::Bottom,
                max_ticks: 5,
            },
            VizDensityTier::Spacious => Self {
                show_axes: true,
                show_grid: true,
                show_stats_footer: true,
                legend: VizLegendPlacement::Bottom,
                max_ticks: 7,
            },
        }
    }
}

/// Semantic tone for reference lines, threshold bands, and event annotations.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VizAnnotationTone {
    #[default]
    Neutral,
    Info,
    Success,
    Warning,
    Danger,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VizReferenceLine {
    pub id: String,
    pub value: f64,
    pub label: String,
    pub tone: VizAnnotationTone,
    pub dashed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VizThresholdBand {
    pub id: String,
    pub from: f64,
    pub to: f64,
    pub label: String,
    pub tone: VizAnnotationTone,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VizEventAnnotation {
    pub id: String,
    pub x: f64,
    pub label: String,
    pub tone: VizAnnotationTone,
}

/// Pinned anchor point for Pin A -> Compare B inspection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VizPinnedPoint {
    pub x: f64,
    pub y: f64,
    pub label: String,
    pub series_id: Option<String>,
}

/// Delta between a pinned anchor `A` and hovered point `B`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct VizComparisonDelta {
    pub delta_y: f64,
    pub percent_change: Option<f64>,
    pub delta_x: f64,
}

pub fn compute_comparison_delta(a: &VizPinnedPoint, b_x: f64, b_y: f64) -> VizComparisonDelta {
    let delta_y = b_y - a.y;
    let percent_change = if a.y.abs() > 1e-9 {
        Some((delta_y / a.y.abs()) * 100.0)
    } else {
        None
    };
    VizComparisonDelta {
        delta_y,
        percent_change,
        delta_x: b_x - a.x,
    }
}

/// Shared multi-chart coordination state inside a `VizSyncGroup`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VizSyncState {
    pub hover_x: Option<f64>,
    pub brush_range: Option<(f64, f64)>,
    pub focused_series: Option<String>,
    pub selected_category: Option<String>,
    pub pinned_point: Option<VizPinnedPoint>,
    pub scale_mode: VizScaleMode,
}

/// Resolves vertical overlaps for direct end-of-line series labels within `[min_y, max_y]`.
pub fn solve_label_collisions(targets: &[f64], min_gap: f64, min_y: f64, max_y: f64) -> Vec<f64> {
    if targets.is_empty() {
        return Vec::new();
    }
    let gap = min_gap.max(1.0);
    let mut order: Vec<(usize, f64)> = targets.iter().copied().enumerate().collect();
    order.sort_by(|a, b| a.1.total_cmp(&b.1));

    let mut ys: Vec<f64> = order.iter().map(|(_, y)| y.clamp(min_y, max_y)).collect();
    for i in 1..ys.len() {
        if ys[i] - ys[i - 1] < gap {
            ys[i] = ys[i - 1] + gap;
        }
    }
    if let Some(last) = ys.last().copied() {
        if last > max_y {
            let overflow = last - max_y;
            for y in &mut ys {
                *y -= overflow;
            }
            for i in (1..ys.len()).rev() {
                if ys[i] - ys[i - 1] < gap {
                    ys[i - 1] = ys[i] - gap;
                }
            }
        }
    }
    let mut result = vec![0.0; targets.len()];
    for ((orig_idx, _), y) in order.into_iter().zip(ys.into_iter()) {
        result[orig_idx] = y.clamp(min_y, max_y);
    }
    result
}

/// Compact SI/IEC/duration/percent unit formatting for tabular numeric readouts.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CompactUnit {
    Number,
    Bytes,
    DurationMs,
    Percent,
}

pub fn format_compact_number(value: f64, unit: CompactUnit) -> String {
    if !value.is_finite() {
        return "—".to_string();
    }
    match unit {
        CompactUnit::Percent => format!("{value:.1}%"),
        CompactUnit::DurationMs => {
            let abs = value.abs();
            if abs < 1.0 {
                format!("{:.0}µs", value * 1000.0)
            } else if abs < 1000.0 {
                format!("{value:.1}ms")
            } else if abs < 60_000.0 {
                format!("{:.2}s", value / 1000.0)
            } else {
                format!("{:.1}m", value / 60_000.0)
            }
        }
        CompactUnit::Bytes => {
            let units = ["B", "KiB", "MiB", "GiB", "TiB"];
            let mut v = value;
            let mut idx = 0;
            while v.abs() >= 1024.0 && idx + 1 < units.len() {
                v /= 1024.0;
                idx += 1;
            }
            if idx == 0 {
                format!("{v:.0} B")
            } else {
                format!("{v:.1} {}", units[idx])
            }
        }
        CompactUnit::Number => {
            let abs = value.abs();
            if abs >= 1_000_000_000.0 {
                format!("{:.2}B", value / 1_000_000_000.0)
            } else if abs >= 1_000_000.0 {
                format!("{:.2}M", value / 1_000_000.0)
            } else if abs >= 1_000.0 {
                format!("{:.1}k", value / 1_000.0)
            } else if (value - value.round()).abs() < 1e-6 {
                format!("{value:.0}")
            } else {
                format!("{value:.2}")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_collision_solver_separates_overlapping_labels() {
        let solved = solve_label_collisions(&[50.0, 52.0, 54.0], 14.0, 10.0, 200.0);
        assert!(solved[1] - solved[0] >= 13.99);
        assert!(solved[2] - solved[1] >= 13.99);
    }

    #[test]
    fn comparison_delta_computes_exact_percent() {
        let pin = VizPinnedPoint {
            x: 10.0,
            y: 40.0,
            label: "10:00".into(),
            series_id: Some("p95".into()),
        };
        let d = compute_comparison_delta(&pin, 20.0, 50.0);
        assert!((d.delta_y - 10.0).abs() < 1e-6);
        assert!((d.percent_change.unwrap() - 25.0).abs() < 1e-6);
    }

    #[test]
    fn compact_number_formats_si_bytes_and_duration() {
        assert_eq!(format_compact_number(1500.0, CompactUnit::Number), "1.5k");
        assert_eq!(format_compact_number(2048.0, CompactUnit::Bytes), "2.0 KiB");
        assert_eq!(format_compact_number(42.5, CompactUnit::DurationMs), "42.5ms");
        assert_eq!(format_compact_number(99.9, CompactUnit::Percent), "99.9%");
    }
}
