use super::{Tone, feedback};
use crate::{Appearance, Surface, TextRole};
use gpui_kit::{
    AnyElement, App, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels,
    RenderOnce, SharedString, Styled, TestSupportExt, Window, div, px, transparent_black,
};

/// Edge treatment of a Card, matching Web `CardVariant`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CardVariant {
    #[default]
    Outline,
    Plain,
}

/// Density-owned inset applied to every Card section, matching Web `CardPadding`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CardPadding {
    None,
    Sm,
    #[default]
    Md,
}

/// A universal bounded surface whose section spacing follows local Density (ADR 0029, ADR 0061).
/// Mirrors Web `kits/base/src/Card.svelte` and `kits/base/react/src/Card.tsx`.
#[derive(IntoElement)]
pub struct Card {
    appearance: Appearance,
    id: Option<ElementId>,
    variant: CardVariant,
    tone: Tone,
    padding: CardPadding,
    title: Option<SharedString>,
    description: Option<SharedString>,
    header: Option<AnyElement>,
    header_actions: Option<AnyElement>,
    footer: Option<AnyElement>,
    children: Vec<AnyElement>,
}

impl Card {
    pub fn new(appearance: &Appearance) -> Self {
        Self {
            appearance: appearance.with_surface(Surface::Raised),
            id: None,
            variant: CardVariant::Outline,
            tone: Tone::Neutral,
            padding: CardPadding::Md,
            title: None,
            description: None,
            header: None,
            header_actions: None,
            footer: None,
            children: Vec::new(),
        }
    }

    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn variant(mut self, variant: CardVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn padding(mut self, padding: CardPadding) -> Self {
        self.padding = padding;
        self
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.header = Some(header.into_any_element());
        self
    }

    pub fn header_actions(mut self, actions: impl IntoElement) -> Self {
        self.header_actions = Some(actions.into_any_element());
        self
    }

    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.footer = Some(footer.into_any_element());
        self
    }

    fn resolve_padding(&self) -> Pixels {
        let s = self.appearance.spatial();
        match self.padding {
            CardPadding::None => px(0.),
            CardPadding::Sm => s.inset_sm(),
            CardPadding::Md => s.inset_md(),
        }
    }
}

impl ParentElement for Card {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Card {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let s = a.spatial();
        let pad = self.resolve_padding();
        let palette = a.palette();
        let (bg, fg, desc_fg, border) = match self.tone {
            Tone::Neutral => (
                palette.raised.gpui(),
                palette.ink.gpui(),
                palette.muted.gpui(),
                palette.border.gpui(),
            ),
            tone => {
                let c = feedback::colors(a, tone);
                (
                    c.surface.gpui(),
                    c.foreground.gpui(),
                    c.foreground.gpui(),
                    c.border.gpui(),
                )
            }
        };
        let divider = match self.variant {
            CardVariant::Outline => border,
            CardVariant::Plain => transparent_black(),
        };

        let mut root = super::motion::with_hover_lift(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .overflow_hidden()
                .rounded(a.panel_radius())
                .border_1()
                .border_color(divider)
                .bg(bg)
                .text_color(fg),
            a,
            false,
        );

        let chrome_bg = match (self.variant, self.tone) {
            (CardVariant::Outline, Tone::Neutral) => palette.sunken.gpui(),
            _ => bg,
        };

        if self.header.is_some()
            || self.header_actions.is_some()
            || self.title.is_some()
            || self.description.is_some()
        {
            let mut header_box = div()
                .flex()
                .flex_col()
                .gap(s.gap_sm())
                .p(pad)
                .bg(chrome_bg)
                .border_b_1()
                .border_color(divider);
            if let Some(custom) = self.header {
                header_box = header_box.child(custom);
            } else if let Some(actions) = self.header_actions {
                let mut meta = div().flex_1().min_w_0().flex().flex_col().gap(s.gap_sm());
                if let Some(title) = self.title {
                    meta = meta.child(
                        a.text(TextRole::Heading)
                            .font_weight(FontWeight::BOLD)
                            .text_color(fg)
                            .child(title),
                    );
                }
                if let Some(description) = self.description {
                    meta = meta.child(
                        a.text(TextRole::Caption)
                            .text_color(desc_fg)
                            .child(description),
                    );
                }
                header_box = header_box.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_start()
                        .justify_between()
                        .gap(s.gap_md())
                        .child(meta)
                        .child(div().flex_shrink_0().child(actions)),
                );
            } else {
                if let Some(title) = self.title {
                    header_box = header_box.child(
                        a.text(TextRole::Heading)
                            .font_weight(FontWeight::BOLD)
                            .text_color(fg)
                            .child(title),
                    );
                }
                if let Some(description) = self.description {
                    header_box = header_box.child(
                        a.text(TextRole::Caption)
                            .text_color(desc_fg)
                            .child(description),
                    );
                }
            }
            root = root.child(header_box);
        }

        let body = div()
            .min_w_0()
            .flex_1()
            .flex()
            .flex_col()
            .gap(s.layout_gap_sm())
            .p(pad)
            .children(self.children);
        root = root.child(body);

        if let Some(footer) = self.footer {
            root = root.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_end()
                    .gap(s.gap_md())
                    .p(pad)
                    .bg(chrome_bg)
                    .border_t_1()
                    .border_color(divider)
                    .child(footer),
            );
        }

        if let Some(id) = self.id {
            root.id(id).test_support().into_any_element()
        } else {
            root.into_any_element()
        }
    }
}
