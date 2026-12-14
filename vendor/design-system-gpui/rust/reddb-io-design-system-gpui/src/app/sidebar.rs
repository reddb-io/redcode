use crate::base::roving::RovingFocus;
use crate::{Appearance, Density, TextRole};
use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::{Icon, tooltip::Tooltip};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, App, Axis, ElementId, FontWeight,
    InteractiveElement, IntoElement, ParentElement, Pixels, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, Window, accesskit::Toggled, div, px,
    transparent_black,
};
use std::{rc::Rc, time::Duration};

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
    tile_aspect: f32,
    focus: RovingFocus,
    scroll: ScrollHandle,
}

impl SidebarRail {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, width: Pixels) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            width,
            tile_aspect: 4.0 / 3.0,
            focus: RovingFocus::default(),
            scroll: ScrollHandle::new(),
        }
    }

    /// Sets the uniform width-to-height proportion for labelled tiles (default `4/3`).
    pub fn tile_aspect(mut self, ratio: f32) -> Self {
        if ratio.is_finite() && ratio > 0.0 {
            self.tile_aspect = ratio;
        }
        self
    }

    pub fn render(
        &self,
        a: &Appearance,
        items: Vec<SidebarRailItem>,
        selected: Option<usize>,
        on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
        cx: &App,
    ) -> AnyElement {
        let a = &a.for_app(cx);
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
        let sp = a.spatial();
        let tiny = a.density() == Density::Tiny;
        let compact = a.density() == Density::Compact;
        let focus_color = a.workspace_colors().focus.gpui();
        let item_inset = if tiny || compact {
            sp.gap_sm()
        } else {
            s.gap() / 2.
        };
        let item_outline = px(2.);
        let gutter = item_inset * 2. + px(1.);
        // In Tiny density, keep the same outer rail column width (~48px) while shrinking
        // horizontal padding (`gap_sm`) so icon-only tiles fill the column cleanly.
        // In Compact density, use sleek RedCode proportions (~62px rail, ~56×52px tiles,
        // scaled caption label) matching the Web compact rail.
        let label_size = if compact {
            a.text_size(TextRole::Caption) * 0.85
        } else {
            a.text_size(TextRole::Caption)
        };
        let label_line_height = if compact {
            label_size * 1.15
        } else {
            a.text_line_height(TextRole::Caption)
        };
        let content_height = label_line_height * 2. + a.text_size(TextRole::Body) + item_inset;
        let labelled_height =
            content_height + (if compact { sp.gap_sm() } else { s.gap() }) * 2. + item_outline * 2.;
        let tiny_tile_w = (sp.control_height_lg() + sp.inset_sm() * 2. - gutter).max(sp.control_height_lg());
        let tiny_tile_h = (sp.control_height_lg() + sp.gap_lg()).max(sp.target_min());
        let tile_width = if tiny {
            tiny_tile_w
        } else if compact {
            (sp.control_height_md() * 2. + sp.gap_md() - gutter).max(sp.control_height_md() * 1.75)
        } else {
            (self.width - gutter).max(sp.control_height_md() * 2.)
        };
        let tile_height = if tiny {
            tiny_tile_h
        } else if compact {
            (tile_width / 1.08).max(labelled_height)
        } else {
            (tile_width / self.tile_aspect).max(labelled_height)
        };
        let label_width = tile_width - item_inset * 2. - item_outline * 2.;
        let children = items
            .into_iter()
            .map(|item| {
                let id = item.id;
                let active = selected == Some(id);
                let select = on_select.clone();
                let mut tooltip = item.label.clone();
                let badge = item.notification.map(|(count, description)| {
                    let visible: SharedString = if count > 99 {
                        SharedString::new_static("99+")
                    } else {
                        count.to_string().into()
                    };
                    let detail = if description.is_empty() {
                        format!("{count} notifications")
                    } else {
                        description.to_string()
                    };
                    tooltip = if detail.contains(visible.as_ref()) {
                        format!("{}, {detail}", item.label).into()
                    } else {
                        format!("{}, {visible} ({detail})", item.label).into()
                    };
                    let badge_font = a.text_size(TextRole::Caption) * 0.82;
                    let height = (badge_font * 1.35).max(px(14.));
                    let offset = if tiny { px(-2.) } else { px(2.) };
                    div()
                        .id(("rail-badge", id))
                        .test_support()
                        .absolute()
                        .top(offset)
                        .inset_e(offset, cx)
                        .h(height)
                        .min_w(height)
                        .px(px(4.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(p.ink.gpui())
                        .child(
                            a.text(TextRole::Caption)
                                .text_size(badge_font)
                                .line_height(badge_font)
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
                    .when(!tiny, |el| el.gap(item_inset).px(item_inset).py(s.gap()))
                    .rounded(a.radius())
                    .border_2()
                    .border_color(transparent_black())
                    .text_color(if active { p.ink.gpui() } else { p.muted.gpui() })
                    .when(active, |item| {
                        item.bg(p.selected.gpui()).child(
                            div()
                                .absolute()
                                .inset_s(px(0.), cx)
                                .top(if tiny { px(2.) } else { item_inset })
                                .bottom(if tiny { px(2.) } else { item_inset })
                                .w(item_outline)
                                .rounded_full()
                                .bg(p.ink.gpui()),
                        )
                    })
                    .when(item.disabled, |item| item.opacity(0.5))
                    .child(item.icon)
                    .when(!tiny, |el| {
                        el.child(
                            a.text(TextRole::Caption)
                                .text_size(label_size)
                                .line_height(label_line_height)
                                .font_weight(FontWeight::MEDIUM)
                                .w(label_width)
                                .text_center()
                                .whitespace_normal()
                                .text_ellipsis()
                                .line_clamp(2)
                                .child(item.label),
                        )
                    })
                    .children(badge)
                    .when_some(focus.target(id), |item, (handle, _)| {
                        let click_focus = handle.clone();
                        let tactile = a.motion_spec().press_scale < 0.999;
                        item.track_focus(handle)
                            .cursor_pointer()
                            .when(tactile, |item| item.active(|style| style.top(px(1.))))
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
            });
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
            .gap(if tiny { sp.gap_lg() } else { a.system.tokens.trail_gap(a.density()) })
            .px(item_inset)
            .py(s.layout_gap())
            .bg(p.sunken.gpui())
            .border_e(px(1.), cx)
            .border_color(p.border.gpui())
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .children(children)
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
    virtualized: bool,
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
            virtualized: false,
        }
    }

    /// Marks the body as self-scrolling (e.g. `uniform_list` or `list`) so the
    /// panel bounds the viewport with `overflow_hidden()` instead of wrapping it
    /// in an outer `overflow_y_scroll()` container that defeats virtualization.
    pub fn virtualized(mut self, virtualized: bool) -> Self {
        self.virtualized = virtualized;
        self
    }

    pub fn header(mut self, content: impl IntoElement) -> Self {
        self.header = Some(content.into_any_element());
        self
    }

    pub fn controls(mut self, content: impl IntoElement) -> Self {
        self.controls = Some(content.into_any_element());
        self
    }

    /// Builds panel controls with compact `ControlSize::Sm` chrome sizing, matching Web `SidebarPanel`.
    pub fn controls_with<E: IntoElement>(
        mut self,
        a: &Appearance,
        build: impl FnOnce(&Appearance) -> E,
    ) -> Self {
        let chrome = a.with_control_size(crate::ControlSize::Sm);
        self.controls = Some(build(&chrome).into_any_element());
        self
    }

    pub fn footer(mut self, content: impl IntoElement) -> Self {
        self.footer = Some(content.into_any_element());
        self
    }

    /// Builds footer controls with compact `ControlSize::Sm` chrome sizing, matching Web `SidebarPanel`.
    pub fn footer_with<E: IntoElement>(
        mut self,
        a: &Appearance,
        build: impl FnOnce(&Appearance) -> E,
    ) -> Self {
        let chrome = a.with_control_size(crate::ControlSize::Sm);
        self.footer = Some(build(&chrome).into_any_element());
        self
    }

    /// A virtualized body can manage its own scrolling inside the bounded region
    /// when `.virtualized(true)` is set.
    pub fn render(self, a: &Appearance) -> AnyElement {
        let body = div()
            .id("sidebar-body")
            .flex_1()
            .min_h_0()
            .when(self.virtualized, |el| el.overflow_hidden())
            .when(!self.virtualized, |el| el.overflow_y_scroll())
            .aria_label(self.label.clone())
            .role(Role::Group)
            .child(self.body);
        let panel = div()
            .id(self.id.clone())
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
            .children(self.footer);
        let slide_ms = a.motion_spec().slide_duration_ms;
        if slide_ms == 0 {
            panel.into_any_element()
        } else {
            panel
                .with_animation(
                    (self.id, "panel-slide"),
                    Animation::new(Duration::from_millis(u64::from(slide_ms))),
                    |el, progress| {
                        let remaining = (1.0 - progress).powi(3);
                        el.relative()
                            .left(px(-24.) * remaining)
                            .opacity((1.0 - remaining * 0.6).clamp(0.0, 1.0))
                    },
                )
                .into_any_element()
        }
    }
}
