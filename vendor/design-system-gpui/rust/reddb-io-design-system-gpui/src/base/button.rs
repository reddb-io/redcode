use super::{Tone, feedback, label_size};
use crate::{Appearance, ControlSize, TextRole};
use gpui_kit::{
    App, ClickEvent, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement, RenderOnce, SharedString, StatefulInteractiveElement as _, Styled, Window,
    component::{
        Disableable, Icon, Sizable, Size,
        button::{Button as KitButton, ButtonVariants as _},
    },
    div,
    prelude::FluentBuilder as _,
    px, transparent_black,
};
use std::rc::Rc;

/// Emphasis of a Base Button, matching Web `ButtonVariant` (ADR 0029, ADR 0061).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ButtonVariant {
    Primary,
    #[default]
    Secondary,
    Ghost,
}

/// First-class canonical Base Button matching Web `kits/base/src/button.variants.ts` 1:1.
/// Inherits `ControlSize` from `Appearance` unless overridden via `.size(...)`, uses exact
/// Density spatial roles, and carries zero outer margin hacks.
#[derive(IntoElement)]
pub struct Button {
    appearance: Appearance,
    id: ElementId,
    label: SharedString,
    variant: ButtonVariant,
    tone: Tone,
    size: Option<ControlSize>,
    block: bool,
    disabled: bool,
    icon: Option<Icon>,
    on_click: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
}

impl Button {
    pub fn new(
        appearance: &Appearance,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
    ) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            label: label.into(),
            variant: ButtonVariant::Secondary,
            tone: Tone::Neutral,
            size: None,
            block: false,
            disabled: false,
            icon: None,
            on_click: None,
        }
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = Some(size);
        self
    }

    pub fn block(mut self, block: bool) -> Self {
        self.block = block;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let s = a.spatial();
        let height = a.control_height(self.size);
        let inset = a.inset_for(self.size);
        let palette = a.palette();
        let font_size = if self.size == Some(ControlSize::Sm) {
            a.text_size(TextRole::Caption)
        } else {
            label_size(a)
        };

        let motion = a.motion_spec();
        let has_tactile_press = motion.press_scale < 0.999;

        let content = div()
            .id((self.id.clone(), "content"))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(s.gap_sm())
            .when(self.block, |row| row.w_full())
            .when(!self.disabled && has_tactile_press, |row| {
                row.active(|style| style.top(px(1.)))
            })
            .when_some(self.icon, |row, icon| row.child(icon))
            .child(
                div()
                    .font_family(a.sans_family())
                    .text_size(font_size)
                    .font_weight(FontWeight::MEDIUM)
                    .child(self.label.clone()),
            );

        // NOTE: Do NOT call `.hover(...)` directly on `KitButton` — `KitButton::render`
        // registers its own `.hover(...)` unconditionally (from theme tokens) and
        // `gpui::Interactivity::hover` asserts `hover_style.is_none()` in debug builds.
        let mut button = KitButton::new(self.id)
            .accessibility_label(self.label)
            .relative()
            .with_size(Size::Size(height))
            .h(height)
            .min_w(s.target_min())
            .px(inset)
            .rounded(a.radius())
            .disabled(self.disabled)
            .when(self.block, |btn| btn.w_full())
            .child(content);

        if let Some(handler) = self.on_click {
            button = button.on_click(move |event, window, cx| handler(event, window, cx));
        }

        match (self.variant, self.tone) {
            (ButtonVariant::Primary, Tone::Neutral) => button
                .primary()
                .border_1()
                .border_color(palette.primary.gpui())
                .bg(palette.primary.gpui())
                .text_color(palette.on_primary.gpui()),
            (ButtonVariant::Primary, tone) => {
                let c = feedback::colors(a, tone);
                let on_fill = palette
                    .feedback
                    .as_ref()
                    .map(|fb| fb.on_fill)
                    .unwrap_or(palette.on_primary);
                button
                    .primary()
                    .border_1()
                    .border_color(c.foreground.gpui())
                    .bg(c.foreground.gpui())
                    .text_color(on_fill.gpui())
            }
            (ButtonVariant::Secondary, Tone::Neutral) => button
                .outline()
                .border_1()
                .border_color(a.workspace_colors().edge.gpui())
                .bg(transparent_black())
                .text_color(palette.ink.gpui()),
            (ButtonVariant::Secondary, tone) => {
                let c = feedback::colors(a, tone);
                button
                    .outline()
                    .border_1()
                    .border_color(c.border.gpui())
                    .bg(transparent_black())
                    .text_color(c.foreground.gpui())
            }
            (ButtonVariant::Ghost, Tone::Neutral) => button
                .ghost()
                .border_1()
                .border_color(transparent_black())
                .text_color(palette.muted.gpui()),
            (ButtonVariant::Ghost, tone) => {
                let c = feedback::colors(a, tone);
                button
                    .ghost()
                    .border_1()
                    .border_color(transparent_black())
                    .text_color(c.foreground.gpui())
            }
        }
    }
}
