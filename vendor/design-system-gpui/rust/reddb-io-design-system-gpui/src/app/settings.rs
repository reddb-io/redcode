//! Reusable workspace compositions. Views own the records, filters and drafts.
use super::{SidebarPanel, SplitView};
use crate::{
    Appearance, ControlSize, IconName,
    base::{Button, ButtonVariant, Disclosure, IconButton},
};
use gpui_kit::{
    AnyElement, App, Axis, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, px,
};
use std::rc::Rc;

/// A controlled group with its commands inside the disclosure boundary.
pub struct SettingsSection {
    id: ElementId,
    title: SharedString,
    open: bool,
    count: Option<usize>,
    actions: Option<AnyElement>,
}

impl SettingsSection {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            open: true,
            count: None,
            actions: None,
        }
    }
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }
    pub fn actions(mut self, actions: impl IntoElement) -> Self {
        self.actions = Some(actions.into_any_element());
        self
    }
    pub fn render(
        self,
        a: &Appearance,
        content: impl IntoElement,
        change: impl Fn(&bool, &mut Window, &mut App) + 'static,
    ) -> Disclosure {
        let title = match self.count {
            Some(n) => format!("{} ({n})", self.title),
            None => self.title.to_string(),
        };
        Disclosure::new(a, self.id, title)
            .open(self.open)
            .on_open_change(change)
            .content(
                div()
                    .flex()
                    .flex_col()
                    .gap(a.spatial().gap_md())
                    .child(content)
                    .children(self.actions),
            )
    }
}

/// Scrolling settings groups and a persistent toolbar. Keep filtered-out keys in the owner.
pub struct SettingsOverview {
    id: ElementId,
    label: SharedString,
    visible: Vec<SharedString>,
    closed: Vec<SharedString>,
    body: Vec<AnyElement>,
}

impl SettingsOverview {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        closed: Vec<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            visible: vec![],
            closed,
            body: vec![],
        }
    }
    pub fn section(mut self, key: impl Into<SharedString>, section: impl IntoElement) -> Self {
        self.visible.push(key.into());
        self.body.push(section.into_any_element());
        self
    }
    pub fn matches(query: &str, values: &[&str]) -> bool {
        let term = query.trim().to_lowercase();
        term.is_empty() || values.iter().any(|v| v.to_lowercase().contains(&term))
    }
    pub fn toggle_sections(closed: &[SharedString], visible: &[SharedString]) -> Vec<SharedString> {
        let mut next: Vec<_> = closed
            .iter()
            .filter(|key| !visible.contains(key))
            .cloned()
            .collect();
        if !visible.iter().all(|key| closed.contains(key)) {
            next.extend_from_slice(visible);
        }
        next
    }
    pub fn render(
        self,
        a: &Appearance,
        toolbar: impl IntoElement,
        change: impl Fn(Vec<SharedString>, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let expand = self.visible.iter().all(|key| self.closed.contains(key));
        let next = Self::toggle_sections(&self.closed, &self.visible);
        let toggle = Button::new(
            a,
            (self.id.clone(), "toggle"),
            if expand { "Expand all" } else { "Collapse all" },
        )
        .variant(ButtonVariant::Ghost)
        .size(ControlSize::Sm)
        .disabled(self.visible.is_empty())
        .on_click(move |_, win, cx| change(next.clone(), win, cx));
        div()
            .id(self.id.clone())
            .role(Role::Region)
            .aria_label(self.label)
            .flex()
            .flex_col()
            .min_h_0()
            .size_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(toolbar)
                    .child(toggle),
            )
            .child(
                div()
                    .id((self.id, "sections"))
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .flex_1()
                    .overflow_y_scroll()
                    .gap(a.spacing().layout_gap())
                    .p(a.spatial().inset_md())
                    .children(
                        self.body
                            .into_iter()
                            .map(|item| div().flex_none().child(item)),
                    ),
            )
            .into_any_element()
    }
}

/// Bounded details with fixed identity, actions and optional view controls.
pub struct InspectorPanel {
    panel: SidebarPanel,
    heading: AnyElement,
    actions: Option<AnyElement>,
}
impl InspectorPanel {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        heading: impl IntoElement,
        body: impl IntoElement,
    ) -> Self {
        Self {
            panel: SidebarPanel::new(id, label, body),
            heading: heading.into_any_element(),
            actions: None,
        }
    }
    pub fn views(mut self, controls: impl IntoElement) -> Self {
        self.panel = self.panel.controls(controls);
        self
    }
    pub fn actions(mut self, actions: impl IntoElement) -> Self {
        self.actions = Some(actions.into_any_element());
        self
    }
    pub fn render(self, a: &Appearance) -> AnyElement {
        let header = div()
            .flex()
            .items_center()
            .gap(a.spatial().gap_md())
            .p(a.spatial().inset_md())
            .child(div().flex_1().min_w_0().child(self.heading))
            .children(self.actions);
        self.panel.header(header).render(a)
    }
}

/// Search and reset stay visible while category groups scroll.
pub struct FilterPanel(SidebarPanel);
impl FilterPanel {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        search: impl IntoElement,
        groups: impl IntoElement,
    ) -> Self {
        Self(SidebarPanel::new(id, label, groups).controls(search))
    }
    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.0 = self.0.footer(footer);
        self
    }
    pub fn render(self, a: &Appearance) -> AnyElement {
        self.0.render(a)
    }
}

/// Wrap a SidebarPanel or FilterPanel and its workspace in a controlled resize boundary.
/// The owner keeps the last width when collapsed and a stable focus handle across redraws.
pub struct SidebarDock {
    id: ElementId,
    width: Pixels,
    collapsed: bool,
    focus: FocusHandle,
}
impl SidebarDock {
    pub fn new(
        id: impl Into<ElementId>,
        width: Pixels,
        collapsed: bool,
        focus: FocusHandle,
    ) -> Self {
        Self {
            id: id.into(),
            width: width.clamp(px(208.), px(400.)),
            collapsed,
            focus,
        }
    }
    pub fn render(
        self,
        a: &Appearance,
        menu: impl IntoElement,
        content: impl IntoElement,
        change: impl Fn(Pixels, bool, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let change = Rc::new(change);
        let resize = change.clone();
        let width = self.width;
        let collapsed = self.collapsed;
        let area = if collapsed {
            content.into_any_element()
        } else {
            SplitView::new(
                (self.id.clone(), "resize"),
                "Resize menu",
                Axis::Horizontal,
                width,
                px(208.)..=px(400.),
                self.focus,
            )
            .reset_extent(px(272.))
            .render(menu, content, move |w, win, cx| resize(w, false, win, cx))
            .into_any_element()
        };
        let icon = if collapsed {
            IconName::ChevronRight
        } else {
            IconName::ChevronLeft
        };
        let toggle = IconButton::new(
            a,
            (self.id, "toggle"),
            if collapsed { "Show menu" } else { "Hide menu" },
            icon.render(a.spatial().icon_size_sm()),
        )
        .size(ControlSize::Sm)
        .on_click(move |_, win, cx| change(width, !collapsed, win, cx));
        let left = if collapsed {
            px(0.)
        } else {
            width - a.spatial().control_height_sm() * 0.5
        };
        div()
            .size_full()
            .relative()
            .child(area)
            .child(
                div()
                    .absolute()
                    .left(left)
                    .top(a.spatial().inset_sm())
                    .bg(a.palette().canvas.gpui())
                    .rounded(a.radius())
                    .child(toggle),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_search_and_hidden_sections() {
        let hidden = SharedString::from("hidden");
        let shown = SharedString::from("shown");
        let next = SettingsOverview::toggle_sections(
            std::slice::from_ref(&hidden),
            std::slice::from_ref(&shown),
        );
        assert_eq!(next.len(), 2);
        assert_eq!(
            SettingsOverview::toggle_sections(&next, &[shown]),
            vec![hidden]
        );
        assert!(SettingsOverview::matches(" WEST ", &["eu-west"]));
        assert!(SettingsOverview::matches("", &[]));
        assert!(!SettingsOverview::matches("east", &["eu-west"]));
    }
}
