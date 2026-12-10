use crate::base::roving::RovingFocus;
use crate::{Appearance, TextRole};
use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::{Icon, tooltip::Tooltip};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Axis, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Pixels, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, TestSupportExt,
    Window, accesskit::Toggled, div, px, transparent_black,
};
use std::rc::Rc;

/// One destination in the application rail.
pub struct SidebarRailItem {
    id: usize,
    label: SharedString,
    icon: Icon,
    disabled: bool,
    notification: Option<(usize, SharedString)>,
}

impl SidebarRailItem {
    pub fn new(id: usize, label: impl Into<SharedString>, icon: Icon) -> Self {
        Self {
            id,
            label: label.into(),
            icon,
            disabled: false,
            notification: None,
        }
    }

    /// Shows a corner count. The accessible description retains the full count above 99.
    pub fn badge(mut self, count: usize, description: impl Into<SharedString>) -> Self {
        self.notification = Some((count, description.into()));
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// A controlled rail of named, vertically navigable destinations.
pub struct SidebarRail {
    id: ElementId,
    label: SharedString,
    width: Pixels,
    focus: RovingFocus,
    scroll: ScrollHandle,
}

impl SidebarRail {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, width: Pixels) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            width,
            focus: RovingFocus::default(),
            scroll: ScrollHandle::new(),
        }
    }

    pub fn render(
        &self,
        a: &Appearance,
        items: Vec<SidebarRailItem>,
        selected: Option<usize>,
        on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
        cx: &App,
    ) -> AnyElement {
        let focus = self.focus.prepare(
            items
                .iter()
                .filter(|item| !item.disabled)
                .map(|item| item.id)
                .collect(),
            None,
            cx,
        );
        let order: Vec<_> = items.iter().map(|item| item.id).collect();
        let scroll = self.scroll.clone();
        let on_select = Rc::new(on_select);
        let p = a.palette();
        let s = a.spacing();
        let focus_color = a.workspace_colors().focus.gpui();
        let item_inset = s.gap() / 2.;
        let item_outline = px(2.);
        // The content column sets both tile dimensions, independent of the destination's label.
        let gutter = item_inset * 2. + px(1.);
        let content_height =
            a.text_line_height(TextRole::Caption) * 2. + a.text_size(TextRole::Body) + item_inset;
        let min_height = content_height + s.gap() * 2. + item_outline * 2.;
        let tile_width = (self.width - gutter).max(min_height / 0.9);
        let tile_height = tile_width * 0.9;
        let label_width = tile_width - item_inset * 2. - item_outline * 2.;
        let children: Vec<_> = items
            .into_iter()
            .map(|item| {
                let id = item.id;
                let active = selected == Some(id);
                let select = on_select.clone();
                let mut tooltip = item.label.clone();
                let badge = item.notification.map(|(count, description)| {
                    let visible = if count > 99 {
                        "99+".to_owned()
                    } else {
                        count.to_string()
                    };
                    let detail = if description.is_empty() {
                        format!("{count} notifications")
                    } else {
                        description.to_string()
                    };
                    tooltip = if detail.contains(&visible) {
                        format!("{}, {detail}", item.label).into()
                    } else {
                        format!("{}, {visible} ({detail})", item.label).into()
                    };
                    let height = a.text_line_height(TextRole::Caption);
                    let inset = item_inset / 2. - item_outline;
                    div()
                        .id(("rail-badge", id))
                        .test_support()
                        .absolute()
                        .top(inset)
                        .inset_e(inset, cx)
                        .h(height)
                        .min_w(height)
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(p.ink.gpui())
                        .child(
                            a.text(TextRole::Caption)
                                .text_color(p.canvas.gpui())
                                .child(visible),
                        )
                });
                div()
                    .id(("rail-destination", id))
                    .test_support()
                    .role(Role::Button)
                    .aria_label(tooltip.clone())
                    .aria_toggled(if active {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .relative()
                    .w(tile_width)
                    .h(tile_height)
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(item_inset)
                    .px(item_inset)
                    .py(s.gap())
                    .rounded(a.radius())
                    .border_2()
                    .border_color(transparent_black())
                    .text_color(if active { p.ink.gpui() } else { p.muted.gpui() })
                    .when(active, |item| {
                        item.bg(p.selected.gpui()).child(
                            div()
                                .absolute()
                                .inset_s(px(0.), cx)
                                .top(item_inset)
                                .bottom(item_inset)
                                .w(item_outline)
                                .rounded_full()
                                .bg(p.ink.gpui()),
                        )
                    })
                    .when(item.disabled, |item| item.opacity(0.5))
                    .child(item.icon)
                    .child(
                        a.text(TextRole::Caption)
                            .font_weight(FontWeight::MEDIUM)
                            .w(label_width)
                            .text_center()
                            .whitespace_normal()
                            .text_ellipsis()
                            .line_clamp(2)
                            .child(item.label),
                    )
                    .children(badge)
                    .when_some(focus.target(id), |item, (handle, _)| {
                        let click_focus = handle.clone();
                        item.track_focus(handle)
                            .cursor_pointer()
                            .tooltip(move |window, cx| {
                                Tooltip::new(tooltip.clone()).build(window, cx)
                            })
                            .when(!active, |item| {
                                item.hover(|style| {
                                    style.bg(p.hover.gpui()).text_color(p.ink.gpui())
                                })
                            })
                            .focus_visible(|style| style.border_color(focus_color))
                            .on_click(move |_, window, cx| {
                                click_focus.focus(window, cx);
                                select(id, window, cx);
                            })
                    })
            })
            .collect();
        div()
            .id(self.id.clone())
            .test_support()
            .role(Role::Navigation)
            .aria_label(self.label.clone())
            .w(tile_width + gutter)
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap(a.system.tokens.trail_gap(a.density()))
            .px(item_inset)
            .py(s.layout_gap())
            .bg(p.sunken.gpui())
            .border_e(px(1.), cx)
            .border_color(p.border.gpui())
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .on_key_down(move |event, window, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space")
                    && let Some(id) = focus.focused_id(window)
                {
                    cx.stop_propagation();
                    on_select(id, window, cx);
                    return;
                }
                if let Some(id) = focus.move_focus(Axis::Vertical, event, window, cx)
                    && let Some(index) = order.iter().position(|item| *item == id)
                {
                    scroll.scroll_to_item(index);
                }
            })
            .children(children)
            .into_any_element()
    }
}

/// Context panel with a header, controls, a bounded body and an optional footer.
pub struct SidebarPanel {
    id: ElementId,
    label: SharedString,
    header: Option<AnyElement>,
    controls: Option<AnyElement>,
    body: AnyElement,
    footer: Option<AnyElement>,
}

impl SidebarPanel {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        body: impl IntoElement,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            header: None,
            controls: None,
            body: body.into_any_element(),
            footer: None,
        }
    }

    pub fn header(mut self, content: impl IntoElement) -> Self {
        self.header = Some(content.into_any_element());
        self
    }

    pub fn controls(mut self, content: impl IntoElement) -> Self {
        self.controls = Some(content.into_any_element());
        self
    }

    pub fn footer(mut self, content: impl IntoElement) -> Self {
        self.footer = Some(content.into_any_element());
        self
    }

    /// A virtualized body can manage its own scrolling inside the bounded region.
    pub fn render(self, a: &Appearance) -> AnyElement {
        let body = div()
            .id("sidebar-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .aria_label(self.label.clone())
            .role(Role::Group)
            .child(self.body);
        div()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .aria_label(self.label)
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(a.palette().sunken.gpui())
            .children(self.header)
            .children(self.controls)
            .child(body)
            .children(self.footer)
            .into_any_element()
    }
}
