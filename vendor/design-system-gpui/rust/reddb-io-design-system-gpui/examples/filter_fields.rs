use reddb_design_system_gpui::{
    base::{Appearance, ButtonStyle, ControlGroup, Field, Scheme},
    gpui::{
        AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
        Window, WindowBounds, WindowOptions,
        component::input::{InputEvent, InputState},
        div, open_window, px, size,
    },
};

const HELP: &str = "Use the repository name.";
const ERROR: &str = "Enter a project name before applying the filters to this list of worktrees.";

struct Filters {
    appearance: Appearance,
    project: Entity<InputState>,
    branch: Entity<InputState>,
    attempted: bool,
}

impl Filters {
    fn new(appearance: Appearance, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let project = cx.new(|cx| InputState::new(window, cx));
        let branch = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe(&project, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        Self {
            appearance,
            project,
            branch,
            attempted: false,
        }
    }
}

impl Render for Filters {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let a = &self.appearance;
        let mut project = Field::new(a, "project", "Project")
            .required("Required")
            .help(HELP);
        if self.attempted && self.project.read(cx).value().trim().is_empty() {
            project = project.error(ERROR);
        }
        let row = a.spacing().row();
        let apply = a
            .button("apply", "Apply filters", ButtonStyle::Primary, None)
            .on_click(cx.listener(|view, _, _, cx| {
                view.attempted = true;
                cx.notify();
            }));
        a.canvas().size_full().p(a.spacing().layout_gap()).child(
            ControlGroup::new(a, "filters", "Worktree filters")
                .align_start()
                .child(
                    div()
                        .flex_grow(1.)
                        .flex_basis(row * 7.)
                        .max_w_full()
                        .min_w_0()
                        .child(project.text_input(&self.project, cx)),
                )
                .child(
                    div()
                        .flex_grow(1.)
                        .flex_basis(row * 9.)
                        .min_w_0()
                        .max_w_full()
                        .flex()
                        .items_end()
                        .gap(a.small_gap())
                        .child(
                            div().flex_1().min_w_0().child(
                                Field::new(a, "branch", "Branch").text_input(&self.branch, cx),
                            ),
                        )
                        .child(apply),
                ),
        )
    }
}

fn main() {
    reddb_design_system_gpui::run(Scheme::Dark, |cx, a| {
        open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(880.), px(420.)), cx)),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Filters::new(a, window, cx)),
        )
        .unwrap();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use reddb_design_system_gpui::{
        Density,
        gpui::{
            self, ElementId, Focusable as _, HeadlessAppContext, Role, test::TestWindowExt as _,
        },
    };
    use std::sync::Arc;

    #[test]
    fn number_and_selection_keep_their_control_roles_inside_a_field() {
        use gpui::test::TestQueryExt as _;
        use reddb_design_system_gpui::base::{
            Combobox, NumberField, NumberFieldState, SelectOption,
        };

        struct FilterControls(Appearance, NumberFieldState, Combobox);
        impl Render for FilterControls {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .flex()
                    .flex_col()
                    .child(NumberField::in_field(
                        Field::new(&self.0, "limit", "Limit").error("Out of range"),
                        &self.1,
                    ))
                    .child(
                        self.2.selection().in_field(
                            Field::new(&self.0, "status", "Status").help("Filter worktrees"),
                        ),
                    )
            }
        }
        let mut app = HeadlessAppContext::with_asset_source(
            gpui::platform::current_platform(true).text_system(),
            Arc::new(reddb_design_system_gpui::Assets),
        );
        let (handle, _) = app.update(|cx| {
            let a = Appearance::initialize(cx, Scheme::Dark);
            open_window(
                WindowOptions {
                    show: false,
                    focus: false,
                    ..Default::default()
                },
                cx,
                |window, cx| {
                    cx.new(|cx| {
                        FilterControls(
                            a.clone(),
                            NumberFieldState::new(window, cx, Default::default()).unwrap(),
                            Combobox::new(&a, [SelectOption::new("ready", "Ready")], window, cx),
                        )
                    })
                },
            )
            .unwrap()
        });
        app.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(
                window
                    .find_all_by_role(Role::SpinButton)
                    .first()
                    .and_then(|control| control.label()),
                Some("Limit\nOut of range")
            );
            assert_eq!(
                window.find((ElementId::from("limit"), "error")).label(),
                Some("Out of range")
            );
            assert_eq!(
                window.find("status").label(),
                Some("Status\nFilter worktrees")
            );
            assert_eq!(window.find("status").role(), Some(Role::ComboBox));
        })
        .unwrap();
    }

    #[test]
    fn validation_wrap_and_focus_follow_the_field() {
        let mut app = HeadlessAppContext::with_asset_source(
            gpui::platform::current_platform(true).text_system(),
            Arc::new(reddb_design_system_gpui::Assets),
        );
        for width in [900., 260.] {
            let (handle, view) = app.update(|cx| {
                let a = Appearance::initialize(cx, Scheme::Dark);
                open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::centered(
                            None,
                            size(px(width), px(550.)),
                            cx,
                        )),
                        show: false,
                        focus: false,
                        ..Default::default()
                    },
                    cx,
                    |window, cx| cx.new(|cx| Filters::new(a, window, cx)),
                )
                .unwrap()
            });
            app.update_window(handle, |_, w, cx| {
                let id = ElementId::from("project");
                for density in Density::ALL {
                    view.update(cx, |v, cx| {
                        v.appearance = v.appearance.region(Some(density));
                        v.attempted = false;
                        v.project.update(cx, |input, cx| input.set_value("", w, cx));
                        cx.notify();
                    });
                    w.render_frame(cx);
                    w.click((id.clone(), "label"), cx);
                    assert!(view.read(cx).project.focus_handle(cx).is_focused(w));
                    w.press("tab", cx);
                    assert!(view.read(cx).branch.focus_handle(cx).is_focused(w));
                    w.press("tab", cx);
                    assert_eq!(w.find("apply").focused(), Some(true));
                    w.press("enter", cx);
                    w.render_frame(cx);
                    let error = w.find((id.clone(), "error"));
                    assert_eq!(error.role(), Some(Role::Alert));
                    assert_eq!(error.label(), Some(ERROR));
                    let message = error.bounds();
                    let project = w.find("project");
                    assert_eq!(
                        project.label(),
                        Some(format!("Project\nRequired\n{HELP}\n{ERROR}").as_str())
                    );
                    let branch = w.find("branch").bounds();
                    let button = w.find("apply").bounds();
                    assert!((branch.bottom() - button.bottom()).abs() <= px(1.));
                    if width < 300. {
                        assert!(branch.top() >= message.bottom());
                    } else {
                        assert!((branch.top() - project.bounds().top()).abs() <= px(1.));
                    }
                    assert!(button.right() <= w.viewport_size().width);
                    w.click((id.clone(), "label"), cx);
                    w.input("design-system", cx);
                    w.render_frame(cx);
                    assert_eq!(
                        w.find("project").label(),
                        Some(format!("Project\nRequired\n{HELP}").as_str())
                    );
                }
            })
            .unwrap();
        }
    }
}
