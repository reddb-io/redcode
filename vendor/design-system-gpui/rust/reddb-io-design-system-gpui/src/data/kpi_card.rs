use super::{Sparkline, plot::number};
use crate::{Appearance, Color, TextRole};
use gpui_kit::{
    AnyElement, App, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window, div, relative,
};

/// Determines whether an increase or decrease is favorable for this metric.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum KpiPolarity {
    #[default]
    HigherIsBetter,
    LowerIsBetter,
    Neutral,
}

/// A labeled KPI reading with optional trend and comparison.
#[derive(IntoElement)]
pub struct KpiCard {
    appearance: Appearance,
    id: ElementId,
    label: SharedString,
    value: SharedString,
    delta: Option<(f64, SharedString)>,
    delta_suffix: SharedString,
    polarity: KpiPolarity,
    description: Option<SharedString>,
    sparkline: Option<Sparkline>,
    action: Option<AnyElement>,
}

impl KpiCard {
    /// Creates a card from a label and a caller-formatted measurement.
    pub fn new(
        appearance: &Appearance,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        value: impl Into<SharedString>,
    ) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            label: label.into(),
            value: value.into(),
            delta: None,
            delta_suffix: "%".into(),
            polarity: KpiPolarity::HigherIsBetter,
            description: None,
            sparkline: None,
            action: None,
        }
    }

    /// Adds a signed change and its comparison period. Non-finite changes are omitted.
    pub fn delta(mut self, value: f64, comparison: impl Into<SharedString>) -> Self {
        self.delta = value.is_finite().then(|| (value, comparison.into()));
        self
    }

    /// Replaces the default percent suffix, for example with " ms" or " pp".
    pub fn delta_suffix(mut self, suffix: impl Into<SharedString>) -> Self {
        self.delta_suffix = suffix.into();
        self
    }

    /// Sets how to interpret the signed change for this metric.
    pub fn polarity(mut self, polarity: KpiPolarity) -> Self {
        self.polarity = polarity;
        self
    }

    /// Adds supporting text below the main reading.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Adds an application-owned control at the foot of the card.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }

    /// Places an axis-free trend beside the reading.
    pub fn sparkline(mut self, sparkline: Sparkline) -> Self {
        self.sparkline = Some(sparkline);
        self
    }
}

impl RenderOnce for KpiCard {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance.with_density_typography();
        let palette = a.palette();
        let spacing = a.spacing();
        let gap = a.small_gap();
        let name = format!("{}, {}", self.label, self.value);
        let reading = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(gap)
            .child(
                a.text(TextRole::Caption)
                    .truncate()
                    .text_color(palette.muted.gpui())
                    .child(self.label),
            )
            .child(
                a.text(TextRole::Title)
                    .id("kpi-value")
                    .test_support()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.value),
            );
        let context = self.delta.map(|(delta, comparison)| {
            let (change, meaning, color) =
                delta_presentation(a, delta, &self.delta_suffix, self.polarity);
            div()
                .flex()
                .flex_wrap()
                .items_baseline()
                .gap(spacing.gap())
                .child(
                    a.text(TextRole::Caption)
                        .id("delta")
                        .test_support()
                        .role(Role::Label)
                        .aria_label(format!("{change}, {meaning}"))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color.gpui())
                        .child(change),
                )
                .child(
                    a.text(TextRole::Caption)
                        .text_color(palette.muted.gpui())
                        .child(comparison),
                )
        });
        div()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .aria_label(name)
            .w_full()
            .h_full()
            .min_w_0()
            .px(a.control_inset())
            .py(spacing.gap())
            .gap(gap)
            .border_1()
            .border_color(palette.border.gpui())
            .bg(palette.raised.gpui())
            .rounded(a.panel_radius())
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_start()
                    .gap(spacing.gap())
                    .child(reading)
                    .children(
                        self.sparkline
                            .map(|chart| div().w(relative(0.32)).min_w_0().child(chart)),
                    ),
            )
            .child(
                div()
                    .min_h(a.text_line_height(TextRole::Caption))
                    .flex()
                    .flex_col()
                    .gap(gap)
                    .children(context)
                    .children(self.description.map(|description| {
                        a.text(TextRole::Caption)
                            .text_color(palette.muted.gpui())
                            .child(description)
                    })),
            )
            .children(self.action)
    }
}

fn delta_presentation(
    a: &Appearance,
    delta: f64,
    suffix: &str,
    polarity: KpiPolarity,
) -> (String, &'static str, Color) {
    let change = if delta > 0. {
        format!("↑ +{}{suffix}", number(delta))
    } else if delta < 0. {
        format!("↓ {}{suffix}", number(delta))
    } else {
        format!("→ 0{suffix}")
    };
    let palette = a.palette();
    let (meaning, color) = if delta == 0. || polarity == KpiPolarity::Neutral {
        (
            if delta == 0. { "Unchanged" } else { "Change" },
            palette.muted,
        )
    } else if (delta > 0.) == (polarity == KpiPolarity::HigherIsBetter) {
        ("Improvement", palette.success)
    } else {
        ("Regression", palette.danger)
    };
    (change, meaning, color)
}
