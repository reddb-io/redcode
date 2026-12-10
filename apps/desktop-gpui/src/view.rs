//! RedCode Desktop native GPUI view — faithful 3-pane IDE layout (Icon Rail, Sessions Tree,
//! calm editorial Thread Timeline with collapsed work summaries, floating Composer dock, and
//! collapsible Right Inspector for Review/Diff/Terminal/Workers).

use crate::app::{InterruptSession, RedcodeDesktop, RefreshAll, SendPrompt};
use crate::daemon::format_terminal_lines;
use crate::diff::parse_unified_patch;
use crate::forms::{extract_checkpoint_details, option_is_recommended};
use crate::markdown::render_markdown_body;
use crate::state::{
    ConnectionState, InspectorTab, Page, SidebarMode, TimelineEntry, build_tunnel_connect_command,
    directory_basename, format_relative_age, group_sessions_by_project, harness_driver_label,
    monogram, online_worker_count, project_timeline, session_display_title, truncate_chars,
    tunnel_worker_count,
};
use redcode_client::{FormField, FormInfo, PermissionReply};
use reddb_design_system_gpui::{
    Appearance, ControlSize, Density, MotionLevel, Scheme, TextRole,
    app::{ApprovalPrompt, CommandPalette, Diff, OpenCommandPalette, Pill, PropertyPanel},
    base::{
        Badge, Button, ButtonVariant, Card, EmptyState, Eyebrow, Heading, StatusIndicator, Text,
        Tone,
    },
    data::TerminalSession,
    gpui::{
        component::{TitleBar, input::Input},
        prelude::FluentBuilder as _,
        *,
    },
};

/// Calm dark/light surfaces matching RedCode Desktop's exact visual hierarchy.
struct ChromeColors {
    rail_bg: Hsla,
    sidebar_bg: Hsla,
    canvas_bg: Hsla,
    inspector_bg: Hsla,
    composer_bg: Hsla,
    surface_active: Hsla,
    surface_hover: Hsla,
    hairline: Hsla,
    composer_border: Hsla,
    ink: Hsla,
    muted: Hsla,
    faint: Hsla,
    brand: Hsla,
    success: Hsla,
    danger: Hsla,
}

impl ChromeColors {
    fn for_scheme(a: &Appearance) -> Self {
        let p = a.palette();
        match a.scheme() {
            Scheme::Dark => Self {
                rail_bg: rgb(0x090a0d).into(),
                sidebar_bg: rgb(0x0d0f14).into(),
                canvas_bg: rgb(0x13151b).into(),
                inspector_bg: rgb(0x101218).into(),
                composer_bg: rgb(0x181b23).into(),
                surface_active: rgb(0x1d202a).into(),
                surface_hover: rgb(0x161922).into(),
                hairline: rgb(0x20232d).into(),
                composer_border: rgb(0x2f3340).into(),
                ink: rgb(0xe6e8f0).into(),
                muted: rgb(0x8e95a6).into(),
                faint: rgb(0x5e6474).into(),
                brand: rgb(0xff2056).into(),
                success: rgb(0x4ade80).into(),
                danger: rgb(0xf87171).into(),
            },
            Scheme::Light => Self {
                rail_bg: p.sunken.gpui(),
                sidebar_bg: p.navigation.gpui(),
                canvas_bg: p.canvas.gpui(),
                inspector_bg: p.sunken.gpui(),
                composer_bg: p.raised.gpui(),
                surface_active: p.selected.gpui(),
                surface_hover: p.hover.gpui(),
                hairline: p.border.gpui(),
                composer_border: p.border.gpui(),
                ink: p.ink.gpui(),
                muted: p.muted.gpui(),
                faint: p.muted.gpui(),
                brand: p.primary.gpui(),
                success: p.success.gpui(),
                danger: p.danger.gpui(),
            },
        }
    }
}

impl Render for RedcodeDesktop {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let a = self.skin.clone();
        let c = ChromeColors::for_scheme(&a);
        let palette_actions = self.build_palette_actions(cx);
        let palette_entity = cx.entity().downgrade();

        let main_body = match self.page {
            Page::Threads => self.render_workspace(&a, &c, cx),
            Page::Workers => self.render_workers_page(&a, &c, cx),
            Page::Harnesses => self.render_harnesses_page(&a, &c, cx),
            Page::Connection => self.render_settings_page(&a, &c, cx),
        };

        div()
            .size_full()
            .bg(c.canvas_bg)
            .text_color(c.ink)
            .font_family(a.sans_family())
            .flex()
            .flex_col()
            .on_action(cx.listener(|app, _: &SendPrompt, window, cx| {
                app.send_prompt(window, cx);
            }))
            .on_action(cx.listener(|app, _: &RefreshAll, window, cx| {
                app.refresh_all(window, cx);
            }))
            .on_action(cx.listener(|app, _: &OpenCommandPalette, _, cx| {
                app.palette_open = !app.palette_open;
                cx.notify();
            }))
            .on_action(cx.listener(|app, _: &InterruptSession, window, cx| {
                if app.palette_open {
                    app.palette_open = false;
                    cx.notify();
                } else {
                    app.interrupt_active_session(window, cx);
                }
            }))
            .child(self.render_titlebar(&a, &c, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_row()
                    .child(self.render_icon_rail(&c, cx))
                    .when(self.page == Page::Threads && self.sidebar_open, |row| {
                        row.child(self.render_sessions_sidebar(&a, &c, cx))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .when_some(self.status_banner.clone(), |col, msg| {
                                col.child(self.render_subtle_banner(&c, msg, cx))
                            })
                            .child(main_body),
                    ),
            )
            .child(
                CommandPalette::new(
                    &a,
                    "redcode-command-palette",
                    "Redcode Commands",
                    palette_actions,
                    self.palette_open,
                    move |open, _, cx| {
                        let _ = palette_entity.update(cx, |app, cx| {
                            app.palette_open = open;
                            cx.notify();
                        });
                    },
                )
                .placeholder("Type a command or jump to a session…"),
            )
    }
}

impl RedcodeDesktop {
    fn render_subtle_banner(
        &self,
        c: &ChromeColors,
        msg: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let disconnected = matches!(self.connection, ConnectionState::Disconnected(_));
        div()
            .flex_none()
            .px_4()
            .py(px(6.))
            .bg(c.surface_active)
            .border_b_1()
            .border_color(c.hairline)
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(div().text_size(px(12.)).text_color(c.muted).child(msg))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .when(disconnected, |bar| {
                        bar.child(
                            div()
                                .id("banner-start-daemon")
                                .px_2()
                                .py(px(2.))
                                .rounded(px(4.))
                                .bg(c.brand)
                                .text_size(px(11.))
                                .text_color(rgb(0xffffff))
                                .cursor_pointer()
                                .on_click(cx.listener(|app, _, window, cx| {
                                    app.start_local_daemon(window, cx);
                                }))
                                .child(if self.starting_daemon {
                                    "Starting…"
                                } else {
                                    "Start Daemon"
                                }),
                        )
                    })
                    .child(
                        div()
                            .id("banner-dismiss")
                            .px_1()
                            .text_size(px(11.))
                            .text_color(c.faint)
                            .cursor_pointer()
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.status_banner = None;
                                cx.notify();
                            }))
                            .child("×"),
                    ),
            )
            .into_any_element()
    }

    fn render_titlebar(
        &self,
        a: &Appearance,
        c: &ChromeColors,
        cx: &mut Context<Self>,
    ) -> TitleBar {
        let mut tabs_strip = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .overflow_hidden();

        for tab_id in &self.open_tabs {
            let Some(session) = self.sessions.iter().find(|s| &s.id == tab_id) else {
                continue;
            };
            let active = self.page == Page::Threads
                && self.selected_session_id.as_deref() == Some(tab_id.as_str());
            let title = truncate_chars(&session_display_title(session), 22);
            let sid_select = tab_id.clone();
            let sid_close = tab_id.clone();

            tabs_strip = tabs_strip.child(
                div()
                    .id(SharedString::from(format!("tab-{tab_id}")))
                    .h_full()
                    .max_w(px(195.))
                    .px(px(10.))
                    .border_r_1()
                    .border_color(c.hairline)
                    .bg(if active { c.canvas_bg } else { c.rail_bg })
                    .hover(|s| s.bg(if active { c.canvas_bg } else { c.surface_hover }))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .cursor_pointer()
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.select_session(sid_select.clone(), window, cx);
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_size(px(11.5))
                            .font_weight(if active {
                                FontWeight::MEDIUM
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if active { c.ink } else { c.muted })
                            .child(title),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("tab-close-{tab_id}")))
                            .px(px(3.))
                            .rounded(px(3.))
                            .text_size(px(11.))
                            .text_color(c.faint)
                            .hover(|s| s.text_color(c.ink).bg(c.surface_active))
                            .cursor_pointer()
                            .on_click(cx.listener(move |app, _, window, cx| {
                                cx.stop_propagation();
                                app.close_tab(&sid_close, window, cx);
                            }))
                            .child("×"),
                    ),
            );
        }

        // Subtle `+` new tab trigger
        tabs_strip = tabs_strip.child(
            div()
                .id("titlebar-new-tab")
                .px(px(9.))
                .h_full()
                .flex()
                .items_center()
                .text_size(px(13.))
                .text_color(c.muted)
                .hover(|s| s.text_color(c.ink).bg(c.surface_hover))
                .cursor_pointer()
                .on_click(cx.listener(|app, _, window, cx| {
                    app.create_session_in(None, None, window, cx);
                }))
                .child("+"),
        );

        let scheme_glyph = match a.scheme() {
            Scheme::Dark => "☀",
            Scheme::Light => "☾",
        };

        TitleBar::new()
            .h(px(34.))
            .bg(c.rail_bg)
            .border_color(c.hairline)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .child(
                        // Compact Brand icon matching Screenshot 2
                        div()
                            .w(px(50.))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .size(px(18.))
                                    .rounded(px(4.))
                                    .bg(c.brand)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(11.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(0xffffff))
                                    .child("R"),
                            ),
                    )
                    .child(
                        div()
                            .id("titlebar-toggle-sidebar")
                            .px(px(8.))
                            .h_full()
                            .flex()
                            .items_center()
                            .border_r_1()
                            .border_color(c.hairline)
                            .text_size(px(12.))
                            .text_color(if self.sidebar_open { c.ink } else { c.muted })
                            .hover(|s| s.bg(c.surface_hover))
                            .cursor_pointer()
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.sidebar_open = !app.sidebar_open;
                                cx.notify();
                            }))
                            .child("◧"),
                    )
                    .child(tabs_strip),
            )
            .child(
                div()
                    .mr_2()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .child(
                        div()
                            .id("titlebar-cmd-k")
                            .px(px(7.))
                            .py(px(3.))
                            .rounded(px(4.))
                            .text_size(px(11.))
                            .text_color(c.muted)
                            .hover(|s| s.text_color(c.ink).bg(c.surface_hover))
                            .cursor_pointer()
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.palette_open = true;
                                cx.notify();
                            }))
                            .child("Ctrl+K"),
                    )
                    .child(
                        div()
                            .id("titlebar-toggle-inspector")
                            .px(px(7.))
                            .py(px(3.))
                            .rounded(px(4.))
                            .text_size(px(12.))
                            .text_color(if self.inspector_open { c.ink } else { c.muted })
                            .hover(|s| s.bg(c.surface_hover))
                            .cursor_pointer()
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.inspector_open = !app.inspector_open;
                                cx.notify();
                            }))
                            .child("◨"),
                    )
                    .child(
                        div()
                            .id("titlebar-scheme")
                            .px(px(7.))
                            .py(px(3.))
                            .rounded(px(4.))
                            .text_size(px(12.))
                            .text_color(c.muted)
                            .hover(|s| s.text_color(c.ink).bg(c.surface_hover))
                            .cursor_pointer()
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.toggle_scheme(cx);
                            }))
                            .child(scheme_glyph),
                    ),
            )
    }

    fn render_icon_rail(&self, c: &ChromeColors, cx: &mut Context<Self>) -> AnyElement {
        let conn_dot = match self.connection {
            ConnectionState::Connected(_) => c.success,
            ConnectionState::Connecting => c.muted,
            ConnectionState::Disconnected(_) => c.danger,
        };

        let rail_btn = |id: &'static str,
                        glyph: &'static str,
                        label: &'static str,
                        active: bool,
                        dot: Option<Hsla>,
                        page: Page,
                        cx: &mut Context<Self>| {
            div()
                .id(id)
                .w(px(42.))
                .py(px(7.))
                .rounded(px(6.))
                .bg(if active {
                    c.surface_active
                } else {
                    transparent_black()
                })
                .hover(|s| s.bg(c.surface_hover))
                .cursor_pointer()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(2.))
                .on_click(cx.listener(move |app, _, _, cx| {
                    app.page = page;
                    cx.notify();
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(3.))
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(if active { c.ink } else { c.muted })
                                .child(glyph),
                        )
                        .when_some(dot, |row, col| {
                            row.child(div().size(px(5.)).rounded_full().bg(col))
                        }),
                )
                .child(
                    div()
                        .text_size(px(9.5))
                        .text_color(if active { c.ink } else { c.faint })
                        .child(label),
                )
        };

        div()
            .flex_none()
            .w(px(50.))
            .h_full()
            .bg(c.rail_bg)
            .border_r_1()
            .border_color(c.hairline)
            .py(px(8.))
            .flex()
            .flex_col()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .child(rail_btn(
                        "rail-home",
                        "⌂",
                        "Home",
                        self.page == Page::Threads,
                        None,
                        Page::Threads,
                        cx,
                    ))
                    .child(rail_btn(
                        "rail-server",
                        "⌸",
                        "Server",
                        self.page == Page::Workers,
                        Some(conn_dot),
                        Page::Workers,
                        cx,
                    ))
                    .child(rail_btn(
                        "rail-agents",
                        "✦",
                        "Agents",
                        self.page == Page::Harnesses,
                        None,
                        Page::Harnesses,
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .child(rail_btn(
                        "rail-settings",
                        "⚙",
                        "Settings",
                        self.page == Page::Connection,
                        None,
                        Page::Connection,
                        cx,
                    )),
            )
            .into_any_element()
    }

    fn render_sessions_sidebar(
        &self,
        _a: &Appearance,
        c: &ChromeColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let filter = self.session_filter_input.read(cx).value().to_string();
        let groups = group_sessions_by_project(&self.sessions, &filter);

        // Top filter bar + compact `+` new session trigger
        let search_row = div()
            .flex_none()
            .px(px(10.))
            .pt(px(10.))
            .pb(px(6.))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(px(28.))
                    .px(px(8.))
                    .rounded(px(6.))
                    .bg(c.composer_bg)
                    .border_1()
                    .border_color(c.hairline)
                    .flex()
                    .items_center()
                    .child(
                        Input::new(&self.session_filter_input)
                            .appearance(false)
                            .w_full()
                            .text_size(px(12.)),
                    ),
            )
            .child(
                div()
                    .id("sidebar-quick-new")
                    .size(px(28.))
                    .rounded(px(6.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(15.))
                    .text_color(c.muted)
                    .hover(|s| s.text_color(c.ink).bg(c.surface_active))
                    .cursor_pointer()
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.create_session_in(None, None, window, cx);
                    }))
                    .child("+"),
            );

        // Mode switcher: By attention | By project
        let mode_bar = div()
            .flex_none()
            .px(px(10.))
            .pb(px(6.))
            .border_b_1()
            .border_color(c.hairline)
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .id("mode-attention")
                    .pb(px(4.))
                    .border_b_2()
                    .border_color(if self.sidebar_mode == SidebarMode::Attention {
                        c.ink
                    } else {
                        transparent_black()
                    })
                    .text_size(px(11.5))
                    .font_weight(if self.sidebar_mode == SidebarMode::Attention {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if self.sidebar_mode == SidebarMode::Attention {
                        c.ink
                    } else {
                        c.muted
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.sidebar_mode = SidebarMode::Attention;
                        cx.notify();
                    }))
                    .child("By attention"),
            )
            .child(
                div()
                    .id("mode-project")
                    .pb(px(4.))
                    .border_b_2()
                    .border_color(if self.sidebar_mode == SidebarMode::ByProject {
                        c.ink
                    } else {
                        transparent_black()
                    })
                    .text_size(px(11.5))
                    .font_weight(if self.sidebar_mode == SidebarMode::ByProject {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if self.sidebar_mode == SidebarMode::ByProject {
                        c.ink
                    } else {
                        c.muted
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.sidebar_mode = SidebarMode::ByProject;
                        cx.notify();
                    }))
                    .child("By project"),
            );

        let mut list = div()
            .id("sidebar-tree-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(8.))
            .py(px(8.))
            .flex()
            .flex_col()
            .gap(px(4.));

        if self.sessions.is_empty() {
            list = list.child(
                div()
                    .px_2()
                    .py_3()
                    .text_size(px(12.))
                    .text_color(c.faint)
                    .child("No sessions yet"),
            );
        } else if self.sidebar_mode == SidebarMode::ByProject {
            // Section header: Projects
            list = list.child(
                div()
                    .px(px(6.))
                    .pb(px(2.))
                    .text_size(px(10.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c.faint)
                    .child("Projects"),
            );

            // Primary projects (more than 1 session or first 4 groups)
            let primary_count = groups
                .iter()
                .filter(|g| g.sessions.len() > 1)
                .count()
                .clamp(1, groups.len());
            let (primary, rest) = groups.split_at(primary_count.min(groups.len()));

            for (g_idx, group) in primary.iter().enumerate() {
                let collapsed = self.collapsed_projects.contains(&group.directory);
                let show_all = self.expanded_projects.contains(&group.directory);
                let dir_toggle = group.directory.clone();
                let dir_new = group.directory.clone();
                let dir_more = group.directory.clone();

                list = list.child(
                    div()
                        .id(SharedString::from(format!("proj-hdr-{g_idx}")))
                        .px(px(6.))
                        .py(px(4.))
                        .rounded(px(5.))
                        .hover(|s| s.bg(c.surface_hover))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(6.))
                        .cursor_pointer()
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.toggle_project_collapsed(dir_toggle.clone(), cx);
                        }))
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .text_size(px(10.))
                                        .text_color(c.faint)
                                        .child(if collapsed { "›" } else { "⌄" }),
                                )
                                .child(
                                    div()
                                        .size(px(16.))
                                        .rounded(px(4.))
                                        .bg(c.surface_active)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(9.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(c.muted)
                                        .child(group.monogram.clone()),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(c.ink)
                                        .child(truncate_chars(&group.label, 22)),
                                ),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("proj-add-{g_idx}")))
                                .px(px(4.))
                                .rounded(px(3.))
                                .text_size(px(12.))
                                .text_color(c.faint)
                                .hover(|s| s.text_color(c.ink).bg(c.surface_active))
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    cx.stop_propagation();
                                    app.create_session_in(Some(dir_new.clone()), None, window, cx);
                                }))
                                .child("+"),
                        ),
                );

                if !collapsed {
                    let visible_limit = if show_all { group.sessions.len() } else { 5 };
                    for session in group.sessions.iter().take(visible_limit) {
                        let sid = session.id.clone();
                        let active = self.selected_session_id.as_deref() == Some(sid.as_str());
                        let title = truncate_chars(&session_display_title(session), 27);
                        let age = format_relative_age(
                            session.time.as_ref().and_then(|t| t.updated.or(t.created)),
                        );

                        list = list.child(
                            div()
                                .id(SharedString::from(format!("ses-row-{sid}")))
                                .pl(px(22.))
                                .pr(px(8.))
                                .py(px(5.))
                                .rounded(px(5.))
                                .bg(if active {
                                    c.surface_active
                                } else {
                                    transparent_black()
                                })
                                .hover(|s| {
                                    s.bg(if active {
                                        c.surface_active
                                    } else {
                                        c.surface_hover
                                    })
                                })
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(6.))
                                .cursor_pointer()
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.select_session(sid.clone(), window, cx);
                                }))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .text_size(px(12.))
                                        .font_weight(if active {
                                            FontWeight::MEDIUM
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .text_color(if active { c.ink } else { c.muted })
                                        .child(title),
                                )
                                .when(!age.is_empty(), |row| {
                                    row.child(
                                        div().text_size(px(10.5)).text_color(c.faint).child(age),
                                    )
                                }),
                        );
                    }
                    if group.sessions.len() > 5 {
                        let extra = group.sessions.len() - 5;
                        list = list.child(
                            div()
                                .id(SharedString::from(format!("proj-more-{g_idx}")))
                                .pl(px(22.))
                                .py(px(3.))
                                .text_size(px(11.))
                                .text_color(c.faint)
                                .hover(|s| s.text_color(c.muted))
                                .cursor_pointer()
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    app.toggle_project_show_all(dir_more.clone(), cx);
                                }))
                                .child(if show_all {
                                    "Show less".into()
                                } else {
                                    format!("Show more {extra}")
                                }),
                        );
                    }
                }
            }

            // Recents section for remaining single-session / scratch directories (just like Screenshot 2!)
            if !rest.is_empty() {
                list = list.child(
                    div()
                        .pt(px(10.))
                        .px(px(6.))
                        .pb(px(2.))
                        .text_size(px(10.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.faint)
                        .child("Recents"),
                );
                for group in rest.iter().take(12) {
                    for session in &group.sessions {
                        let sid = session.id.clone();
                        let active = self.selected_session_id.as_deref() == Some(sid.as_str());
                        let title = truncate_chars(&session_display_title(session), 24);
                        let sub = truncate_chars(&group.label, 26);
                        let age = format_relative_age(
                            session.time.as_ref().and_then(|t| t.updated.or(t.created)),
                        );

                        list = list.child(
                            div()
                                .id(SharedString::from(format!("rec-{sid}")))
                                .px(px(6.))
                                .py(px(5.))
                                .rounded(px(5.))
                                .bg(if active {
                                    c.surface_active
                                } else {
                                    transparent_black()
                                })
                                .hover(|s| s.bg(c.surface_hover))
                                .flex()
                                .items_start()
                                .gap(px(8.))
                                .cursor_pointer()
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.select_session(sid.clone(), window, cx);
                                }))
                                .child(
                                    div()
                                        .mt(px(2.))
                                        .size(px(16.))
                                        .rounded(px(4.))
                                        .bg(c.surface_active)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(9.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(c.muted)
                                        .child(monogram(&group.label)),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap(px(4.))
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .overflow_hidden()
                                                        .text_size(px(11.5))
                                                        .text_color(if active { c.ink } else { c.muted })
                                                        .child(title),
                                                )
                                                .when(!age.is_empty(), |r| {
                                                    r.child(
                                                        div()
                                                            .text_size(px(10.))
                                                            .text_color(c.faint)
                                                            .child(age),
                                                    )
                                                }),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(c.faint)
                                                .child(sub),
                                        ),
                                ),
                        );
                    }
                }
            }
        } else {
            // Flat chronological list ("By attention")
            let needle = filter.trim().to_lowercase();
            for session in &self.sessions {
                let title_full = session_display_title(session);
                if !needle.is_empty()
                    && !title_full.to_lowercase().contains(&needle)
                    && !session.location.directory.to_lowercase().contains(&needle)
                {
                    continue;
                }
                let sid = session.id.clone();
                let active = self.selected_session_id.as_deref() == Some(sid.as_str());
                let dir_name = directory_basename(&session.location.directory);
                let age = format_relative_age(
                    session.time.as_ref().and_then(|t| t.updated.or(t.created)),
                );

                list = list.child(
                    div()
                        .id(SharedString::from(format!("att-{sid}")))
                        .px(px(8.))
                        .py(px(6.))
                        .rounded(px(5.))
                        .bg(if active {
                            c.surface_active
                        } else {
                            transparent_black()
                        })
                        .hover(|s| s.bg(c.surface_hover))
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .cursor_pointer()
                        .on_click(cx.listener(move |app, _, window, cx| {
                            app.select_session(sid.clone(), window, cx);
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(12.))
                                        .text_color(if active { c.ink } else { c.muted })
                                        .child(truncate_chars(&title_full, 26)),
                                )
                                .when(!age.is_empty(), |r| {
                                    r.child(div().text_size(px(10.)).text_color(c.faint).child(age))
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(c.faint)
                                .child(truncate_chars(&dir_name, 26)),
                        ),
                );
            }
        }

        div()
            .flex_none()
            .w(px(252.))
            .h_full()
            .bg(c.sidebar_bg)
            .border_r_1()
            .border_color(c.hairline)
            .flex()
            .flex_col()
            .child(search_row)
            .child(mode_bar)
            .child(list)
            .into_any_element()
    }

    fn render_workspace(
        &self,
        a: &Appearance,
        c: &ChromeColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_row()
            .child(self.render_thread_pane(a, c, cx))
            .when(self.inspector_open, |row| {
                row.child(self.render_inspector_pane(a, c, cx))
            })
            .into_any_element()
    }

    fn render_thread_pane(
        &self,
        a: &Appearance,
        c: &ChromeColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let current = self
            .selected_session_id
            .as_deref()
            .and_then(|id| self.sessions.iter().find(|s| s.id == id));

        let Some(session) = current else {
            return div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    EmptyState::new(a, "no-session-selected", "No session selected").description(
                        "Pick a session from the sidebar or press + to start a new thread.",
                    ),
                )
                .into_any_element();
        };

        let agent = session.agent.clone().unwrap_or_else(|| "build".into());
        let model_label = session
            .model
            .as_ref()
            .and_then(|m| m.model_id.clone())
            .unwrap_or_else(|| "Default model".into());
        let cost_label = session
            .cost
            .filter(|v| *v > 0.0001)
            .map(|v| format!("${v:.2}"));
        let project_name = directory_basename(&session.location.directory);
        let diff_count = self.active_session.diffs.len();

        // Compact 36px quiet toolbar matching Screenshot 2
        let toolbar = div()
            .flex_none()
            .h(px(36.))
            .px(px(16.))
            .border_b_1()
            .border_color(c.hairline)
            .bg(c.canvas_bg)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c.ink)
                            .child(agent.clone()),
                    )
                    .when_some(cost_label, |row, cost| {
                        row.child(div().text_size(px(11.5)).text_color(c.muted).child(cost))
                    })
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(c.faint)
                            .child(truncate_chars(&session_display_title(session), 34)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        div()
                            .id("tb-changes")
                            .px(px(8.))
                            .py(px(3.))
                            .rounded(px(5.))
                            .bg(
                                if self.inspector_open && self.inspector_tab == InspectorTab::Changes
                                {
                                    c.surface_active
                                } else {
                                    transparent_black()
                                },
                            )
                            .hover(|s| s.bg(c.surface_hover))
                            .text_size(px(11.5))
                            .text_color(c.muted)
                            .cursor_pointer()
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.open_inspector(InspectorTab::Changes, cx);
                            }))
                            .child(if diff_count > 0 {
                                format!("Review ({diff_count})")
                            } else {
                                "Review".into()
                            }),
                    )
                    .child(
                        div()
                            .id("tb-terminal")
                            .px(px(8.))
                            .py(px(3.))
                            .rounded(px(5.))
                            .bg(
                                if self.inspector_open
                                    && self.inspector_tab == InspectorTab::Terminal
                                {
                                    c.surface_active
                                } else {
                                    transparent_black()
                                },
                            )
                            .hover(|s| s.bg(c.surface_hover))
                            .text_size(px(11.5))
                            .text_color(c.muted)
                            .cursor_pointer()
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.open_inspector(InspectorTab::Terminal, cx);
                            }))
                            .child("Terminal"),
                    )
                    .child(
                        div()
                            .id("tb-stop")
                            .px(px(8.))
                            .py(px(3.))
                            .rounded(px(5.))
                            .hover(|s| s.bg(c.surface_hover).text_color(c.danger))
                            .text_size(px(11.5))
                            .text_color(c.faint)
                            .cursor_pointer()
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.interrupt_active_session(window, cx);
                            }))
                            .child("Stop"),
                    ),
            );

        // Editorial centered timeline column
        let projected = project_timeline(&self.active_session.messages);
        let mut column = div()
            .w_full()
            .max_w(px(740.))
            .mx_auto()
            .flex()
            .flex_col()
            .gap(px(18.));

        if self.active_session.loading && projected.is_empty() {
            column = column.child(
                div()
                    .text_size(px(13.))
                    .text_color(c.muted)
                    .child("Loading conversation…"),
            );
        } else if projected.is_empty() {
            column = column.child(
                div()
                    .py_8()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c.ink)
                            .child(session_display_title(session)),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(c.muted)
                            .child("Ask anything below with Ctrl+Enter."),
                    ),
            );
        } else {
            for entry in projected {
                match entry {
                    TimelineEntry::User { text } => {
                        column = column.child(
                            div()
                                .w_full()
                                .py(px(4.))
                                .flex()
                                .items_start()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .pt(px(1.))
                                        .text_size(px(13.))
                                        .text_color(c.faint)
                                        .child(">"),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(13.5))
                                        .line_height(px(21.))
                                        .text_color(c.ink)
                                        .child(text),
                                ),
                        );
                    }
                    TimelineEntry::WorkSummary {
                        id,
                        summary,
                        failed_count,
                        steps,
                    } => {
                        let expanded = self.expanded_work.contains(&id);
                        let toggle_id = id.clone();
                        let mut work_col = div().w_full().flex().flex_col().gap(px(6.)).child(
                            div()
                                .id(SharedString::from(format!("work-{id}")))
                                .py(px(2.))
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .cursor_pointer()
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    app.toggle_work_expanded(toggle_id.clone(), cx);
                                }))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(if failed_count > 0 { c.ink } else { c.muted })
                                        .hover(|s| s.text_color(c.ink))
                                        .child(summary),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(c.faint)
                                        .child(if expanded { "⌃" } else { "⌄" }),
                                ),
                        );

                        if expanded {
                            let mut step_list = div()
                                .w_full()
                                .pl(px(12.))
                                .border_l_1()
                                .border_color(c.hairline)
                                .flex()
                                .flex_col()
                                .gap(px(4.));
                            for step in steps {
                                let dot_color = match step.status.as_str() {
                                    "completed" => c.success,
                                    "error" => c.danger,
                                    _ => c.muted,
                                };
                                step_list = step_list.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.))
                                        .child(div().size(px(5.)).rounded_full().bg(dot_color))
                                        .child(
                                            div()
                                                .font_family(a.mono_family())
                                                .text_size(px(11.5))
                                                .text_color(c.ink)
                                                .child(step.name),
                                        )
                                        .when_some(step.detail, |r, det| {
                                            r.child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .overflow_hidden()
                                                    .font_family(a.mono_family())
                                                    .text_size(px(11.))
                                                    .text_color(c.faint)
                                                    .child(det),
                                            )
                                        }),
                                );
                            }
                            work_col = work_col.child(step_list);
                        }
                        column = column.child(work_col);
                    }
                    TimelineEntry::AssistantReply { id, text, footer } => {
                        column = column.child(
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .child(render_markdown_body(a, &id, &text))
                                .child(
                                    div()
                                        .pt(px(2.))
                                        .text_size(px(11.))
                                        .text_color(c.faint)
                                        .child(footer),
                                ),
                        );
                    }
                    TimelineEntry::SystemNote { text } => {
                        column = column.child(
                            div()
                                .text_size(px(11.5))
                                .text_color(c.faint)
                                .child(text),
                        );
                    }
                }
            }
        }

        let scroll_area = div()
            .id("thread-editorial-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(24.))
            .py(px(20.))
            .child(column);

        // Floating centered Composer + Interaction Dock (matching Screenshot 2!)
        let dock_and_composer = div()
            .flex_none()
            .w_full()
            .px(px(24.))
            .pb(px(14.))
            .pt(px(6.))
            .child(
                div()
                    .w_full()
                    .max_w(px(740.))
                    .mx_auto()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(self.render_interaction_dock(a, cx))
                    .child(
                        div()
                            .w_full()
                            .rounded(px(10.))
                            .bg(c.composer_bg)
                            .border_1()
                            .border_color(c.composer_border)
                            .px(px(12.))
                            .pt(px(10.))
                            .pb(px(8.))
                            .flex()
                            .flex_col()
                            .gap(px(10.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .text_color(c.faint)
                                            .child(">"),
                                    )
                                    .child(
                                        div().flex_1().min_w_0().child(
                                            Input::new(&self.composer_input)
                                                .appearance(false)
                                                .w_full()
                                                .text_size(px(13.)),
                                        ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(10.))
                                            .child(
                                                div()
                                                    .id("composer-new-review")
                                                    .text_size(px(11.5))
                                                    .text_color(c.muted)
                                                    .hover(|s| s.text_color(c.ink))
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|app, _, window, cx| {
                                                        app.create_session_in(
                                                            None,
                                                            Some("review"),
                                                            window,
                                                            cx,
                                                        );
                                                    }))
                                                    .child("+ PR Review"),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(5.))
                                                    .child(
                                                        div()
                                                            .size(px(6.))
                                                            .rounded_full()
                                                            .bg(rgb(0xfacc15)),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(11.5))
                                                            .text_color(c.ink)
                                                            .child(agent),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(c.muted)
                                                    .child(truncate_chars(&model_label, 22)),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(c.faint)
                                                    .child(project_name),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.))
                                            .child(
                                                div()
                                                    .text_size(px(11.))
                                                    .text_color(c.faint)
                                                    .child(if self.active_session.sending {
                                                        "Sending…"
                                                    } else {
                                                        "Send"
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .id("btn-send-prompt")
                                                    .size(px(26.))
                                                    .rounded(px(6.))
                                                    .bg(c.brand)
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .text_size(px(13.))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(rgb(0xffffff))
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|app, _, window, cx| {
                                                        app.send_prompt(window, cx);
                                                    }))
                                                    .child("↑"),
                                            ),
                                    ),
                            ),
                    ),
            );

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .bg(c.canvas_bg)
            .flex()
            .flex_col()
            .child(toolbar)
            .child(scroll_area)
            .child(dock_and_composer)
            .into_any_element()
    }

    fn render_inspector_pane(
        &self,
        a: &Appearance,
        c: &ChromeColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let diff_count = self.active_session.diffs.len();
        let tab_btn = |id: &'static str,
                       label: String,
                       tab: InspectorTab,
                       cx: &mut Context<Self>| {
            let active = self.inspector_tab == tab;
            div()
                .id(id)
                .px(px(9.))
                .py(px(5.))
                .rounded(px(5.))
                .bg(if active {
                    c.surface_active
                } else {
                    transparent_black()
                })
                .hover(|s| s.bg(c.surface_hover))
                .text_size(px(11.5))
                .font_weight(if active {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if active { c.ink } else { c.muted })
                .cursor_pointer()
                .on_click(cx.listener(move |app, _, _, cx| {
                    app.inspector_tab = tab;
                    cx.notify();
                }))
                .child(label)
        };

        let header = div()
            .flex_none()
            .h(px(36.))
            .px(px(10.))
            .border_b_1()
            .border_color(c.hairline)
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .child(tab_btn(
                        "insp-changes",
                        if diff_count > 0 {
                            format!("Review ({diff_count})")
                        } else {
                            "Review".into()
                        },
                        InspectorTab::Changes,
                        cx,
                    ))
                    .child(tab_btn(
                        "insp-terminal",
                        "Terminal".into(),
                        InspectorTab::Terminal,
                        cx,
                    ))
                    .child(tab_btn(
                        "insp-workers",
                        "Workers".into(),
                        InspectorTab::Workers,
                        cx,
                    ))
                    .child(tab_btn(
                        "insp-harnesses",
                        "ACP".into(),
                        InspectorTab::Harnesses,
                        cx,
                    )),
            )
            .child(
                div()
                    .id("insp-close")
                    .px(px(6.))
                    .py(px(2.))
                    .rounded(px(4.))
                    .text_size(px(13.))
                    .text_color(c.faint)
                    .hover(|s| s.text_color(c.ink).bg(c.surface_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.inspector_open = false;
                        cx.notify();
                    }))
                    .child("×"),
            );

        let body = match self.inspector_tab {
            InspectorTab::Changes => self.render_changes_body(a, c),
            InspectorTab::Terminal => self.render_terminal_body(a, c, cx),
            InspectorTab::Workers => self.render_workers_page(a, c, cx),
            InspectorTab::Harnesses => self.render_harnesses_page(a, c, cx),
        };

        div()
            .flex_none()
            .w(px(440.))
            .h_full()
            .bg(c.inspector_bg)
            .border_l_1()
            .border_color(c.hairline)
            .flex()
            .flex_col()
            .child(header)
            .child(body)
            .into_any_element()
    }

    fn render_changes_body(&self, a: &Appearance, c: &ChromeColors) -> AnyElement {
        let mut list = div()
            .id("inspector-changes-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(14.))
            .flex()
            .flex_col()
            .gap(px(12.));

        if self.active_session.diffs.is_empty() {
            return list
                .child(
                    div()
                        .py_6()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(c.ink)
                                .child("No file changes in this session"),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(c.muted)
                                .child("Modified files from Redcode snapshots appear here as unified diffs."),
                        ),
                )
                .into_any_element();
        }

        for (idx, file_diff) in self.active_session.diffs.iter().enumerate() {
            let (lines, truncated) = parse_unified_patch(&file_diff.patch, 140);
            let mut block = div()
                .id(SharedString::from(format!("diff-card-{idx}")))
                .rounded(px(8.))
                .border_1()
                .border_color(c.hairline)
                .bg(c.canvas_bg)
                .p(px(10.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(a.mono_family())
                                .text_size(px(11.5))
                                .text_color(c.ink)
                                .child(file_diff.file.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .font_family(a.mono_family())
                                        .text_size(px(11.))
                                        .text_color(c.success)
                                        .child(format!("+{}", file_diff.additions)),
                                )
                                .child(
                                    div()
                                        .font_family(a.mono_family())
                                        .text_size(px(11.))
                                        .text_color(c.danger)
                                        .child(format!("-{}", file_diff.deletions)),
                                ),
                        ),
                )
                .child(Diff::new(a, lines));

            if truncated {
                block = block.child(
                    div()
                        .text_size(px(11.))
                        .text_color(c.faint)
                        .child("Truncated to first 140 lines."),
                );
            }
            list = list.child(block);
        }

        list.into_any_element()
    }

    fn render_terminal_body(
        &self,
        a: &Appearance,
        c: &ChromeColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut list = div()
            .id("inspector-terminal-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(14.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h(px(30.))
                            .px(px(8.))
                            .rounded(px(6.))
                            .bg(c.composer_bg)
                            .border_1()
                            .border_color(c.composer_border)
                            .flex()
                            .items_center()
                            .child(
                                Input::new(&self.terminal_cmd_input)
                                    .appearance(false)
                                    .w_full()
                                    .font_family(a.mono_family())
                                    .text_size(px(12.)),
                            ),
                    )
                    .child(
                        div()
                            .id("btn-run-terminal")
                            .h(px(30.))
                            .px(px(12.))
                            .rounded(px(6.))
                            .bg(c.surface_active)
                            .border_1()
                            .border_color(c.composer_border)
                            .hover(|s| s.bg(c.surface_hover))
                            .flex()
                            .items_center()
                            .text_size(px(12.))
                            .text_color(c.ink)
                            .cursor_pointer()
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.run_terminal_command(window, cx);
                            }))
                            .child("Run"),
                    ),
            );

        if self.active_session.terminals.is_empty() {
            list = list.child(
                div()
                    .py_4()
                    .text_size(px(12.))
                    .text_color(c.muted)
                    .child("Run commands in this session's directory via Redcode `/api/shell`."),
            );
        } else {
            for term in &self.active_session.terminals {
                let raw_lines = if term.output.is_empty() {
                    if term.status == "running" {
                        vec!["Running…".to_owned()]
                    } else {
                        vec!["(no output)".to_owned()]
                    }
                } else {
                    format_terminal_lines(&term.output, 160)
                };
                let lines: Vec<SharedString> = raw_lines.into_iter().map(Into::into).collect();
                let mut session_view = TerminalSession::new(
                    a,
                    SharedString::from(format!("term-{}", term.id)),
                    term.command.clone(),
                    lines,
                );
                if let Some(code) = term.exit_code {
                    session_view = session_view.exit_code(code);
                }

                let mut block = div().flex().flex_col().gap(px(4.)).child(session_view);
                if term.status == "running" {
                    let kill_id = term.id.clone();
                    block = block.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(6.))
                            .child(Pill::new(a, "running").tone(Tone::Info))
                            .child(
                                Button::new(
                                    a,
                                    SharedString::from(format!("kill-{}", term.id)),
                                    "Kill",
                                )
                                .variant(ButtonVariant::Secondary)
                                .tone(Tone::Danger)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.kill_terminal(kill_id.clone(), window, cx);
                                })),
                            ),
                    );
                }
                list = list.child(block);
            }
        }

        list.into_any_element()
    }

    fn render_interaction_dock(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let mut dock = div().w_full().flex().flex_col().gap(px(8.));

        for perm in &self.active_session.permissions {
            let pid_once = perm.id.clone();
            let pid_always = perm.id.clone();
            let pid_reject = perm.id.clone();
            let summary = format!(
                "{} · {}",
                perm.message
                    .clone()
                    .unwrap_or_else(|| "Tool requested permission".into()),
                perm.resources.join(", ")
            );
            dock = dock.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        ApprovalPrompt::new(
                            a,
                            SharedString::from(format!("perm-{}", perm.id)),
                            format!("Permission required: {}", perm.action),
                            summary,
                        )
                        .tone(Tone::Warning)
                        .on_approve(cx.listener(move |app, _, window, cx| {
                            app.reply_permission(
                                pid_once.clone(),
                                PermissionReply::Once,
                                window,
                                cx,
                            );
                        }))
                        .on_deny(cx.listener(move |app, _, window, cx| {
                            app.reply_permission(
                                pid_reject.clone(),
                                PermissionReply::Reject,
                                window,
                                cx,
                            );
                        })),
                    )
                    .child(
                        div().flex().justify_end().child(
                            Button::new(
                                a,
                                SharedString::from(format!("perm-always-{}", perm.id)),
                                "Always allow",
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.reply_permission(
                                    pid_always.clone(),
                                    PermissionReply::Always,
                                    window,
                                    cx,
                                );
                            })),
                        ),
                    ),
            );
        }

        for form in &self.active_session.forms {
            if form.is_checkpoint() {
                dock = dock.child(self.render_checkpoint_card(a, form, cx));
            } else {
                dock = dock.child(self.render_interactive_form_card(a, form, cx));
            }
        }

        dock.into_any_element()
    }

    fn render_checkpoint_card(
        &self,
        a: &Appearance,
        form: &FormInfo,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = a.spatial();
        let details = extract_checkpoint_details(form);
        let fid_ok = form.id.clone();
        let fid_changes = form.id.clone();
        let fid_reject = form.id.clone();

        let mut card = Card::new(a)
            .id(SharedString::from(format!("chk-card-{}", form.id)))
            .tone(Tone::Info)
            .title(format!("Checkpoint · {}", form.title))
            .description(details.summary);

        if !details.checklist.is_empty() {
            let mut list = div().flex().flex_col().gap(px(3.));
            for item in details.checklist {
                list = list.child(Text::new(a, format!("✓ {item}")).role(TextRole::Caption));
            }
            card = card.child(list);
        }

        if !details.files.is_empty() {
            let mut files_row = div().flex().flex_wrap().gap(px(4.));
            for (i, file) in details.files.into_iter().enumerate() {
                files_row = files_row.child(Badge::new(
                    a,
                    SharedString::from(format!("chk-file-{}-{i}", form.id)),
                    file,
                ));
            }
            card = card.child(files_row);
        }

        if let Some(draft) = self.form_drafts.get(&form.id)
            && let Some(note_input) = &draft.checkpoint_note
        {
            card = card.child(a.field(
                SharedString::from(format!("chk-note-{}", form.id)),
                note_input,
                "Optional note",
            ));
        }

        card.child(
            div()
                .flex()
                .justify_end()
                .gap(s.gap_sm())
                .child(
                    Button::new(
                        a,
                        SharedString::from(format!("chk-reject-{}", form.id)),
                        "Reject",
                    )
                    .variant(ButtonVariant::Ghost)
                    .tone(Tone::Danger)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.reply_checkpoint(fid_reject.clone(), "reject", window, cx);
                    })),
                )
                .child(
                    Button::new(
                        a,
                        SharedString::from(format!("chk-changes-{}", form.id)),
                        "Request changes",
                    )
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.reply_checkpoint(fid_changes.clone(), "request_changes", window, cx);
                    })),
                )
                .child(
                    Button::new(
                        a,
                        SharedString::from(format!("chk-approve-{}", form.id)),
                        "Approve",
                    )
                    .variant(ButtonVariant::Primary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.reply_checkpoint(fid_ok.clone(), "approve", window, cx);
                    })),
                ),
        )
        .into_any_element()
    }

    fn render_interactive_form_card(
        &self,
        a: &Appearance,
        form: &FormInfo,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = a.spatial();
        let draft = self.form_drafts.get(&form.id);
        let fid_submit = form.id.clone();
        let fid_cancel = form.id.clone();

        let mut card = Card::new(a)
            .id(SharedString::from(format!("form-card-{}", form.id)))
            .tone(Tone::Warning)
            .title(form.title.clone());

        for (f_idx, field) in form.fields.iter().enumerate() {
            match field {
                FormField::String {
                    key,
                    description,
                    options,
                    ..
                } => {
                    let mut col = div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            Text::new(a, field.label().to_owned())
                                .role(TextRole::Body)
                                .medium(true),
                        );
                    if let Some(desc) = description {
                        col = col
                            .child(Text::new(a, desc.clone()).role(TextRole::Caption).muted(true));
                    }
                    if let Some(opts) = options
                        && !opts.is_empty()
                    {
                        let selected = draft
                            .and_then(|d| d.values.strings.get(key))
                            .map(String::as_str);
                        let mut opts_row = div().flex().flex_wrap().gap(px(6.));
                        for (o_idx, opt) in opts.iter().enumerate() {
                            let is_sel = selected == Some(opt.value.as_str());
                            let recommended = option_is_recommended(form, key, &opt.value);
                            let label = if recommended {
                                format!("★ {}", opt.label)
                            } else {
                                opt.label.clone()
                            };
                            let fid = form.id.clone();
                            let k = key.clone();
                            let v = opt.value.clone();
                            opts_row = opts_row.child(
                                Button::new(
                                    a,
                                    SharedString::from(format!("f-{}-{f_idx}-o-{o_idx}", form.id)),
                                    label,
                                )
                                .variant(if is_sel {
                                    ButtonVariant::Primary
                                } else {
                                    ButtonVariant::Secondary
                                })
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    app.set_form_string(&fid, k.clone(), v.clone(), cx);
                                })),
                            );
                        }
                        col = col.child(opts_row);
                    }
                    if let Some(input) = draft.and_then(|d| d.inputs.get(key)) {
                        col = col.child(a.field(
                            SharedString::from(format!("f-in-{}-{f_idx}", form.id)),
                            input,
                            field.label().to_owned(),
                        ));
                    }
                    card = card.child(col);
                }
                FormField::Boolean {
                    key, description, ..
                } => {
                    let checked = draft
                        .and_then(|d| d.values.bools.get(key))
                        .copied()
                        .unwrap_or(false);
                    let fid = form.id.clone();
                    let k = key.clone();
                    let row = div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(s.gap_sm())
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    Text::new(a, field.label().to_owned())
                                        .role(TextRole::Body)
                                        .medium(true),
                                )
                                .when_some(description.clone(), |c, desc| {
                                    c.child(Text::new(a, desc).role(TextRole::Caption).muted(true))
                                }),
                        )
                        .child(
                            Button::new(
                                a,
                                SharedString::from(format!("f-bool-{}-{f_idx}", form.id)),
                                if checked { "Enabled" } else { "Disabled" },
                            )
                            .variant(if checked {
                                ButtonVariant::Primary
                            } else {
                                ButtonVariant::Secondary
                            })
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.toggle_form_bool(&fid, k.clone(), cx);
                            })),
                        );
                    card = card.child(row);
                }
                FormField::Number {
                    key, description, ..
                }
                | FormField::Integer {
                    key, description, ..
                } => {
                    let mut col = div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            Text::new(a, field.label().to_owned())
                                .role(TextRole::Body)
                                .medium(true),
                        );
                    if let Some(desc) = description {
                        col = col
                            .child(Text::new(a, desc.clone()).role(TextRole::Caption).muted(true));
                    }
                    if let Some(input) = draft.and_then(|d| d.inputs.get(key)) {
                        col = col.child(a.field(
                            SharedString::from(format!("f-num-{}-{f_idx}", form.id)),
                            input,
                            field.label().to_owned(),
                        ));
                    }
                    card = card.child(col);
                }
                FormField::Multiselect {
                    key,
                    description,
                    options,
                    ..
                } => {
                    let mut col = div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            Text::new(a, field.label().to_owned())
                                .role(TextRole::Body)
                                .medium(true),
                        );
                    if let Some(desc) = description {
                        col = col
                            .child(Text::new(a, desc.clone()).role(TextRole::Caption).muted(true));
                    }
                    let selected_set = draft.and_then(|d| d.values.multiselects.get(key));
                    let mut chips = div().flex().flex_wrap().gap(px(6.));
                    for (o_idx, opt) in options.iter().enumerate() {
                        let active = selected_set.is_some_and(|set| set.contains(&opt.value));
                        let fid = form.id.clone();
                        let k = key.clone();
                        let v = opt.value.clone();
                        chips = chips.child(
                            Button::new(
                                a,
                                SharedString::from(format!("f-ms-{}-{f_idx}-{o_idx}", form.id)),
                                opt.label.clone(),
                            )
                            .variant(if active {
                                ButtonVariant::Primary
                            } else {
                                ButtonVariant::Secondary
                            })
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.toggle_form_multiselect(&fid, k.clone(), v.clone(), cx);
                            })),
                        );
                    }
                    col = col.child(chips);
                    if let Some(input) = draft.and_then(|d| d.inputs.get(key)) {
                        col = col.child(a.field(
                            SharedString::from(format!("f-ms-in-{}-{f_idx}", form.id)),
                            input,
                            "Custom option",
                        ));
                    }
                    card = card.child(col);
                }
                FormField::External { url, .. } => {
                    let target_url = url.clone();
                    card = card.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(Text::new(a, field.label().to_owned()).role(TextRole::Body))
                            .child(
                                Button::new(
                                    a,
                                    SharedString::from(format!("f-ext-{}-{f_idx}", form.id)),
                                    "Open in browser",
                                )
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.open_url(&target_url);
                                })),
                            ),
                    );
                }
                FormField::Other => {}
            }
        }

        card.child(
            div()
                .flex()
                .justify_end()
                .gap(s.gap_sm())
                .child(
                    Button::new(
                        a,
                        SharedString::from(format!("form-cancel-{}", form.id)),
                        "Cancel",
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.cancel_form(fid_cancel.clone(), window, cx);
                    })),
                )
                .child(
                    Button::new(
                        a,
                        SharedString::from(format!("form-submit-{}", form.id)),
                        "Submit",
                    )
                    .variant(ButtonVariant::Primary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.submit_form(fid_submit.clone(), window, cx);
                    })),
                ),
        )
        .into_any_element()
    }

    fn render_workers_page(
        &self,
        a: &Appearance,
        c: &ChromeColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .id("workers-page-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(18.))
            .flex()
            .flex_col()
            .gap(s.gap_md());

        root = root.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(Heading::new(a, "Workers & K8s Reverse Tunnels"))
                        .child(
                            Text::new(
                                a,
                                "Concurrent slot-level pool for local, direct HTTP, and NAT/K8s reverse tunnels.",
                            )
                            .role(TextRole::Caption)
                            .muted(true),
                        ),
                )
                .child(
                    Button::new(a, "workers-refresh", "Refresh")
                        .variant(ButtonVariant::Secondary)
                        .size(ControlSize::Sm)
                        .on_click(cx.listener(|app, _, window, cx| {
                            app.refresh_all(window, cx);
                        })),
                ),
        );

        if let Some(snapshot) = &self.workers {
            root = root.child(
                div()
                    .flex()
                    .items_center()
                    .gap(s.gap_sm())
                    .child(
                        Pill::new(a, format!("{} online", online_worker_count(snapshot)))
                            .tone(Tone::Success),
                    )
                    .child(
                        Pill::new(
                            a,
                            format!("{} reverse tunnel", tunnel_worker_count(snapshot)),
                        )
                        .tone(Tone::Info),
                    )
                    .child(
                        Pill::new(a, format!("{} batches", snapshot.batches.len()))
                            .tone(Tone::Neutral),
                    ),
            );

            if snapshot.workers.is_empty() {
                root = root.child(
                    div()
                        .py_2()
                        .text_size(px(12.))
                        .text_color(c.muted)
                        .child("No workers connected yet. Generate a tunnel invite below."),
                );
            } else {
                for status in &snapshot.workers {
                    let is_online = status.connection == "online";
                    let tone = if is_online {
                        Tone::Success
                    } else {
                        Tone::Warning
                    };
                    let mut badges = div().flex().items_center().gap(s.gap_sm());
                    if status.worker.is_tunnel() {
                        badges = badges.child(Pill::new(a, "Reverse tunnel").tone(Tone::Info));
                    }
                    if let Some(platform) = status.platform.as_deref() {
                        badges = badges.child(Badge::new(
                            a,
                            SharedString::from(format!("plat-{}", status.worker.id())),
                            platform.to_owned(),
                        ));
                    }
                    if let Some(ms) = status.latency_ms {
                        badges = badges.child(
                            Text::new(a, format!("{ms:.0}ms"))
                                .role(TextRole::Code)
                                .muted(true),
                        );
                    }
                    badges = badges.child(Pill::new(a, status.connection.clone()).tone(tone));

                    root = root.child(
                        Card::new(a).child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(s.gap_md())
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(s.gap_sm())
                                        .child(
                                            StatusIndicator::new(a, status.worker.id().to_owned())
                                                .tone(tone),
                                        )
                                        .child(
                                            Text::new(a, status.worker.display_address())
                                                .role(TextRole::Code)
                                                .muted(true),
                                        ),
                                )
                                .child(badges),
                        ),
                    );
                }
            }
        } else {
            root = root.child(
                div()
                    .text_size(px(12.))
                    .text_color(c.muted)
                    .child("Connect to a Redcode daemon to inspect workers."),
            );
        }

        let mut invite_card = Card::new(a)
            .title("Invite K8s / NAT Worker (Reverse Tunnel)")
            .description("Dial out from a Raspberry Pi or Kubernetes pod without opening inbound ports.")
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(s.gap_sm())
                    .child(a.field("invite-id", &self.invite_id_input, "Worker ID"))
                    .child(a.field("invite-tags", &self.invite_tags_input, "Tags"))
                    .child(
                        Button::new(a, "btn-generate-invite", "Generate Tunnel Invite")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.generate_worker_invite(window, cx);
                            })),
                    ),
            );

        if let Some(invite) = &self.latest_invite {
            let cmd = build_tunnel_connect_command(&self.client.endpoint().url, invite);
            let cmd_copy = cmd.clone();
            invite_card = invite_card.child(
                div()
                    .pt(s.gap_sm())
                    .flex()
                    .flex_col()
                    .gap(s.gap_sm())
                    .child(Text::new(a, cmd).role(TextRole::Code))
                    .child(
                        Button::new(a, "btn-copy-tunnel-cmd", "Copy connect command")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.copy_text(cmd_copy.clone(), "tunnel command", cx);
                            })),
                    ),
            );
        }

        root.child(invite_card).into_any_element()
    }

    fn render_harnesses_page(
        &self,
        a: &Appearance,
        c: &ChromeColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .id("harnesses-page-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(18.))
            .flex()
            .flex_col()
            .gap(s.gap_md());

        root = root.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(Heading::new(a, "Agents & External Harnesses"))
                        .child(
                            Text::new(a, "Claude · Codex · ACP client runtimes and delegated runs.")
                                .role(TextRole::Caption)
                                .muted(true),
                        ),
                )
                .child(
                    Button::new(a, "harnesses-refresh", "Refresh")
                        .variant(ButtonVariant::Secondary)
                        .size(ControlSize::Sm)
                        .on_click(cx.listener(|app, _, window, cx| {
                            app.refresh_all(window, cx);
                        })),
                ),
        );

        if let Some(snapshot) = &self.harnesses {
            for (idx, provider) in snapshot.providers.iter().enumerate() {
                let label = provider
                    .label
                    .clone()
                    .or_else(|| provider.id.clone())
                    .unwrap_or_else(|| provider.executable.clone());
                let tone = if provider.installed {
                    Tone::Success
                } else {
                    Tone::Neutral
                };
                root = root.child(
                    Card::new(a).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_md())
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(s.gap_sm())
                                    .child(StatusIndicator::new(a, label).tone(tone))
                                    .child(
                                        Text::new(
                                            a,
                                            format!(
                                                "{} {}",
                                                provider.executable,
                                                provider.version.as_deref().unwrap_or("")
                                            ),
                                        )
                                        .role(TextRole::Code)
                                        .muted(true),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(s.gap_sm())
                                    .child(Badge::new(
                                        a,
                                        ("harness-driver", idx),
                                        harness_driver_label(provider.driver),
                                    ))
                                    .child(
                                        Pill::new(
                                            a,
                                            if provider.installed {
                                                "Installed"
                                            } else {
                                                "Not installed"
                                            },
                                        )
                                        .tone(tone),
                                    ),
                            ),
                    ),
                );
            }
        } else {
            root = root.child(
                div()
                    .text_size(px(12.))
                    .text_color(c.muted)
                    .child("Connect to a Redcode server to inspect harnesses."),
            );
        }

        root.into_any_element()
    }

    fn render_settings_page(
        &self,
        a: &Appearance,
        _c: &ChromeColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = a.spatial();
        let mut props = PropertyPanel::new(a)
            .title("Active Daemon Connection")
            .property("Endpoint", self.client.endpoint().url.clone())
            .property(
                "SSE Stream",
                if self.sse_connected {
                    "Connected (/api/event)"
                } else {
                    "Waiting"
                },
            );
        match &self.connection {
            ConnectionState::Connected(info) => {
                props = props.property("Server Version", info.version.clone());
            }
            ConnectionState::Connecting => {
                props = props.property("Status", "Connecting…");
            }
            ConnectionState::Disconnected(err) => {
                props = props.property("Error", err.clone());
            }
        }

        let current_density = a.density();
        let current_motion = a.motion();

        div()
            .id("settings-page-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(24.))
            .child(
                div()
                    .w_full()
                    .max_w(px(720.))
                    .mx_auto()
                    .flex()
                    .flex_col()
                    .gap(s.gap_md())
                    .child(Heading::new(a, "Settings"))
                    .child(props)
                    .child(
                        Card::new(a)
                            .title("Daemon & Project Defaults")
                            .description("Connect to localhost:35555 or a remote Redcode server over LAN/VPN.")
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(s.gap_sm())
                                    .child(a.field("conn-url", &self.server_url_input, "Server URL"))
                                    .child(a.field(
                                        "conn-password",
                                        &self.server_password_input,
                                        "Server password",
                                    ))
                                    .child(a.field(
                                        "default-dir",
                                        &self.new_session_dir_input,
                                        "Default project directory",
                                    ))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(s.gap_sm())
                                            .child(
                                                Button::new(a, "btn-connect", "Connect")
                                                    .variant(ButtonVariant::Primary)
                                                    .size(ControlSize::Sm)
                                                    .on_click(cx.listener(|app, _, window, cx| {
                                                        app.reconnect_from_inputs(window, cx);
                                                    })),
                                            )
                                            .child(
                                                Button::new(
                                                    a,
                                                    "btn-discover-local",
                                                    "Discover Local",
                                                )
                                                .variant(ButtonVariant::Secondary)
                                                .size(ControlSize::Sm)
                                                .on_click(cx.listener(|app, _, window, cx| {
                                                    app.discover_local(window, cx);
                                                })),
                                            )
                                            .child(
                                                Button::new(
                                                    a,
                                                    "btn-start-local-daemon",
                                                    if self.starting_daemon {
                                                        "Starting…"
                                                    } else {
                                                        "Start Local Daemon"
                                                    },
                                                )
                                                .variant(ButtonVariant::Secondary)
                                                .size(ControlSize::Sm)
                                                .disabled(self.starting_daemon)
                                                .on_click(cx.listener(|app, _, window, cx| {
                                                    app.start_local_daemon(window, cx);
                                                })),
                                            ),
                                    ),
                            ),
                    )
                    .child(
                        Card::new(a)
                            .title("Appearance · @reddb-io/design-system v2026.12.22")
                            .description("Live global Density and Motion axes.")
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(s.gap_sm())
                                    .child(Eyebrow::new(a, "Density"))
                                    .child(
                                        div().flex().flex_wrap().gap(px(6.)).children(
                                            [
                                                (Density::Tiny, "Tiny"),
                                                (Density::Compact, "Compact"),
                                                (Density::Comfortable, "Comfortable"),
                                                (Density::Spacious, "Spacious"),
                                            ]
                                            .into_iter()
                                            .map(|(density, label)| {
                                                Button::new(
                                                    a,
                                                    SharedString::from(format!("density-{label}")),
                                                    label,
                                                )
                                                .variant(if current_density == density {
                                                    ButtonVariant::Primary
                                                } else {
                                                    ButtonVariant::Secondary
                                                })
                                                .size(ControlSize::Sm)
                                                .on_click(cx.listener(move |app, _, _, cx| {
                                                    app.set_density(density, cx);
                                                }))
                                            }),
                                        ),
                                    )
                                    .child(Eyebrow::new(a, "Motion Level"))
                                    .child(
                                        div().flex().flex_wrap().gap(px(6.)).children(
                                            [
                                                (MotionLevel::Calm, "Calm"),
                                                (MotionLevel::Tactile, "Tactile"),
                                                (MotionLevel::Expressive, "Expressive"),
                                                (MotionLevel::Playful, "Playful"),
                                            ]
                                            .into_iter()
                                            .map(|(motion, label)| {
                                                Button::new(
                                                    a,
                                                    SharedString::from(format!("motion-{label}")),
                                                    label,
                                                )
                                                .variant(if current_motion == motion {
                                                    ButtonVariant::Primary
                                                } else {
                                                    ButtonVariant::Secondary
                                                })
                                                .size(ControlSize::Sm)
                                                .on_click(cx.listener(move |app, _, _, cx| {
                                                    app.set_motion(motion, cx);
                                                }))
                                            }),
                                        ),
                                    ),
                            ),
                    ),
            )
            .into_any_element()
    }
}
