use crate::Appearance;
use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, TestSupportExt, Window, div,
};

/// Cross-axis alignment for horizontal ControlGroup rows (ADR 0061).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum GroupAlign {
    Start,
    Center,
    #[default]
    End,
}

/// Groups related controls in source and tab order. Each child wraps as one unit.
#[derive(IntoElement)]
pub struct ControlGroup {
    appearance: Appearance,
    id: ElementId,
    label: SharedString,
    vertical: bool,
    align: GroupAlign,
    children: Vec<AnyElement>,
}
impl ControlGroup {
    pub fn new(a: &Appearance, id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            appearance: a.clone(),
            id: id.into(),
            label: label.into(),
            vertical: false,
            align: GroupAlign::End,
            children: Vec::new(),
        }
    }
    /// Aligns the tops of labeled fields so feedback below one control does not shift its peers.
    pub fn align_start(mut self) -> Self {
        self.align = GroupAlign::Start;
        self
    }

    /// Vertically centers inline controls in a horizontal row, matching Web `ControlGroup`.
    pub fn align_center(mut self) -> Self {
        self.align = GroupAlign::Center;
        self
    }

    /// Aligns the bottoms of labeled fields with adjacent controls.
    pub fn align_end(mut self) -> Self {
        self.align = GroupAlign::End;
        self
    }

    /// Stacks whole fields in one column.
    pub fn vertical(mut self) -> Self {
        self.vertical = true;
        self
    }
}
impl ParentElement for ControlGroup {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}
impl RenderOnce for ControlGroup {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let group = div()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .aria_label(self.label)
            .w_full()
            .min_w_0()
            .flex()
            // ADR 0061: matches Web `control-group.variants.ts` (`--reddb-spatial-gap-sm`).
            .gap(self.appearance.spatial().gap_sm());
        let group = if self.vertical {
            group.flex_col()
        } else {
            match self.align {
                GroupAlign::Start => group.flex_wrap().items_start(),
                GroupAlign::Center => group.flex_wrap().items_center(),
                GroupAlign::End => group.flex_wrap().items_end(),
            }
        };
        group.children(self.children)
    }
}
