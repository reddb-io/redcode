use super::{Button, ButtonVariant, Date, DateRange, Tone, feedback, label_size, typography::Text};
use crate::{Appearance, ControlSize, Density, Scheme, TextRole};
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, Entity, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled, TestSupportExt as _, Window,
    component::{Sizable as _, Size, input::{Input as KitInput, InputState}},
    div, px, relative,
};
use std::rc::Rc;

/// Canonical single-line text input inheriting ControlSize and Density tokens (ADR 0026, ADR 0061).
#[derive(IntoElement)]
pub struct Input {
    appearance: Appearance,
    id: ElementId,
    state: Entity<InputState>,
    label: SharedString,
    size: Option<ControlSize>,
    invalid: bool,
}

impl Input {
    pub fn new(
        appearance: &Appearance,
        id: impl Into<ElementId>,
        state: &Entity<InputState>,
        label: impl Into<SharedString>,
    ) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            state: state.clone(),
            label: label.into(),
            size: None,
            invalid: false,
        }
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = Some(size);
        self
    }

    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }
}

impl RenderOnce for Input {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let height = a.control_height(self.size);
        let inset = a.inset_for(self.size);
        let border = if self.invalid {
            a.palette().danger
        } else {
            a.workspace_colors().edge
        };
        let input = KitInput::new(&self.state)
            .id(self.id)
            .aria_label(self.label)
            .with_size(Size::Size(height))
            .w_full()
            .px(inset)
            .py_0()
            .font_family(a.sans_family())
            .text_size(a.text_size(TextRole::Body))
            .bg(a.palette().canvas.gpui())
            .border_color(border.gpui())
            .rounded(a.radius());
        Styled::h(input, height)
    }
}

/// Multi-line text input surface sharing the Input border, radius, and Density insets.
#[derive(IntoElement)]
pub struct Textarea {
    appearance: Appearance,
    id: ElementId,
    state: Entity<InputState>,
    label: SharedString,
    rows: usize,
    invalid: bool,
}

impl Textarea {
    pub fn new(
        appearance: &Appearance,
        id: impl Into<ElementId>,
        state: &Entity<InputState>,
        label: impl Into<SharedString>,
    ) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            state: state.clone(),
            label: label.into(),
            rows: 4,
            invalid: false,
        }
    }

    pub fn rows(mut self, rows: usize) -> Self {
        self.rows = rows.max(2);
        self
    }

    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }
}

impl RenderOnce for Textarea {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let line_h = a.text_line_height(TextRole::Body);
        let height = line_h * (self.rows as f32) + a.spatial().inset_sm() * 2.;
        let border = if self.invalid {
            a.palette().danger
        } else {
            a.workspace_colors().edge
        };
        let input = KitInput::new(&self.state)
            .id(self.id)
            .aria_label(self.label)
            .w_full()
            .p(a.spatial().inset_sm())
            .font_family(a.sans_family())
            .text_size(a.text_size(TextRole::Body))
            .bg(a.palette().canvas.gpui())
            .border_color(border.gpui())
            .rounded(a.radius());
        Styled::h(input, height)
    }
}

/// Vertical form container spacing rows at `layout_gap_md` per ADR 0024.
#[derive(IntoElement)]
pub struct Form {
    appearance: Appearance,
    id: Option<ElementId>,
    children: Vec<AnyElement>,
}

impl Form {
    pub fn new(appearance: &Appearance) -> Self {
        Self {
            appearance: appearance.clone(),
            id: None,
            children: Vec::new(),
        }
    }

    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }
}

impl ParentElement for Form {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Form {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let form = div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(self.appearance.spatial().layout_gap_md())
            .children(self.children);
        if let Some(id) = self.id {
            form.id(id).test_support().role(Role::Form).into_any_element()
        } else {
            form.into_any_element()
        }
    }
}

/// Read-only committed value with explicit Edit mode toggle (DESIGN.md "Saved and editable values").
#[derive(IntoElement)]
pub struct InlineEdit {
    appearance: Appearance,
    id: ElementId,
    label: SharedString,
    value: SharedString,
    editing: bool,
    on_edit: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
    on_save: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
    on_cancel: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
    editor: Option<AnyElement>,
}

impl InlineEdit {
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
            editing: false,
            on_edit: None,
            on_save: None,
            on_cancel: None,
            editor: None,
        }
    }

    pub fn editing(mut self, editing: bool) -> Self {
        self.editing = editing;
        self
    }

    pub fn editor(mut self, editor: impl IntoElement) -> Self {
        self.editor = Some(editor.into_any_element());
        self
    }

    pub fn on_edit(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_edit = Some(Rc::new(handler));
        self
    }

    pub fn on_save(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_save = Some(Rc::new(handler));
        self
    }

    pub fn on_cancel(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_cancel = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for InlineEdit {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let s = a.spatial();
        let mut row = div()
            .id(self.id.clone())
            .test_support()
            .role(Role::Group)
            .aria_label(self.label)
            .w_full()
            .min_w_0()
            .flex()
            .flex_row()
            .items_center()
            .gap(s.gap_sm());
        if self.editing {
            if let Some(editor) = self.editor {
                row = row.child(div().flex_1().min_w_0().child(editor));
            }
            let mut save = Button::new(a, (self.id.clone(), "save"), "Save")
                .variant(ButtonVariant::Primary)
                .size(ControlSize::Sm);
            if let Some(handler) = self.on_save {
                save = save.on_click(move |ev, win, cx| handler(ev, win, cx));
            }
            let mut cancel = Button::new(a, (self.id, "cancel"), "Cancel")
                .variant(ButtonVariant::Ghost)
                .size(ControlSize::Sm);
            if let Some(handler) = self.on_cancel {
                cancel = cancel.on_click(move |ev, win, cx| handler(ev, win, cx));
            }
            row.child(save).child(cancel)
        } else {
            let mut edit = Button::new(a, (self.id, "edit"), "Edit")
                .variant(ButtonVariant::Ghost)
                .size(ControlSize::Sm);
            if let Some(handler) = self.on_edit {
                edit = edit.on_click(move |ev, win, cx| handler(ev, win, cx));
            }
            row.child(div().flex_1().min_w_0().child(Text::new(a, self.value)))
                .child(edit)
        }
    }
}

/// Masked secret display with explicit reveal toggle and copy action.
#[derive(IntoElement)]
pub struct SecretValue {
    appearance: Appearance,
    id: ElementId,
    value: SharedString,
    revealed: bool,
    on_toggle: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
    on_copy: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
}

impl SecretValue {
    pub fn new(
        appearance: &Appearance,
        id: impl Into<ElementId>,
        value: impl Into<SharedString>,
    ) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            value: value.into(),
            revealed: false,
            on_toggle: None,
            on_copy: None,
        }
    }

    pub fn revealed(mut self, revealed: bool) -> Self {
        self.revealed = revealed;
        self
    }

    pub fn on_toggle(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }

    pub fn on_copy(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_copy = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for SecretValue {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let s = a.spatial();
        let display: SharedString = if self.revealed {
            self.value
        } else {
            "••••••••••••".into()
        };
        let mut toggle = Button::new(
            a,
            (self.id.clone(), "toggle"),
            if self.revealed { "Hide" } else { "Reveal" },
        )
        .variant(ButtonVariant::Ghost)
        .size(ControlSize::Sm);
        if let Some(h) = self.on_toggle {
            toggle = toggle.on_click(move |ev, win, cx| h(ev, win, cx));
        }
        let mut row = div()
            .id(self.id.clone())
            .test_support()
            .w_full()
            .min_w_0()
            .px(s.inset_sm())
            .min_h(s.control_height_md())
            .rounded(a.radius())
            .border_1()
            .border_color(a.workspace_colors().edge.gpui())
            .bg(a.palette().sunken.gpui())
            .flex()
            .flex_row()
            .items_center()
            .gap(s.gap_sm())
            .child(div().flex_1().min_w_0().child(Text::new(a, display).role(TextRole::Code)))
            .child(toggle);
        if let Some(copy_handler) = self.on_copy {
            row = row.child(
                Button::new(a, (self.id, "copy"), "Copy")
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Sm)
                    .on_click(move |ev, win, cx| copy_handler(ev, win, cx)),
            );
        }
        row
    }
}

/// Accessible file selection control listing chosen files.
#[derive(IntoElement)]
pub struct FileInput {
    appearance: Appearance,
    id: ElementId,
    label: SharedString,
    files: Vec<SharedString>,
    on_pick: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
}

impl FileInput {
    pub fn new(appearance: &Appearance, id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            label: label.into(),
            files: Vec::new(),
            on_pick: None,
        }
    }

    pub fn files(mut self, files: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.files = files.into_iter().map(Into::into).collect();
        self
    }

    pub fn on_pick(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for FileInput {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let s = a.spatial();
        let mut pick = Button::new(a, (self.id.clone(), "pick"), self.label)
            .variant(ButtonVariant::Secondary);
        if let Some(handler) = self.on_pick {
            pick = pick.on_click(move |ev, win, cx| handler(ev, win, cx));
        }
        let summary: SharedString = if self.files.is_empty() {
            "No file selected".into()
        } else {
            self.files
                .iter()
                .map(SharedString::as_str)
                .collect::<Vec<_>>()
                .join(", ")
                .into()
        };
        div()
            .id(self.id)
            .test_support()
            .w_full()
            .min_w_0()
            .p(s.inset_sm())
            .rounded(a.radius())
            .border_1()
            .border_color(a.workspace_colors().edge.gpui())
            .flex()
            .flex_row()
            .items_center()
            .gap(s.gap_md())
            .child(pick)
            .child(div().flex_1().min_w_0().child(Text::new(a, summary).role(TextRole::Caption).muted(true)))
    }
}

/// Country code badge paired with a phone number field.
#[derive(IntoElement)]
pub struct PhoneInput {
    appearance: Appearance,
    id: ElementId,
    dial_code: SharedString,
    value: SharedString,
}

impl PhoneInput {
    pub fn new(
        appearance: &Appearance,
        id: impl Into<ElementId>,
        dial_code: impl Into<SharedString>,
        value: impl Into<SharedString>,
    ) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            dial_code: dial_code.into(),
            value: value.into(),
        }
    }
}

impl RenderOnce for PhoneInput {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let s = a.spatial();
        div()
            .id(self.id)
            .test_support()
            .min_h(s.control_height_md())
            .px(s.inset_sm())
            .rounded(a.radius())
            .border_1()
            .border_color(a.workspace_colors().edge.gpui())
            .bg(a.palette().canvas.gpui())
            .flex()
            .flex_row()
            .items_center()
            .gap(s.gap_sm())
            .child(Text::new(a, self.dial_code).role(TextRole::Code).muted(true))
            .child(div().w(px(1.)).h(s.icon_size_md()).bg(a.palette().border.gpui()))
            .child(Text::new(a, self.value).role(TextRole::Code))
    }
}

/// Segmented N-character one-time verification code input display.
#[derive(IntoElement)]
pub struct OneTimeCodeInput {
    appearance: Appearance,
    id: ElementId,
    length: usize,
    value: SharedString,
}

impl OneTimeCodeInput {
    pub fn new(appearance: &Appearance, id: impl Into<ElementId>, length: usize) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            length: length.clamp(4, 12),
            value: SharedString::default(),
        }
    }

    pub fn value(mut self, value: impl Into<SharedString>) -> Self {
        self.value = value.into();
        self
    }
}

impl RenderOnce for OneTimeCodeInput {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let s = a.spatial();
        let chars: Vec<char> = self.value.chars().collect();
        let mut row = div()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .flex()
            .flex_row()
            .items_center()
            .gap(s.gap_sm());
        for i in 0..self.length {
            let ch = chars.get(i).map(|c| c.to_string()).unwrap_or_default();
            row = row.child(
                div()
                    .w(s.control_height_md())
                    .h(s.control_height_md())
                    .rounded(a.radius())
                    .border_1()
                    .border_color(a.workspace_colors().edge.gpui())
                    .bg(a.palette().canvas.gpui())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Text::new(a, ch).role(TextRole::Code).medium(true)),
            );
        }
        row
    }
}

/// Segmented ISO civil date field (YYYY-MM-DD) sharing Base `Date`.
#[derive(IntoElement)]
pub struct DateField {
    appearance: Appearance,
    id: ElementId,
    value: Option<Date>,
}

impl DateField {
    pub fn new(appearance: &Appearance, id: impl Into<ElementId>, value: Option<Date>) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            value,
        }
    }
}

impl RenderOnce for DateField {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let s = a.spatial();
        let text: SharedString = self
            .value
            .map(|d| format!("{:04}-{:02}-{:02}", d.year(), d.month(), d.day()).into())
            .unwrap_or_else(|| "YYYY-MM-DD".into());
        div()
            .id(self.id)
            .test_support()
            .min_h(s.control_height_md())
            .px(s.inset_sm())
            .rounded(a.radius())
            .border_1()
            .border_color(a.workspace_colors().edge.gpui())
            .bg(a.palette().canvas.gpui())
            .flex()
            .items_center()
            .child(Text::new(a, text).role(TextRole::Code).muted(self.value.is_none()))
    }
}

/// Paired start and end `DateField` for civil date ranges.
#[derive(IntoElement)]
pub struct DateRangeField {
    appearance: Appearance,
    id: ElementId,
    range: DateRange,
}

impl DateRangeField {
    pub fn new(appearance: &Appearance, id: impl Into<ElementId>, range: DateRange) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            range,
        }
    }
}

impl RenderOnce for DateRangeField {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let s = a.spatial();
        div()
            .id(self.id.clone())
            .test_support()
            .role(Role::Group)
            .flex()
            .flex_row()
            .items_center()
            .gap(s.gap_sm())
            .child(DateField::new(a, (self.id.clone(), "start"), self.range.start))
            .child(Text::new(a, "–").muted(true))
            .child(DateField::new(a, (self.id, "end"), self.range.end))
    }
}

/// Segmented HH:MM time field respecting Density control heights.
#[derive(IntoElement)]
pub struct TimeField {
    appearance: Appearance,
    id: ElementId,
    hour: u8,
    minute: u8,
}

impl TimeField {
    pub fn new(appearance: &Appearance, id: impl Into<ElementId>, hour: u8, minute: u8) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            hour: hour.min(23),
            minute: minute.min(59),
        }
    }
}

impl RenderOnce for TimeField {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let s = a.spatial();
        let text: SharedString = format!("{:02}:{:02}", self.hour, self.minute).into();
        div()
            .id(self.id)
            .test_support()
            .min_h(s.control_height_md())
            .px(s.inset_sm())
            .rounded(a.radius())
            .border_1()
            .border_color(a.workspace_colors().edge.gpui())
            .bg(a.palette().canvas.gpui())
            .flex()
            .items_center()
            .child(Text::new(a, text).role(TextRole::Code))
    }
}

/// Paired start and end `TimeField` for time windows.
#[derive(IntoElement)]
pub struct TimeRangeField {
    appearance: Appearance,
    id: ElementId,
    start: (u8, u8),
    end: (u8, u8),
}

impl TimeRangeField {
    pub fn new(
        appearance: &Appearance,
        id: impl Into<ElementId>,
        start: (u8, u8),
        end: (u8, u8),
    ) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            start,
            end,
        }
    }
}

impl RenderOnce for TimeRangeField {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let s = a.spatial();
        div()
            .id(self.id.clone())
            .test_support()
            .role(Role::Group)
            .flex()
            .flex_row()
            .items_center()
            .gap(s.gap_sm())
            .child(TimeField::new(a, (self.id.clone(), "start"), self.start.0, self.start.1))
            .child(Text::new(a, "–").muted(true))
            .child(TimeField::new(a, (self.id, "end"), self.end.0, self.end.1))
    }
}

/// Discrete 1..=max star rating control with accessible value label.
#[derive(IntoElement)]
pub struct Rating {
    appearance: Appearance,
    id: ElementId,
    value: u8,
    max: u8,
}

impl Rating {
    pub fn new(appearance: &Appearance, id: impl Into<ElementId>, value: u8) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            value,
            max: 5,
        }
    }

    pub fn max(mut self, max: u8) -> Self {
        self.max = max.clamp(1, 10);
        self
    }
}

impl RenderOnce for Rating {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let value = self.value.min(self.max);
        let mut row = div()
            .id(self.id)
            .test_support()
            .aria_label(format!("{value} of {}", self.max))
            .flex()
            .flex_row()
            .items_center()
            .gap(a.spatial().gap_sm());
        for i in 1..=self.max {
            let filled = i <= value;
            row = row.child(
                a.text(TextRole::Body)
                    .text_color(if filled {
                        a.palette().ink.gpui()
                    } else {
                        a.palette().muted.gpui()
                    })
                    .child(if filled { "★" } else { "☆" }),
            );
        }
        row
    }
}

/// Dual-list source/target item transfer control.
#[derive(IntoElement)]
pub struct Transfer {
    appearance: Appearance,
    id: ElementId,
    source_title: SharedString,
    target_title: SharedString,
    source: Vec<SharedString>,
    target: Vec<SharedString>,
}

impl Transfer {
    pub fn new(
        appearance: &Appearance,
        id: impl Into<ElementId>,
        source: Vec<SharedString>,
        target: Vec<SharedString>,
    ) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            source_title: "Available".into(),
            target_title: "Selected".into(),
            source,
            target,
        }
    }

    pub fn titles(
        mut self,
        source: impl Into<SharedString>,
        target: impl Into<SharedString>,
    ) -> Self {
        self.source_title = source.into();
        self.target_title = target.into();
        self
    }
}

impl RenderOnce for Transfer {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let s = a.spatial();
        let p = a.palette();
        let pane = |title: SharedString, items: Vec<SharedString>| {
            let mut list = div()
                .flex_1()
                .min_w_0()
                .rounded(a.panel_radius())
                .border_1()
                .border_color(p.border.gpui())
                .bg(p.raised.gpui())
                .p(s.inset_sm())
                .flex()
                .flex_col()
                .gap(s.gap_sm())
                .child(
                    a.text(TextRole::Body)
                        .text_size(label_size(a))
                        .font_weight(FontWeight::MEDIUM)
                        .child(title),
                );
            for item in items {
                list = list.child(Text::new(a, item).role(TextRole::Caption));
            }
            list
        };
        div()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .w_full()
            .min_w_0()
            .flex()
            .flex_row()
            .gap(s.gap_md())
            .child(pane(self.source_title, self.source))
            .child(pane(self.target_title, self.target))
    }
}

/// Real-time or static audio level meter bar with semantic threshold tones.
#[derive(IntoElement)]
pub struct AudioMeter {
    appearance: Appearance,
    id: ElementId,
    level: f32,
    label: SharedString,
}

impl AudioMeter {
    pub fn new(appearance: &Appearance, id: impl Into<ElementId>, level: f32) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            level: if level.is_finite() { level.clamp(0., 1.) } else { 0. },
            label: "Audio level".into(),
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }
}

impl RenderOnce for AudioMeter {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let tone = if self.level >= 0.9 {
            Tone::Danger
        } else if self.level >= 0.7 {
            Tone::Warning
        } else {
            Tone::Success
        };
        let fill = feedback::colors(a, tone).foreground.gpui();
        div()
            .id(self.id)
            .test_support()
            .aria_label(self.label)
            .w_full()
            .h(px(8.))
            .rounded(px(9999.))
            .overflow_hidden()
            .bg(a.palette().sunken.gpui())
            .child(div().h_full().w(relative(self.level)).bg(fill))
    }
}

/// Microphone capture toggle paired with live `AudioMeter` and status text.
#[derive(IntoElement)]
pub struct VoiceInput {
    appearance: Appearance,
    id: ElementId,
    recording: bool,
    level: f32,
    on_toggle: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
}

impl VoiceInput {
    pub fn new(appearance: &Appearance, id: impl Into<ElementId>, recording: bool) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            recording,
            level: 0.,
            on_toggle: None,
        }
    }

    pub fn level(mut self, level: f32) -> Self {
        self.level = level;
        self
    }

    pub fn on_toggle(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for VoiceInput {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let s = a.spatial();
        let mut toggle = Button::new(
            a,
            (self.id.clone(), "mic"),
            if self.recording { "Stop recording" } else { "Start recording" },
        )
        .variant(if self.recording {
            ButtonVariant::Primary
        } else {
            ButtonVariant::Secondary
        })
        .tone(if self.recording { Tone::Danger } else { Tone::Neutral });
        if let Some(handler) = self.on_toggle {
            toggle = toggle.on_click(move |ev, win, cx| handler(ev, win, cx));
        }
        div()
            .id(self.id.clone())
            .test_support()
            .w_full()
            .min_w_0()
            .flex()
            .flex_row()
            .items_center()
            .gap(s.gap_md())
            .child(toggle)
            .child(div().flex_1().min_w_0().child(AudioMeter::new(a, (self.id, "meter"), self.level)))
    }
}

/// Inline Color Scheme and Density switcher bound directly to `Appearance`.
#[derive(IntoElement)]
pub struct AppearanceSwitch {
    appearance: Appearance,
    id: ElementId,
    on_scheme: Option<Rc<dyn Fn(Scheme, &mut Window, &mut App)>>,
    on_density: Option<Rc<dyn Fn(Density, &mut Window, &mut App)>>,
}

impl AppearanceSwitch {
    pub fn new(appearance: &Appearance, id: impl Into<ElementId>) -> Self {
        Self {
            appearance: appearance.clone(),
            id: id.into(),
            on_scheme: None,
            on_density: None,
        }
    }

    pub fn on_scheme(mut self, handler: impl Fn(Scheme, &mut Window, &mut App) + 'static) -> Self {
        self.on_scheme = Some(Rc::new(handler));
        self
    }

    pub fn on_density(mut self, handler: impl Fn(Density, &mut Window, &mut App) + 'static) -> Self {
        self.on_density = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for AppearanceSwitch {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let a = &self.appearance;
        let s = a.spatial();
        let active_scheme = a.scheme();
        let active_density = a.density();

        let mut row = div()
            .id(self.id.clone())
            .test_support()
            .role(Role::Group)
            .aria_label("Appearance")
            .flex()
            .flex_wrap()
            .items_center()
            .gap(s.gap_sm());

        for scheme in Scheme::ALL {
            let mut btn = Button::new(a, (self.id.clone(), scheme.key()), scheme.label())
                .size(ControlSize::Sm)
                .variant(if scheme == active_scheme {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Secondary
                });
            if let Some(cb) = &self.on_scheme {
                let cb = cb.clone();
                btn = btn.on_click(move |_, win, cx| cb(scheme, win, cx));
            }
            row = row.child(btn);
        }

        if let Some(cb) = self.on_density {
            for density in Density::ALL {
                let cb = cb.clone();
                row = row.child(
                    Button::new(a, (self.id.clone(), density.key()), density.label())
                        .size(ControlSize::Sm)
                        .variant(if density == active_density {
                            ButtonVariant::Primary
                        } else {
                            ButtonVariant::Ghost
                        })
                        .on_click(move |_, win, cx| cb(density, win, cx)),
                );
            }
        }
        row
    }
}
