//! Linked multi-chart synchronization container for GPUI (ADR 0065).
//!
//! Mirrors `kits/data/src/VizSyncGroup.svelte` and `kits/data/react/src/VizSyncGroup.tsx`,
//! backed by `crate::viz_core::VizSyncState`.

pub use crate::viz_core::{
    VizComparisonDelta, VizDensityProfile, VizDensityTier, VizPinnedPoint, VizScaleMode,
    VizSyncState, compute_comparison_delta,
};
use crate::{Appearance, Density, TextRole};
use gpui_kit::{
    AnyElement, App, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, px,
};

/// Resolves the canonical `VizDensityProfile` from an `Appearance`'s global `Density`.
pub fn viz_density_profile(appearance: &Appearance) -> VizDensityProfile {
    let tier = match appearance.density() {
        Density::Tiny => VizDensityTier::Tiny,
        Density::Compact => VizDensityTier::Compact,
        Density::Comfortable => VizDensityTier::Comfortable,
        Density::Spacious => VizDensityTier::Spacious,
    };
    VizDensityProfile::for_tier(tier)
}

/// Synchronized visualization group presenting an active zoom / cross-filter / Pin A
/// status bar whenever any linked state is active across sibling charts.
#[derive(IntoElement)]
pub struct VizSyncGroup {
    appearance: Appearance,
    id: ElementId,
    label: SharedString,
    state: VizSyncState,
    show_bar: bool,
    children: Vec<AnyElement>,
}

impl VizSyncGroup {
    pub fn new(appearance: &Appearance, id: impl Into<ElementId>) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            label: SharedString::from("Synchronized visualizations"),
            state: VizSyncState::default(),
            show_bar: true,
            children: Vec::new(),
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    pub fn state(mut self, state: VizSyncState) -> Self {
        self.state = state;
        self
    }

    pub fn show_bar(mut self, show: bool) -> Self {
        self.show_bar = show;
        self
    }

    fn has_active_state(&self) -> bool {
        self.state.brush_range.is_some()
            || self.state.selected_category.is_some()
            || self.state.pinned_point.is_some()
            || self.state.focused_series.is_some()
            || self.state.scale_mode != VizScaleMode::Linear
    }
}

impl ParentElement for VizSyncGroup {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for VizSyncGroup {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let s = a.spatial();
        let p = a.palette();
        let active = self.has_active_state();
        let mut root = div()
            .id(self.id.clone())
            .test_support()
            .role(Role::Group)
            .aria_label(self.label)
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .w_full();

        if self.show_bar && active {
            let mut pills = div().flex().flex_row().flex_wrap().items_center().gap(s.gap_sm());
            let pill_bg = p.raised.gpui();
            let border = p.border.gpui();
            let fg = p.ink.gpui();

            if self.state.brush_range.is_some() {
                pills = pills.child(
                    a.text(TextRole::Caption)
                        .px(px(8.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .bg(pill_bg)
                        .border_1()
                        .border_color(border)
                        .text_color(fg)
                        .child("Zoomed window"),
                );
            }
            if let Some(cat) = &self.state.selected_category {
                pills = pills.child(
                    a.text(TextRole::Caption)
                        .px(px(8.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .bg(pill_bg)
                        .border_1()
                        .border_color(border)
                        .text_color(fg)
                        .font_weight(FontWeight::MEDIUM)
                        .child(format!("Filter: {cat}")),
                );
            }
            if let Some(pin) = &self.state.pinned_point {
                pills = pills.child(
                    a.text(TextRole::Caption)
                        .px(px(8.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .bg(pill_bg)
                        .border_1()
                        .border_color(border)
                        .text_color(fg)
                        .child(format!("Pin A: {}", pin.label)),
                );
            }
            if self.state.scale_mode != VizScaleMode::Linear {
                let mode = match self.state.scale_mode {
                    VizScaleMode::Linear => "linear",
                    VizScaleMode::Log => "log",
                    VizScaleMode::Normalized => "normalized",
                };
                pills = pills.child(
                    a.text(TextRole::Caption)
                        .px(px(8.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .bg(pill_bg)
                        .border_1()
                        .border_color(border)
                        .text_color(fg)
                        .child(format!("Scale: {mode}")),
                );
            }

            root = root.child(
                div()
                    .id((self.id, "sync-bar"))
                    .role(Role::Status)
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px(s.inset_sm())
                    .py(s.gap_sm())
                    .rounded(px(6.0))
                    .bg(p.sunken.gpui())
                    .border_1()
                    .border_color(border)
                    .child(pills),
            );
        }

        root.children(self.children)
    }
}
