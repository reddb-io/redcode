use crate::Appearance;
use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, Pixels, RenderOnce,
    Styled, TestSupportExt, Window, div, px,
};

/// Main-axis direction of a Stack, matching Web `StackDirection` (ADR 0024, ADR 0061).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum StackDirection {
    #[default]
    Column,
    Row,
}

/// Token-backed gap between Stack children across all Density tiers (ADR 0024, ADR 0061).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum StackGap {
    None,
    Sm,
    Md,
    Lg,
    LayoutSm,
    #[default]
    LayoutMd,
    LayoutLg,
    Section,
}

/// Cross-axis alignment of Stack children, matching Web `StackAlign`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum StackAlign {
    #[default]
    Stretch,
    Start,
    Center,
    End,
}

/// Main-axis distribution of Stack children, matching Web `StackJustify`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum StackJustify {
    #[default]
    Start,
    Center,
    End,
    Between,
}

/// Token-backed flow that inherits the nearest Density scope (ADR 0024, ADR 0061).
/// Mirrors Web `kits/base/src/Stack.svelte` and `kits/base/react/src/Stack.tsx` 1:1.
#[derive(IntoElement)]
pub struct Stack {
    appearance: Appearance,
    id: Option<ElementId>,
    direction: StackDirection,
    gap: StackGap,
    align: StackAlign,
    justify: StackJustify,
    wrap: bool,
    children: Vec<AnyElement>,
}

impl Stack {
    pub fn new(appearance: &Appearance) -> Self {
        Self {
            appearance: appearance.clone(),
            id: None,
            direction: StackDirection::Column,
            gap: StackGap::LayoutMd,
            align: StackAlign::Stretch,
            justify: StackJustify::Start,
            wrap: false,
            children: Vec::new(),
        }
    }

    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn direction(mut self, direction: StackDirection) -> Self {
        self.direction = direction;
        self
    }

    pub fn row(mut self) -> Self {
        self.direction = StackDirection::Row;
        self
    }

    pub fn gap(mut self, gap: StackGap) -> Self {
        self.gap = gap;
        self
    }

    pub fn align(mut self, align: StackAlign) -> Self {
        self.align = align;
        self
    }

    pub fn justify(mut self, justify: StackJustify) -> Self {
        self.justify = justify;
        self
    }

    pub fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }

    fn resolve_gap(&self) -> Pixels {
        let s = self.appearance.spatial();
        match self.gap {
            StackGap::None => px(0.),
            StackGap::Sm => s.gap_sm(),
            StackGap::Md => s.gap_md(),
            StackGap::Lg => s.gap_lg(),
            StackGap::LayoutSm => s.layout_gap_sm(),
            StackGap::LayoutMd => s.layout_gap_md(),
            StackGap::LayoutLg => s.layout_gap_lg(),
            StackGap::Section => s.section_gap(),
        }
    }
}

impl ParentElement for Stack {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Stack {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let gap = self.resolve_gap();
        let flow = div().min_w_0().flex().gap(gap);
        let flow = match self.direction {
            StackDirection::Column => flow.flex_col(),
            StackDirection::Row => flow.flex_row(),
        };
        let flow = match self.align {
            StackAlign::Stretch => flow,
            StackAlign::Start => flow.items_start(),
            StackAlign::Center => flow.items_center(),
            StackAlign::End => flow.items_end(),
        };
        let flow = match self.justify {
            StackJustify::Start => flow.justify_start(),
            StackJustify::Center => flow.justify_center(),
            StackJustify::End => flow.justify_end(),
            StackJustify::Between => flow.justify_between(),
        };
        let flow = if self.wrap { flow.flex_wrap() } else { flow };
        let flow = flow.children(self.children);
        if let Some(id) = self.id {
            flow.id(id).test_support().into_any_element()
        } else {
            flow.into_any_element()
        }
    }
}
