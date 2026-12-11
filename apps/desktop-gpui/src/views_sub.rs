//! Isolated `gpui-fast` retained sub-view entities so fine-grained notifications
//! (`notify_composer`, `notify_sidebar`, `notify_thread`, `notify_workbench`, `notify_titlebar`)
//! re-render ONLY the dirty pane while skipping unchanged panes via GPUI's retained view cache.

use crate::app::RedcodeDesktop;
use reddb_design_system_gpui::gpui::*;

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
                self.desktop.update(cx, |app, cx| {
                    let a = app.skin.clone();
                    app.$render_fn(&a, window, cx)
                })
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
                self.desktop.update(cx, |app, cx| {
                    let a = app.skin.clone();
                    app.$render_fn(&a, cx)
                })
            }
        }
    };
}

define_desktop_subview!(TitleBarView, render_titlebar_elem);
define_desktop_subview!(SidebarView, render_sessions_sidebar_panel);
define_desktop_subview!(ThreadTimelineView, render_thread_timeline_only);
define_desktop_subview!(ComposerView, render_composer_region, with_window);
define_desktop_subview!(WorkbenchView, render_workbench_pane);
