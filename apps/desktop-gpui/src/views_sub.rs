//! Isolated `gpui-fast` retained sub-view entities so fine-grained notifications
//! (`notify_composer`, `notify_sidebar`, `notify_thread`, `notify_workbench`, `notify_titlebar`)
//! re-render ONLY the dirty pane while skipping unchanged panes via GPUI's retained view cache.

use crate::app::RedcodeDesktop;
use reddb_design_system_gpui::{
    ControlSize,
    base::{Button, ButtonVariant},
    gpui::*,
};

macro_rules! define_desktop_subview {
    ($name:ident, $render_fn:ident, with_window) => {
        pub struct $name {
            desktop: Entity<RedcodeDesktop>,
            _sub: Subscription,
        }

        impl $name {
            pub fn new(desktop: Entity<RedcodeDesktop>, cx: &mut Context<Self>) -> Self {
                let _sub = cx.observe(&desktop, |_, _, cx| cx.notify());
                Self { desktop, _sub }
            }
        }

        impl Render for $name {
            fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let perf_t0 = live_perf::is_enabled().then(std::time::Instant::now);
                let out = self.desktop.update(cx, |app, cx| {
                    let a = app.skin.clone();
                    app.$render_fn(&a, window, cx)
                });
                if let Some(t0) = perf_t0 {
                    live_perf::emit(format!(
                        "APP_SUBVIEW view={} us={}",
                        stringify!($name),
                        t0.elapsed().as_micros()
                    ));
                }
                out
            }
        }
    };
    ($name:ident, $render_fn:ident) => {
        pub struct $name {
            desktop: Entity<RedcodeDesktop>,
            _sub: Subscription,
        }

        impl $name {
            pub fn new(desktop: Entity<RedcodeDesktop>, cx: &mut Context<Self>) -> Self {
                let _sub = cx.observe(&desktop, |_, _, cx| cx.notify());
                Self { desktop, _sub }
            }
        }

        impl Render for $name {
            fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let perf_t0 = live_perf::is_enabled().then(std::time::Instant::now);
                let out = self.desktop.update(cx, |app, cx| {
                    let a = app.skin.clone();
                    app.$render_fn(&a, cx)
                });
                if let Some(t0) = perf_t0 {
                    live_perf::emit(format!(
                        "APP_SUBVIEW view={} us={}",
                        stringify!($name),
                        t0.elapsed().as_micros()
                    ));
                }
                out
            }
        }
    };
}

define_desktop_subview!(TitleBarView, render_titlebar_elem);
define_desktop_subview!(SidebarView, render_sessions_sidebar_panel);
define_desktop_subview!(ThreadTimelineView, render_thread_timeline_only);
define_desktop_subview!(ComposerView, render_composer_region, with_window);
define_desktop_subview!(WorkbenchView, render_workbench_pane);

/// Isolated virtualized thread message list view.
///
/// Uses `self.desktop.read(cx)` (zero render-time `.update()` mutations on `RedcodeDesktop`) so
/// wheel scrolling inside `gpui::list` never dirties `RedcodeDesktop`, `ComposerView`, or
/// `ThreadTimelineView`, allowing `gpui-fast`'s scroll layer to composite tiles directly.
pub struct ThreadListView {
    desktop: Entity<RedcodeDesktop>,
    _sub: Subscription,
}

impl ThreadListView {
    pub fn new(desktop: Entity<RedcodeDesktop>, cx: &mut Context<Self>) -> Self {
        let _sub = cx.observe(&desktop, |_, _, cx| cx.notify());
        Self { desktop, _sub }
    }
}

impl Render for ThreadListView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let perf_t0 = live_perf::is_enabled().then(std::time::Instant::now);
        let out = {
            let app = self.desktop.read(cx);
            let a = app.skin.clone();
            app.render_thread_list_only(&a, &self.desktop, cx)
        };
        if let Some(t0) = perf_t0 {
            live_perf::emit(format!(
                "APP_SUBVIEW view=ThreadListView us={}",
                t0.elapsed().as_micros()
            ));
        }
        out
    }
}

/// Isolated "Jump to latest" overlay button that only re-renders when `scrolled_up` flips
/// (`false <-> true`), avoiding per-wheel-tick notifications during continuous scrolling.
pub struct JumpToLatestView {
    desktop: WeakEntity<RedcodeDesktop>,
    list_state: ListState,
    scrolled_up: bool,
}

impl JumpToLatestView {
    pub fn new(desktop: WeakEntity<RedcodeDesktop>, list_state: ListState) -> Self {
        Self {
            desktop,
            list_state,
            scrolled_up: false,
        }
    }

    pub fn set_scrolled_up(&mut self, scrolled_up: bool, cx: &mut Context<Self>) {
        if self.scrolled_up != scrolled_up {
            self.scrolled_up = scrolled_up;
            cx.notify();
        }
    }
}

impl Render for JumpToLatestView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.scrolled_up {
            return div().into_any_element();
        }
        let Some(desktop) = self.desktop.upgrade() else {
            return div().into_any_element();
        };
        let a = desktop.read(cx).skin.clone();
        let list_state = self.list_state.clone();
        let weak_self = cx.entity().downgrade();
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(14.))
            .flex()
            .justify_center()
            .child(
                Button::new(&a, "thread-jump-to-latest", "Jump to latest")
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
                    .on_click(move |_, _, cx| {
                        list_state.set_follow_mode(FollowMode::Tail);
                        list_state.scroll_to_end();
                        let _ = weak_self.update(cx, |v, cx| v.set_scrolled_up(false, cx));
                    }),
            )
            .into_any_element()
    }
}
